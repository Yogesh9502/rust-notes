use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use notes_core::{VaultAccount, VaultSession};
use uuid::Uuid;
use zeroize::Zeroizing;

/// Command-line client for Rust Notes (Phase 1).
#[derive(Debug, Parser)]
#[command(name = "notes-cli", version, about = "Account-protected, zero-knowledge Rust notes vault")]
struct Cli {
    /// Path to the local vault directory (contains `vault.meta.json` and encrypted `notes/`).
    #[arg(long, global = true, default_value = "./vault")]
    vault: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a new account-protected vault with salted Argon2id + AES-256-GCM encryption.
    Init {
        /// Account label or email (used to derive your isolated cloud sync folder prefix).
        #[arg(long)]
        account: String,
    },
    /// Show public vault metadata (safe to view without unlocking).
    Info,
    /// Create a new encrypted note.
    New {
        #[arg(long)]
        title: String,
        #[arg(long)]
        body: String,
        /// Comma-separated tags (e.g. `rust,personal`).
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
    },
    /// List all active notes sorted by most recently updated.
    List,
    /// Decrypt and display a single note by UUID.
    Read { id: Uuid },
    /// Update an existing note's title, body, or tags.
    Update {
        id: Uuid,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        body: Option<String>,
        #[arg(long, value_delimiter = ',')]
        tags: Option<Vec<String>>,
    },
    /// Full-text search across title, tags, and body (in-memory SQLite FTS5).
    Search { query: String },
    /// Soft-delete a note (keeps an encrypted tombstone for future cloud sync).
    Delete { id: Uuid },
    /// Export a decrypted note as portable Markdown with YAML frontmatter.
    Export { id: Uuid, out: PathBuf },
}

fn read_secret(env_var: &str, prompt: &str) -> Result<Zeroizing<String>> {
    if let Ok(val) = std::env::var(env_var) {
        return Ok(Zeroizing::new(val));
    }
    let val = rpassword::prompt_password(prompt)
        .with_context(|| format!("failed to read input for {env_var}"))?;
    Ok(Zeroizing::new(val))
}

fn read_optional_user_salt(prompt: &str) -> Result<Option<Zeroizing<String>>> {
    if let Ok(val) = std::env::var("NOTES_USER_SALT") {
        return if val.is_empty() {
            Ok(None)
        } else {
            Ok(Some(Zeroizing::new(val)))
        };
    }
    let val = rpassword::prompt_password(prompt)?;
    if val.is_empty() {
        Ok(None)
    } else {
        Ok(Some(Zeroizing::new(val)))
    }
}

fn unlock_session(vault: &PathBuf) -> Result<VaultSession> {
    let meta = VaultAccount::read_meta(vault)?;
    let passphrase = read_secret("NOTES_PASSPHRASE", &format!("Passphrase for {}: ", meta.account_label))?;
    let user_salt = if meta.has_user_salt {
        Some(read_secret("NOTES_USER_SALT", "Secret salt/pepper: ")?)
    } else {
        None
    };

    VaultSession::unlock(vault, passphrase.as_str(), user_salt.as_deref().map(String::as_str))
        .map_err(Into::into)
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Init { account } => {
            let passphrase = read_secret("NOTES_PASSPHRASE", "Create passphrase (min 8 chars): ")?;
            let user_salt = read_optional_user_salt("Optional secret salt/pepper (Enter to skip): ")?;

            let session = VaultSession::create(
                &cli.vault,
                &account,
                passphrase.as_str(),
                user_salt.as_deref().map(String::as_str),
            )?;
            let meta = session.meta();
            println!("Vault created at {}", cli.vault.display());
            println!("  Account:       {}", meta.account_label);
            println!("  Account ID:    {}", meta.account_id);
            println!("  Cloud prefix:  {}", meta.cloud_prefix());
            println!("  Extra salt:    {}", if meta.has_user_salt { "enabled (required on every device)" } else { "random vault salt only" });
        }
        Command::Info => {
            let meta = VaultAccount::read_meta(&cli.vault)?;
            println!("Vault:         {}", cli.vault.display());
            println!("Account:       {}", meta.account_label);
            println!("Account ID:    {}", meta.account_id);
            println!("Cloud prefix:  {}", meta.cloud_prefix());
            println!("Created at:    {}", meta.created_at.to_rfc3339());
            println!("Extra salt:    {}", meta.has_user_salt);
            println!(
                "Argon2id:      {} KiB, {} passes, {} lane(s)",
                meta.kdf_params.m_cost_kib, meta.kdf_params.t_cost, meta.kdf_params.p_cost
            );
        }
        Command::New { title, body, tags } => {
            let mut session = unlock_session(&cli.vault)?;
            let note = session.create_note(title, body, tags)?;
            println!("Saved encrypted note: {}  ({})", note.title, note.id);
        }
        Command::List => {
            let session = unlock_session(&cli.vault)?;
            let notes = session.list_notes()?;
            if notes.is_empty() {
                println!("No notes yet.");
                return Ok(());
            }
            for n in notes {
                let tags = if n.tags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", n.tags.join(", "))
                };
                println!("{}  {}{}\n    {}", n.id, n.title, tags, n.snippet);
            }
        }
        Command::Read { id } => {
            let session = unlock_session(&cli.vault)?;
            let note = session.get_note(id)?;
            println!("Title:      {}", note.title);
            println!("ID:         {}", note.id);
            println!("Tags:       {}", note.tags.join(", "));
            println!("Updated:    {}", note.updated_at.to_rfc3339());
            println!("---\n{}", note.body);
        }
        Command::Update { id, title, body, tags } => {
            let mut session = unlock_session(&cli.vault)?;
            let note = session.update_note(id, title, body, tags)?;
            println!("Updated encrypted note: {}  ({})", note.title, note.id);
        }
        Command::Search { query } => {
            let session = unlock_session(&cli.vault)?;
            let results = session.search_notes(&query)?;
            if results.is_empty() {
                println!("No matching notes for \"{query}\".");
                return Ok(());
            }
            for r in results {
                println!("{}  {} — {}", r.id, r.title, r.snippet);
            }
        }
        Command::Delete { id } => {
            let mut session = unlock_session(&cli.vault)?;
            session.delete_note(id)?;
            println!("Deleted note (tombstone saved for cloud sync): {id}");
        }
        Command::Export { id, out } => {
            let session = unlock_session(&cli.vault)?;
            session.export_markdown(id, &out)?;
            println!("Exported Markdown to {}", out.display());
        }
    }

    Ok(())
}
