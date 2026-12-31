use std::{
    fs,
    path::{Path, PathBuf},
};

use uuid::Uuid;

use crate::{
    crypto::{decrypt_with_key, encrypt_with_key, MasterKey},
    error::{NotesError, Result},
    model::Note,
};

pub const ENCRYPTED_NOTE_EXT: &str = "rnote";

/// Encrypted local note storage backed by `<vault_dir>/notes/<uuid>.rnote`.
///
/// Every note is JSON-serialized and encrypted with AES-256-GCM before touching disk,
/// so neither note titles nor contents appear in plaintext on disk or in cloud storage.
pub struct NoteStore {
    notes_dir: PathBuf,
}

impl NoteStore {
    pub fn new(vault_dir: impl AsRef<Path>) -> Result<Self> {
        let notes_dir = vault_dir.as_ref().join("notes");
        fs::create_dir_all(&notes_dir)?;
        Ok(Self { notes_dir })
    }

    pub fn note_path(&self, id: Uuid) -> PathBuf {
        self.notes_dir.join(format!("{id}.{ENCRYPTED_NOTE_EXT}"))
    }

    /// Encrypts and atomically writes a note (`tmp` + `rename` prevents partial corruption).
    pub fn save(&self, note: &Note, key: &MasterKey) -> Result<()> {
        let json = serde_json::to_vec(note)?;
        let blob = encrypt_with_key(&json, key)?;

        let final_path = self.note_path(note.id);
        let tmp_path = self.notes_dir.join(format!("{}.{}.tmp", note.id, Uuid::new_v4()));
        fs::write(&tmp_path, blob)?;
        fs::rename(&tmp_path, &final_path)?;
        Ok(())
    }

    /// Loads and decrypts a single note by UUID.
    pub fn load(&self, id: Uuid, key: &MasterKey) -> Result<Note> {
        let path = self.note_path(id);
        if !path.exists() {
            return Err(NotesError::NoteNotFound(id));
        }
        let blob = fs::read(path)?;
        let plaintext = decrypt_with_key(&blob, key)?;
        let note: Note = serde_json::from_slice(&plaintext)?;
        Ok(note)
    }

    /// Loads and decrypts all notes in the vault (including tombstones if `include_deleted` is true).
    pub fn load_all(&self, key: &MasterKey, include_deleted: bool) -> Result<Vec<Note>> {
        let mut notes = Vec::new();
        for entry in fs::read_dir(&self.notes_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some(ENCRYPTED_NOTE_EXT) {
                continue;
            }
            let blob = fs::read(&path)?;
            let plaintext = decrypt_with_key(&blob, key)?;
            let note: Note = serde_json::from_slice(&plaintext)?;
            if include_deleted || !note.deleted {
                notes.push(note);
            }
        }
        notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(notes)
    }

    /// Exports a decrypted note to a plain Markdown file (for backups / portability).
    pub fn export_markdown(&self, id: Uuid, key: &MasterKey, dest: impl AsRef<Path>) -> Result<()> {
        let note = self.load(id, key)?;
        if let Some(parent) = dest.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(dest, note.to_markdown())?;
        Ok(())
    }

    /// Lists all note UUIDs present on disk as encrypted `.rnote` files (including tombstones).
    pub fn list_ids(&self) -> Result<Vec<Uuid>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.notes_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some(ENCRYPTED_NOTE_EXT) {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                if let Ok(id) = Uuid::parse_str(stem) {
                    ids.push(id);
                }
            }
        }
        ids.sort();
        Ok(ids)
    }

    /// Reads the raw encrypted `.rnote` bytes without decrypting (used for cloud upload).
    pub fn load_raw(&self, id: Uuid) -> Result<Vec<u8>> {
        let path = self.note_path(id);
        if !path.exists() {
            return Err(NotesError::NoteNotFound(id));
        }
        Ok(fs::read(path)?)
    }

    /// Atomically writes already-encrypted `.rnote` bytes received from cloud storage.
    pub fn save_raw(&self, id: Uuid, blob: &[u8]) -> Result<()> {
        let final_path = self.note_path(id);
        let tmp_path = self.notes_dir.join(format!("{}.{}.tmp", id, Uuid::new_v4()));
        fs::write(&tmp_path, blob)?;
        fs::rename(&tmp_path, &final_path)?;
        Ok(())
    }

    /// Permanently removes a note's encrypted `.rnote` file from local disk.
    pub fn delete_permanent(&self, id: Uuid) -> Result<()> {
        let path = self.note_path(id);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}
