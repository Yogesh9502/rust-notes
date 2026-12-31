//! Core library for Rust Notes.
//!
//! Keeps all business logic independent from the CLI, Windows desktop shell (Tauri v2),
//! and Android app so every platform shares identical storage, encryption, and sync behavior.

pub mod attachments;
pub mod crypto;
pub mod error;
pub mod history;
pub mod index;
pub mod model;
pub mod pairing;
pub mod store;
pub mod sync;
pub mod updater;
pub mod vault;

use std::path::Path;

use uuid::Uuid;
use zeroize::Zeroizing;

pub use crate::{
    attachments::{AttachmentMeta, AttachmentStore, MAX_ATTACHMENT_BYTES},
    crypto::KdfParams,
    error::{NotesError, Result},
    history::{HistoryStore, SnapshotMeta, MAX_SNAPSHOTS_PER_NOTE},
    index::SearchIndex,
    model::{normalize_folder, normalize_tags, Note, NoteSummary},
    pairing::{decode_pairing_code, encode_pairing_code, PAIRING_PREFIX},
    store::NoteStore,
    sync::{
        clone_vault_from_cloud, mirror_vault, replace_vault_from_cloud, sync_vault, CloudSync,
        RemoteObject, S3Config, S3Sync, SyncReport, WebDavConfig, WebDavSync,
    },
    updater::{
        check_github_release, download_release_asset, is_allowed_github_url, is_newer_version,
        sanitize_asset_filename, SemVer, UpdateCheckResult, UpdateStatus, DEFAULT_GITHUB_REPO,
    },
    vault::{VaultAccount, VaultMeta},
};

/// High-level unlocked session combining an account vault, encrypted store,
/// encrypted attachment store, encrypted local history, and ephemeral in-memory FTS5 index.
pub struct VaultSession {
    pub(crate) account: VaultAccount,
    pub(crate) store: NoteStore,
    pub(crate) attachments: AttachmentStore,
    pub(crate) history: HistoryStore,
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
        let attachments = AttachmentStore::new(&account.dir)?;
        let history = HistoryStore::new(&account.dir)?;
        let index = SearchIndex::in_memory()?;
        Ok(Self {
            account,
            store,
            attachments,
            history,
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
        let attachments = AttachmentStore::new(&account.dir)?;
        let history = HistoryStore::new(&account.dir)?;
        let notes = store.load_all(account.master_key(), false)?;
        let mut index = SearchIndex::in_memory()?;
        index.rebuild(&notes)?;
        Ok(Self {
            account,
            store,
            attachments,
            history,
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

    /// Updates an existing note, saving an encrypted local history snapshot if changed.
    pub fn update_note(
        &mut self,
        id: Uuid,
        title: Option<String>,
        body: Option<String>,
        tags: Option<Vec<String>>,
    ) -> Result<Note> {
        let mut note = self.get_note(id)?;
        let prev_hash = note.content_hash.clone();
        let previous = note.clone();
        note.update(title, body, tags);
        if note.content_hash != prev_hash && (!previous.body.trim().is_empty()) {
            let _ = self.history.maybe_record(&previous, self.account.master_key(), false);
        }
        self.store.save(&note, self.account.master_key())?;
        self.index.upsert(&note)?;
        Ok(note)
    }

    /// Duplicates an active note (preserving folder & tags) with a `(Copy)` title suffix.
    pub fn duplicate_note(&mut self, id: Uuid) -> Result<Note> {
        let src = self.get_note(id)?;
        let new_title = format!("{} (Copy)", src.title.trim());
        let mut copy = Note::new(new_title, src.body, src.tags);
        copy.folder = src.folder;
        copy.refresh_hash();
        self.store.save(&copy, self.account.master_key())?;
        self.index.upsert(&copy)?;
        Ok(copy)
    }

    /// Lists encrypted local version snapshots for `id` (newest first).
    pub fn list_note_history(&self, id: Uuid) -> Result<Vec<SnapshotMeta>> {
        self.history.list(id, self.account.master_key())
    }

    /// Loads and decrypts a single snapshot for preview.
    pub fn load_note_snapshot(&self, note_id: Uuid, snapshot_id: &str) -> Result<Note> {
        self.history.load(note_id, snapshot_id, self.account.master_key())
    }

    /// Restores a note's title, tags, folder, and body from an earlier encrypted snapshot.
    pub fn restore_note_snapshot(&mut self, note_id: Uuid, snapshot_id: &str) -> Result<Note> {
        let current = self.get_note(note_id)?;
        let snap = self
            .history
            .load(note_id, snapshot_id, self.account.master_key())?;
        // Preserve the current version in history before overwriting so restore itself is undoable.
        let _ = self.history.maybe_record(&current, self.account.master_key(), true);

        let mut restored = current;
        restored.folder = snap.folder;
        restored.update(Some(snap.title), Some(snap.body), Some(snap.tags));
        self.store.save(&restored, self.account.master_key())?;
        self.index.upsert(&restored)?;
        Ok(restored)
    }

    /// Pins or unpins a note, re-encrypts it, and refreshes the search index.
    pub fn set_pinned(&mut self, id: Uuid, pinned: bool) -> Result<Note> {
        let mut note = self.get_note(id)?;
        note.set_pinned(pinned);
        self.store.save(&note, self.account.master_key())?;
        self.index.upsert(&note)?;
        Ok(note)
    }

    /// Assigns or clears a note's folder/notebook, re-encrypts it, and refreshes search.
    pub fn set_folder(&mut self, id: Uuid, folder: Option<String>) -> Result<Note> {
        let mut note = self.get_note(id)?;
        note.set_folder(folder);
        self.store.save(&note, self.account.master_key())?;
        self.index.upsert(&note)?;
        Ok(note)
    }

    /// Finds all active notes containing a `[[Wiki Link]]` matching this note's title.
    pub fn get_backlinks(&self, id: Uuid) -> Result<Vec<NoteSummary>> {
        let target = self.get_note(id)?;
        let needle = format!("[[{}]]", target.title.trim().to_lowercase());
        if target.title.trim().is_empty() {
            return Ok(Vec::new());
        }
        let notes = self.store.load_all(self.account.master_key(), false)?;
        Ok(notes
            .into_iter()
            .filter(|n| n.id != id && n.body.to_lowercase().contains(&needle))
            .map(|n| n.summary())
            .collect())
    }

    /// Soft-deletes a note (keeps an encrypted tombstone for Trash restore and cloud sync).
    pub fn delete_note(&mut self, id: Uuid) -> Result<()> {
        let mut note = self.get_note(id)?;
        note.mark_deleted();
        self.store.save(&note, self.account.master_key())?;
        self.index.remove(id)?;
        Ok(())
    }

    /// Restores a soft-deleted note from Trash and re-indexes it.
    pub fn restore_note(&mut self, id: Uuid) -> Result<Note> {
        let mut note = self.store.load(id, self.account.master_key())?;
        if note.deleted {
            note.restore();
            self.store.save(&note, self.account.master_key())?;
            self.index.upsert(&note)?;
        }
        Ok(note)
    }

    /// Permanently deletes a trashed note from local disk and version history,
    /// and marks it purged in `sync_state.json` so cloud sync removes remote copies too.
    pub fn purge_note(&mut self, id: Uuid) -> Result<()> {
        let note = self.store.load(id, self.account.master_key())?;
        if !note.deleted {
            return Err(NotesError::InvalidNoteFormat(
                "move the note to Trash before permanently deleting it".into(),
            ));
        }
        self.store.delete_permanent(id)?;
        let _ = self.history.delete_all(id);
        self.index.remove(id)?;
        sync::SyncState::mark_purged(&self.account.dir, id)?;
        Ok(())
    }

    /// Permanently deletes every note currently in Trash and returns the count removed.
    pub fn empty_trash(&mut self) -> Result<usize> {
        let ids: Vec<Uuid> = self.list_trash()?.into_iter().map(|s| s.id).collect();
        let count = ids.len();
        for id in ids {
            self.purge_note(id)?;
        }
        Ok(count)
    }

    /// Lists summaries for all non-deleted notes (pinned first, then newest edit).
    pub fn list_notes(&self) -> Result<Vec<NoteSummary>> {
        let mut notes = self.store.load_all(self.account.master_key(), false)?;
        notes.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated_at.cmp(&a.updated_at)));
        Ok(notes.iter().map(Note::summary).collect())
    }

    /// Lists soft-deleted notes currently in Trash (newest deletion first).
    pub fn list_trash(&self) -> Result<Vec<NoteSummary>> {
        let notes = self.store.load_all(self.account.master_key(), true)?;
        Ok(notes
            .iter()
            .filter(|n| n.deleted)
            .map(Note::summary)
            .collect())
    }

    /// Searches decrypted notes via the in-memory SQLite FTS5 index.
    pub fn search_notes(&self, query: &str) -> Result<Vec<NoteSummary>> {
        self.index.search(query)
    }

    /// Exports a single note to a plain Markdown file with YAML frontmatter.
    pub fn export_markdown(&self, id: Uuid, dest: impl AsRef<Path>) -> Result<()> {
        self.store.export_markdown(id, self.account.master_key(), dest)
    }

    /// Exports all active notes as a single portable Markdown backup document.
    pub fn export_all_markdown(&self) -> Result<String> {
        let mut notes = self.store.load_all(self.account.master_key(), false)?;
        notes.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated_at.cmp(&a.updated_at)));
        let sections: Vec<String> = notes.iter().map(Note::to_markdown).collect();
        Ok(sections.join("\n\n<!-- note separator -->\n\n"))
    }

    /// Encrypts and saves an image or file attachment locally (max 5 MiB).
    pub fn save_attachment(
        &self,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
    ) -> Result<AttachmentMeta> {
        self.attachments
            .save(filename, mime_type, bytes, self.account.master_key())
    }

    /// Loads and decrypts an attachment by UUID.
    pub fn load_attachment(&self, id: Uuid) -> Result<(AttachmentMeta, Zeroizing<Vec<u8>>)> {
        self.attachments.load(id, self.account.master_key())
    }

    /// Lists metadata for all local encrypted attachments.
    pub fn list_attachments(&self) -> Result<Vec<AttachmentMeta>> {
        self.attachments.list_meta(self.account.master_key())
    }

    /// Deletes a local encrypted attachment by UUID.
    pub fn delete_attachment(&self, id: Uuid) -> Result<()> {
        self.attachments.delete(id)
    }

    /// Safely rotates the vault passphrase (and optional secret salt/pepper).
    ///
    /// Verifies current credentials first, re-encrypts every note (including Trash tombstones)
    /// and every attachment in memory before writing atomically to disk, and increments
    /// `vault.meta.json`'s `key_version` so the next cloud sync pushes all rotated blobs.
    pub fn rotate_credentials(
        &mut self,
        current_passphrase: &str,
        current_user_salt: Option<&str>,
        new_passphrase: &str,
        new_user_salt: Option<&str>,
    ) -> Result<()> {
        self.account
            .verify_current_credentials(current_passphrase, current_user_salt)?;

        let (next_meta, new_key) = self
            .account
            .prepare_rotation(new_passphrase, new_user_salt)?;

        let old_key = self.account.master_key();

        // Pre-encrypt all notes and attachments in memory so partial failure never corrupts disk.
        let notes = self.store.load_all(old_key, true)?;
        let mut reencrypted_notes = Vec::with_capacity(notes.len());
        for note in notes {
            let json = serde_json::to_vec(&note)?;
            let blob = crate::crypto::encrypt_with_key(&json, &new_key)?;
            reencrypted_notes.push((note.id, blob));
        }

        let mut reencrypted_attachments = Vec::new();
        for att_id in self.attachments.list_ids()? {
            let (meta, bytes) = self.attachments.load(att_id, old_key)?;
            let blob = crate::attachments::encode_and_encrypt(&meta, &bytes, &new_key)?;
            reencrypted_attachments.push((att_id, blob));
        }

        for (id, blob) in reencrypted_notes {
            self.store.save_raw(id, &blob)?;
        }
        for (id, blob) in reencrypted_attachments {
            self.attachments.save_raw(id, &blob)?;
        }

        self.account.commit_rotation(next_meta, new_key)?;
        Ok(())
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

    #[test]
    fn phase_5a_pin_trash_restore_and_backwards_compat() {
        let dir = tempdir().unwrap();
        let mut session =
            VaultSession::create(dir.path(), "pin@notes.local", "super-secret-pass", None).unwrap();

        let older = session
            .create_note("Older Note", "Keep this pinned at top.", vec!["work".into()])
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(15));
        let newer = session
            .create_note("Newer Note", "Recent unpinned note.", vec!["work".into()])
            .unwrap();

        // Newer comes first before pinning.
        assert_eq!(session.list_notes().unwrap()[0].id, newer.id);

        // Pinning puts older above newer in both list and FTS5 search!
        session.set_pinned(older.id, true).unwrap();
        assert_eq!(session.list_notes().unwrap()[0].id, older.id);
        assert!(session.list_notes().unwrap()[0].pinned);
        assert_eq!(session.search_notes("note").unwrap()[0].id, older.id);

        // Export all contains both active notes and pinned marker.
        let dump = session.export_all_markdown().unwrap();
        assert!(dump.contains("pinned: true"));
        assert!(dump.contains("Older Note"));
        assert!(dump.contains("Newer Note"));

        // Soft delete moves note to Trash; restore brings it back cleanly.
        session.delete_note(older.id).unwrap();
        assert_eq!(session.list_notes().unwrap().len(), 1);
        let trash = session.list_trash().unwrap();
        assert_eq!(trash.len(), 1);
        assert_eq!(trash[0].id, older.id);

        let restored = session.restore_note(older.id).unwrap();
        assert!(!restored.deleted);
        assert_eq!(session.list_trash().unwrap().len(), 0);
        assert_eq!(session.list_notes().unwrap().len(), 2);
        assert_eq!(session.search_notes("pinned").unwrap().len(), 1);

        // Backwards compatibility: pre-5A JSON without `pinned` deserializes with pinned = false.
        let legacy_json = serde_json::json!({
            "id": Uuid::new_v4(),
            "title": "Legacy",
            "tags": [],
            "body": "Created before pinned existed",
            "created_at": "2026-12-29T00:00:00Z",
            "updated_at": "2026-12-29T00:00:00Z",
            "deleted": false,
            "content_hash": "abc"
        });
        let legacy: Note = serde_json::from_value(legacy_json).unwrap();
        assert!(!legacy.pinned);
        assert_eq!(legacy.folder, None);
    }

    #[test]
    fn phase_6_folders_backlinks_and_hash_stability() {
        let dir = tempdir().unwrap();
        let mut session =
            VaultSession::create(dir.path(), "p6@notes.local", "super-secret-pass", None).unwrap();

        let mut base = Note::new("Hash Check", "Same body.", vec!["rust".into()]);
        let hash_without_folder = base.content_hash.clone();
        base.folder = None;
        base.refresh_hash();
        assert_eq!(base.content_hash, hash_without_folder);

        let target = session
            .create_note("Rust Learning", "Master ownership and async.", vec!["rust".into()])
            .unwrap();
        let linker = session
            .create_note(
                "Daily Plan",
                "Read chapters for [[rust learning]] tonight.",
                vec!["plan".into()],
            )
            .unwrap();
        let _unrelated = session
            .create_note("Groceries", "Buy coffee.", vec!["home".into()])
            .unwrap();

        // Set & clear folder normalization + FTS searchability + Markdown export.
        let moved = session
            .set_folder(target.id, Some("  /Study Notes/  ".into()))
            .unwrap();
        assert_eq!(moved.folder.as_deref(), Some("Study Notes"));
        assert_eq!(session.search_notes("Study").unwrap()[0].id, target.id);
        assert_eq!(
            session.search_notes("Study").unwrap()[0].folder.as_deref(),
            Some("Study Notes")
        );
        let md = moved.to_markdown();
        assert!(md.contains("folder: \"Study Notes\""));

        let cleared = session.set_folder(target.id, Some("   ".into())).unwrap();
        assert_eq!(cleared.folder, None);

        // Case-insensitive [[Wiki Link]] backlink discovery.
        let backlinks = session.get_backlinks(target.id).unwrap();
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].id, linker.id);
        assert!(session.get_backlinks(linker.id).unwrap().is_empty());

        // Smart-view summary fields: open_tasks skips fenced code blocks, has_attachments detects rattach://.
        let smart = session
            .create_note(
                "Smart View Test",
                "- [ ] Real task\n- [x] Done task\n```\n- [ ] Fake code task\n```\n![img](rattach://00000000-0000-0000-0000-000000000001)",
                vec![],
            )
            .unwrap();
        let sum = smart.summary();
        assert_eq!(sum.open_tasks, 1);
        assert!(sum.has_attachments);
        let found = session.search_notes("Smart View").unwrap();
        assert_eq!(found[0].open_tasks, 1);
        assert!(found[0].has_attachments);
    }

    #[test]
    fn v1_2_history_and_duplicate() {
        let dir = tempdir().unwrap();
        let mut session =
            VaultSession::create(dir.path(), "hist@notes.local", "super-secret-pass", None).unwrap();

        let n = session
            .create_note("Draft", "Original body v1", vec!["ideas".into()])
            .unwrap();
        session.set_folder(n.id, Some("Writing".into())).unwrap();

        // Duplicate preserves folder, tags, and body with `(Copy)` suffix.
        let dup = session.duplicate_note(n.id).unwrap();
        assert_eq!(dup.title, "Draft (Copy)");
        assert_eq!(dup.folder.as_deref(), Some("Writing"));
        assert_eq!(dup.tags, vec!["ideas"]);
        assert_eq!(dup.body, "Original body v1");

        // Updating a non-empty note saves an encrypted snapshot on disk.
        session
            .update_note(n.id, None, Some("Updated body v2".into()), None)
            .unwrap();
        let hist = session.list_note_history(n.id).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].title, "Draft");

        // Ensure snapshot bytes on disk are encrypted (no plaintext leakage).
        let snap_path = dir
            .path()
            .join("history")
            .join(n.id.to_string())
            .join(format!("{}.rsnap", hist[0].id));
        let raw_snap = std::fs::read(snap_path).unwrap();
        assert!(!String::from_utf8_lossy(&raw_snap).contains("Original body v1"));

        // Restoring rolls back cleanly AND preserves v2 in history.
        let restored = session.restore_note_snapshot(n.id, &hist[0].id).unwrap();
        assert_eq!(restored.body, "Original body v1");
        assert_eq!(session.list_note_history(n.id).unwrap().len(), 2);
    }

    #[test]
    fn v1_6_purge_note_and_empty_trash() {
        let dir = tempdir().unwrap();
        let mut session =
            VaultSession::create(dir.path(), "purge@notes.local", "super-secret-pass", None)
                .unwrap();

        let n1 = session.create_note("Keep", "stay alive", vec![]).unwrap();
        let n2 = session.create_note("Trash A", "old draft", vec![]).unwrap();
        let n3 = session.create_note("Trash B", "another draft", vec![]).unwrap();
        session
            .update_note(n2.id, None, Some("old draft v2".into()), None)
            .unwrap();

        // Active notes cannot be purged directly without moving to Trash first.
        assert!(session.purge_note(n1.id).is_err());

        session.delete_note(n2.id).unwrap();
        session.delete_note(n3.id).unwrap();
        assert_eq!(session.list_trash().unwrap().len(), 2);

        // Permanently delete single trashed note + verify .rnote, history, and purged marker.
        session.purge_note(n2.id).unwrap();
        assert!(!dir.path().join("notes").join(format!("{}.rnote", n2.id)).exists());
        assert!(!dir.path().join("history").join(n2.id.to_string()).exists());
        let st = sync::SyncState::load(dir.path()).unwrap();
        assert!(st.purged.contains(&n2.id));
        assert_eq!(session.list_trash().unwrap().len(), 1);

        // Empty remaining Trash.
        assert_eq!(session.empty_trash().unwrap(), 1);
        assert!(session.list_trash().unwrap().is_empty());
        assert_eq!(session.list_notes().unwrap().len(), 1);
        assert_eq!(session.list_notes().unwrap()[0].id, n1.id);
    }
}
