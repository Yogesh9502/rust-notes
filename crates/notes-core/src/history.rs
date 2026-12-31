//! Encrypted local note version history snapshots.
//!
//! Snapshots live inside `<vault_dir>/history/<note_uuid>/` and are encrypted with
//! the exact same AES-256-GCM `MasterKey` as notes — zero plaintext ever touches disk.
//! Keeps the latest [`MAX_SNAPSHOTS_PER_NOTE`] versions per note and is ignored by cloud sync.

use std::{fs, path::{Path, PathBuf}};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    crypto::{decrypt_with_key, encrypt_with_key, MasterKey},
    error::{NotesError, Result},
    model::Note,
};

pub const HISTORY_DIR_NAME: &str = "history";
pub const MAX_SNAPSHOTS_PER_NOTE: usize = 10;
const MIN_SNAPSHOT_INTERVAL_SECS: i64 = 45;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: String,
    pub note_id: Uuid,
    pub saved_at: DateTime<Utc>,
    pub title: String,
    pub word_count: usize,
    pub content_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotPayload {
    pub saved_at: DateTime<Utc>,
    pub note: Note,
}

pub struct HistoryStore {
    root: PathBuf,
}

impl HistoryStore {
    pub fn new(vault_dir: impl AsRef<Path>) -> Result<Self> {
        let root = vault_dir.as_ref().join(HISTORY_DIR_NAME);
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    fn note_dir(&self, note_id: Uuid) -> PathBuf {
        self.root.join(note_id.to_string())
    }

    fn snapshot_path(&self, note_id: Uuid, snapshot_id: &str) -> Result<PathBuf> {
        // Guard against path traversal if an invalid snapshot ID is supplied.
        let safe = snapshot_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !safe || snapshot_id.is_empty() {
            return Err(NotesError::InvalidNoteFormat("invalid snapshot ID".into()));
        }
        Ok(self.note_dir(note_id).join(format!("{snapshot_id}.rsnap")))
    }

    /// Saves an encrypted snapshot if the note changed meaningfully since the latest snapshot.
    /// Returns `Ok(true)` when a new snapshot was written, `Ok(false)` when skipped.
    pub fn maybe_record(&self, previous_note: &Note, key: &MasterKey, force: bool) -> Result<bool> {
        if previous_note.deleted {
            return Ok(false);
        }
        let dir = self.note_dir(previous_note.id);
        fs::create_dir_all(&dir)?;

        if let Ok(existing) = self.list(previous_note.id, key) {
            if let Some(latest) = existing.first() {
                if latest.content_hash == previous_note.content_hash {
                    return Ok(false);
                }
                if !force
                    && (Utc::now() - latest.saved_at).num_seconds() < MIN_SNAPSHOT_INTERVAL_SECS
                {
                    return Ok(false);
                }
            }
        }

        let now = Utc::now();
        let snap_id = format!("{}-{}", now.timestamp_millis(), &Uuid::new_v4().simple().to_string()[..6]);
        let payload = SnapshotPayload {
            saved_at: now,
            note: previous_note.clone(),
        };
        let plain = serde_json::to_vec(&payload)?;
        let blob = encrypt_with_key(&plain, key)?;
        fs::write(dir.join(format!("{snap_id}.rsnap")), blob)?;

        self.prune(previous_note.id)?;
        Ok(true)
    }

    /// Lists decrypted metadata for a note's snapshots (newest first).
    pub fn list(&self, note_id: Uuid, key: &MasterKey) -> Result<Vec<SnapshotMeta>> {
        let dir = self.note_dir(note_id);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut items = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("rsnap") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let raw = match fs::read(&path) {
                Ok(b) => b,
                Err(_) => continue,
            };
            let Ok(plain) = decrypt_with_key(&raw, key) else {
                continue;
            };
            let Ok(payload) = serde_json::from_slice::<SnapshotPayload>(&plain) else {
                continue;
            };
            let word_count = payload.note.body.split_whitespace().count();
            items.push(SnapshotMeta {
                id: stem.to_string(),
                note_id,
                saved_at: payload.saved_at,
                title: payload.note.title,
                word_count,
                content_hash: payload.note.content_hash,
            });
        }
        items.sort_by(|a, b| b.saved_at.cmp(&a.saved_at));
        Ok(items)
    }

    /// Loads and decrypts a single historical note snapshot.
    pub fn load(&self, note_id: Uuid, snapshot_id: &str, key: &MasterKey) -> Result<Note> {
        let path = self.snapshot_path(note_id, snapshot_id)?;
        if !path.exists() {
            return Err(NotesError::NoteNotFound(note_id));
        }
        let raw = fs::read(path)?;
        let plain = decrypt_with_key(&raw, key)?;
        let payload: SnapshotPayload = serde_json::from_slice(&plain)?;
        Ok(payload.note)
    }

    /// Deletes all local encrypted version snapshots for a permanently purged note.
    pub fn delete_all(&self, note_id: Uuid) -> Result<()> {
        let dir = self.note_dir(note_id);
        if dir.exists() {
            fs::remove_dir_all(dir)?;
        }
        Ok(())
    }

    fn prune(&self, note_id: Uuid) -> Result<()> {
        let dir = self.note_dir(note_id);
        if !dir.exists() {
            return Ok(());
        }
        let mut files: Vec<(String, PathBuf)> = fs::read_dir(dir)?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rsnap"))
            .filter_map(|p| {
                let stem = p.file_stem()?.to_str()?.to_string();
                Some((stem, p))
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in files.into_iter().skip(MAX_SNAPSHOTS_PER_NOTE) {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }
}
