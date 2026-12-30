//! Core library for Rust Notes.
//!
//! Keeps all business logic independent from the CLI, Windows desktop shell (Tauri v2),
//! and Android app so every platform shares identical storage, encryption, and sync behavior.

pub mod crypto;
pub mod error;
pub mod index;
pub mod model;
pub mod store;
pub mod sync;
pub mod vault;

use std::path::Path;

use uuid::Uuid;

pub use crate::{
    crypto::KdfParams,
    error::{NotesError, Result},
    index::SearchIndex,
    model::{normalize_tags, Note, NoteSummary},
    store::NoteStore,
    sync::{
        clone_vault_from_cloud, sync_vault, CloudSync, RemoteObject, S3Config, S3Sync, SyncReport,
        WebDavConfig, WebDavSync,
    },
    vault::{VaultAccount, VaultMeta},
};

/// High-level unlocked session combining an account vault, encrypted store,
/// and ephemeral in-memory FTS5 search index.
pub struct VaultSession {
    pub(crate) account: VaultAccount,
    pub(crate) store: NoteStore,
    pub(crate) index: SearchIndex,
}

impl VaultSession {
    /// Creates a new account-protected vault and opens an unlocked session.
    pub fn create(
        vault_dir: impl AsRef<Path>,
        account_label: &str,
        passphrase: &str,
        user_salt: Option<&str>,
    ) -> Result<Self> {
        let account = VaultAccount::create(&vault_dir, account_label, passphrase, user_salt)?;
        let store = NoteStore::new(&account.dir)?;
        let index = SearchIndex::in_memory()?;
        Ok(Self {
            account,
            store,
            index,
        })
    }

    /// Unlocks an existing vault and builds its in-memory FTS5 search index.
    pub fn unlock(
        vault_dir: impl AsRef<Path>,
        passphrase: &str,
        user_salt: Option<&str>,
    ) -> Result<Self> {
        let account = VaultAccount::unlock(&vault_dir, passphrase, user_salt)?;
        let store = NoteStore::new(&account.dir)?;
        let notes = store.load_all(account.master_key(), false)?;
        let mut index = SearchIndex::in_memory()?;
        index.rebuild(&notes)?;
        Ok(Self {
            account,
            store,
            index,
        })
    }

    /// Returns public account metadata (safe to display or sync).
    pub fn meta(&self) -> &VaultMeta {
        &self.account.meta
    }

    /// Creates, encrypts, indexes, and saves a new note.
    pub fn create_note(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        tags: Vec<String>,
    ) -> Result<Note> {
        let note = Note::new(title, body, tags);
        self.store.save(&note, self.account.master_key())?;
        self.index.upsert(&note)?;
        Ok(note)
    }

    /// Loads and decrypts a single active note by UUID.
    pub fn get_note(&self, id: Uuid) -> Result<Note> {
        let note = self.store.load(id, self.account.master_key())?;
        if note.deleted {
            return Err(NotesError::NoteNotFound(id));
        }
        Ok(note)
    }

    /// Updates an existing note, re-encrypts it, and refreshes the search index.
    pub fn update_note(
        &mut self,
        id: Uuid,
        title: Option<String>,
        body: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Result<Note> {
        let mut note = self.get_note(id)?;
        note.update(title, body, tags);
        self.store.save(&note, self.account.master_key())?;
        self.index.upsert(&note)?;
        Ok(note)
    }

    /// Soft-deletes a note (keeps an encrypted tombstone for Phase 3 cloud sync).
    pub fn delete_note(&mut self, id: Uuid) -> Result<()> {
        let mut note = self.get_note(id)?;
        note.mark_deleted();
        self.store.save(&note, self.account.master_key())?;
        self.index.remove(id)?;
        Ok(())
    }

    /// Lists summaries for all non-deleted notes sorted by newest edit first.
    pub fn list_notes(&self) -> Result<Vec<NoteSummary>> {
        let notes = self.store.load_all(self.account.master_key(), false)?;
        Ok(notes.iter().map(Note::summary).collect())
    }

    /// Searches decrypted notes via the in-memory SQLite FTS5 index.
    pub fn search_notes(&self, query: &str) -> Result<Vec<NoteSummary>> {
        self.index.search(query)
    }

    /// Exports a single note to a plain Markdown file with YAML frontmatter.
    pub fn export_markdown(&self, id: Uuid, dest: impl AsRef<Path>) -> Result<()> {
        self.store.export_markdown(id, self.account.master_key(), dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{decrypt_envelope, encrypt_envelope};
    use tempfile::tempdir;

    fn fast_kdf() -> KdfParams {
        KdfParams {
            m_cost_kib: 1024,
            t_cost: 1,
            p_cost: 1,
        }
    }

    #[test]
    fn salted_envelope_roundtrip_and_wrong_inputs_fail() {
        let secret = b"top secret rust note";
        let params = fast_kdf();

        let env = encrypt_envelope(secret, "correct-horse-battery", Some("my-pepper"), params)
            .expect("encrypt should succeed");

        let decrypted = decrypt_envelope(&env, "correct-horse-battery", Some("my-pepper"), params)
            .expect("decrypt with matching passphrase + salt should succeed");
        assert_eq!(decrypted.as_slice(), secret);

        // Wrong passphrase must fail
        assert!(decrypt_envelope(&env, "wrong-passphrase", Some("my-pepper"), params).is_err());
        // Missing or wrong user salt/pepper must fail
        assert!(decrypt_envelope(&env, "correct-horse-battery", None, params).is_err());
        assert!(decrypt_envelope(&env, "correct-horse-battery", Some("other"), params).is_err());
    }

    #[test]
    fn vault_account_encrypts_on_disk_and_verifies_credentials() {
        let dir = tempdir().unwrap();
        let params = fast_kdf();

        let account =
            VaultAccount::create_with_params(dir.path(), "Me@Example.com", "strong-pass-123", Some("salt-99"), params)
                .unwrap();
        assert!(account.meta.has_user_salt);
        assert!(account.meta.cloud_prefix().starts_with("rust-notes/"));

        let store = NoteStore::new(dir.path()).unwrap();
        let note = Note::new("Grocery List", "Buy milk and Rust Book", vec!["Personal".into(), "#shopping".into()]);
        store.save(&note, account.master_key()).unwrap();

        // Raw encrypted file must not contain plaintext title or body
        let raw_bytes = std::fs::read(store.note_path(note.id)).unwrap();
        let raw_text = String::from_utf8_lossy(&raw_bytes);
        assert!(!raw_text.contains("Grocery List"));
        assert!(!raw_text.contains("Rust Book"));

        // Unlock with wrong password or wrong salt fails
        assert!(VaultAccount::unlock(dir.path(), "wrong-pass-123", Some("salt-99")).is_err());
        assert!(VaultAccount::unlock(dir.path(), "strong-pass-123", Some("wrong-salt")).is_err());

        // Unlock with correct credentials succeeds
        let unlocked = VaultAccount::unlock(dir.path(), "strong-pass-123", Some("salt-99")).unwrap();
        let loaded = store.load(note.id, unlocked.master_key()).unwrap();
        assert_eq!(loaded.title, "Grocery List");
        assert_eq!(loaded.tags, vec!["personal", "shopping"]);
    }

    #[test]
    fn session_crud_search_tombstone_and_export() {
        let dir = tempdir().unwrap();
        let mut session = VaultSession::create(dir.path(), "dev@notes.local", "super-secret-pass", Some("pepper"))
            .unwrap();

        let n1 = session
            .create_note("Learning Rust", "Ownership, borrowing, and Tauri v2 notes app.", vec!["rust".into()])
            .unwrap();
        let _n2 = session
            .create_note("Cloud Plan", "Use Koofr WebDAV and Backblaze B2 for zero cost sync.", vec!["cloud".into()])
            .unwrap();

        // Full-text search matches title, tags, and body (including punctuation safely)
        assert_eq!(session.search_notes("ownership").unwrap().len(), 1);
        assert_eq!(session.search_notes("koofr").unwrap().len(), 1);
        assert_eq!(session.search_notes("rust").unwrap()[0].id, n1.id);

        // Update + re-search
        session
            .update_note(n1.id, None, Some("Updated body with Argon2id encryption.".into()), None)
            .unwrap();
        assert_eq!(session.search_notes("argon2id").unwrap().len(), 1);

        // Export to portable Markdown
        let md_path = dir.path().join("export.md");
        session.export_markdown(n1.id, &md_path).unwrap();
        let md = std::fs::read_to_string(&md_path).unwrap();
        assert!(md.contains("title: \"Learning Rust\""));
        assert!(md.contains("Argon2id encryption"));

        // Soft delete removes from list and search, leaves encrypted tombstone for sync
        session.delete_note(n1.id).unwrap();
        assert_eq!(session.list_notes().unwrap().len(), 1);
        assert!(session.search_notes("argon2id").unwrap().is_empty());
        assert!(session.get_note(n1.id).is_err());

        // Re-unlock from disk confirms persistence and search rebuild
        drop(session);
        let reopened = VaultSession::unlock(dir.path(), "super-secret-pass", Some("pepper")).unwrap();
        assert_eq!(reopened.list_notes().unwrap().len(), 1);
        assert_eq!(reopened.search_notes("backblaze").unwrap().len(), 1);
    }
}
