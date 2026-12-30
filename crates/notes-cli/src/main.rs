use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use notes_core::{
    clone_vault_from_cloud, sync_vault, CloudSync, S3Config, S3Sync, VaultAccount, VaultSession,
    WebDavConfig, WebDavSync,
};
use uuid::Uuid;
use zeroize::Zeroizing;

/// Command-line client for Rust Notes (Phase 1 + Cloud Sync).
#[derive(Debug, Parser)]
#[command(name = "notes-cli", version, about = "Account-protected, zero-knowledge Rust notes vault")]
struct Cli {
    /// Path to the local vault directory (contains `vault.meta.json` and encrypted `notes/`).
    #[arg(long, global = true, default_value = "./vault")]
    vault: PathBuf,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Provider {
    /// Koofr 10 GB free forever (WebDAV app password).
    Koofr,
    /// Backblaze B2 10 GB always free (S3-compatible API key).
    B2,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a new account-protected vault with salted Argon2id + AES-256-GCM encryption.
    Init {
        /// Account label or email (used to derive your isolated cloud sync folder prefix).
        #[arg(long)]
        account: String,
    },
    /// Sign into an existing cloud-synced account on a new device and pull all notes.
    Login {
        /// Same account label or email used on your first device.
        #[arg(long)]
        account: String,
        /// Cloud storage provider to download your vault from.
        #[arg(long, value_enum)]
        provider: Provider,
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
    /// Soft-delete a note (keeps an encrypted tombstone for cloud sync).
    Delete { id: Uuid },
    /// Export a decrypted note as portable Markdown with YAML frontmatter.
    Export { id: Uuid, out: PathBuf },
    /// Two-way encrypted sync with Koofr (WebDAV) or Backblaze B2 (S3).
    Sync {
        #[arg(long, value_enum)]
        provider: Provider,
    },
}

fn read_secret(env_var: &str, prompt: &str) -> Result<Zeroizing<String>> {
    if let Ok(val) = std::env::var(env_var) {
        return Ok(Zeroizing::new(val));
    }
    let val = rpassword::prompt_password(prompt)
        .with_context(|| format!("failed to read input for {env_var}"))?;
    Ok(Zeroizing::new(val))
}

fn read_env_required(var: &str, hint: &str) -> Result<String> {
    std::env::var(var)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .with_context(|| format!("missing environment variable {var} ({hint})"))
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

fn build_provider(provider: Provider) -> Result<Box<dyn CloudSync>> {
    match provider {
        Provider::Koofr => {
            let base_url = std::env::var("KOOFR_WEBDAV_URL")
                .unwrap_or_else(|_| "https://app.koofr.net/dav/Koofr".to_string());
            let username = read_env_required("KOOFR_EMAIL", "your Koofr account email")?;
            let password = read_secret("KOOFR_APP_PASSWORD", "Koofr WebDAV app password: ")?;
            Ok(Box::new(WebDavSync::new(WebDavConfig {
                base_url,
                username,
                password,
            })?))
        }
        Provider::B2 => {
            let endpoint = read_env_required(
                "B2_ENDPOINT",
                "e.g. https://s3.us-west-004.backblazeb2.com",
            )?;
            let region = read_env_required("B2_REGION", "e.g. us-west-004")?;
            let bucket = read_env_required("B2_BUCKET", "your private Backblaze B2 bucket name")?;
            let access_key_id = read_env_required("B2_KEY_ID", "your B2 application keyID")?;
            let secret_access_key =
                read_secret("B2_APPLICATION_KEY", "Backblaze B2 applicationKey: ")?;
            Ok(Box::new(S3Sync::new(S3Config {
                endpoint,
                region,
                bucket,
                access_key_id,
                secret_access_key,
            })?))
        }
    }
}

fn unlock_session(vault: &PathBuf) -> Result<VaultSession> {
    let meta = VaultAccount::read_meta(vault)?;
    let passphrase = read_secret(
        "NOTES_PASSPHRASE",
        &format!("Passphrase for {}: ", meta.account_label),
    )?;
    let user_salt = if meta.has_user_salt {
        Some(read_secret("NOTES_USER_SALT", "Secret salt/pepper: ")?)
    } else {
        None
    };

    VaultSession::unlock(
        vault,
        passphrase.as_str(),
        user_salt.as_deref().map(String::as_str),
    )
    .map_err(Into::into)
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Init { account } => {
            let passphrase = read_secret("NOTES_PASSPHRASE", "Create passphrase (min 8 chars): ")?;
            let user_salt =
                read_optional_user_salt("Optional secret salt/pepper (Enter to skip): ")?;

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
            println!(
                "  Extra salt:    {}",
                if meta.has_user_salt {
                    "enabled (required on every device)"
                } else {
                    "random vault salt only"
                }
            );
        }
        Command::Login { account, provider } => {
            let backend = build_provider(provider)?;
            let passphrase = read_secret("NOTES_PASSPHRASE", &format!("Passphrase for {account}: "))?;
            let user_salt =
                read_optional_user_salt("Secret salt/pepper (Enter if none was set): ")?;

            let (session, report) = clone_vault_from_cloud(
                backend.as_ref(),
                &cli.vault,
                &account,
                passphrase.as_str(),
                user_salt.as_deref().map(String::as_str),
            )
            .await?;

            println!("Signed into {} via {}", session.meta().account_label, report.provider);
            println!("  Local vault:  {}", cli.vault.display());
            println!("  Cloud prefix: {}", session.meta().cloud_prefix());
            println!("  Downloaded:   {} note(s)", report.downloaded);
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
        Command::Update {
            id,
            title,
            body,
            tags,
        } => {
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
        Command::Sync { provider } => {
            let backend = build_provider(provider)?;
            let mut session = unlock_session(&cli.vault)?;
            let report = sync_vault(&mut session, backend.as_ref()).await?;
            println!("Synced with {}:", report.provider);
            if report.meta_uploaded {
                println!("  vault.meta.json uploaded (account registered in cloud)");
            }
            println!("  Uploaded:   {}", report.uploaded);
            println!("  Downloaded: {}", report.downloaded);
            println!("  Unchanged:  {}", report.unchanged);
            println!("  Conflicts:  {}", report.conflicts);
        }
    }

    Ok(())
}
