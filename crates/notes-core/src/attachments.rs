use std::{
    fs,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{
    crypto::{decrypt_with_key, encrypt_with_key, MasterKey},
    error::{NotesError, Result},
};

pub const ENCRYPTED_ATTACHMENT_EXT: &str = "rbin";
pub const MAX_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024; // 5 MiB cap keeps sync fast on Android
const ATTACHMENT_MAGIC: &[u8; 4] = b"RB01";
const ATTACHMENT_VERSION: u8 = 1;

/// Metadata stored inside each encrypted `<uuid>.rbin` attachment payload.
/// Neither the filename nor MIME type is visible to cloud storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub id: Uuid,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: usize,
    pub created_at: DateTime<Utc>,
}

/// Encrypted local attachment storage backed by `<vault_dir>/attachments/<uuid>.rbin`.
pub struct AttachmentStore {
    dir: PathBuf,
}

impl AttachmentStore {
    pub fn new(vault_dir: impl AsRef<Path>) -> Result<Self> {
        let dir = vault_dir.as_ref().join("attachments");
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn attachment_path(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("{id}.{ENCRYPTED_ATTACHMENT_EXT}"))
    }

    /// Packs `meta` + `bytes`, encrypts with AES-256-GCM, and atomically writes `<id>.rbin`.
    pub fn save(
        &self,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        key: &MasterKey,
    ) -> Result<AttachmentMeta> {
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(NotesError::AttachmentTooLarge {
                max_mb: MAX_ATTACHMENT_BYTES / (1024 * 1024),
            });
        }

        let safe_name = sanitize_filename(filename);
        let meta = AttachmentMeta {
            id: Uuid::new_v4(),
            filename: safe_name,
            mime_type: if mime_type.trim().is_empty() {
                "application/octet-stream".to_string()
            } else {
                mime_type.trim().to_string()
            },
            size_bytes: bytes.len(),
            created_at: Utc::now(),
        };

        let blob = encode_and_encrypt(&meta, bytes, key)?;
        self.save_raw(meta.id, &blob)?;
        Ok(meta)
    }

    /// Loads and decrypts an attachment's metadata and raw bytes.
    pub fn load(&self, id: Uuid, key: &MasterKey) -> Result<(AttachmentMeta, Zeroizing<Vec<u8>>)> {
        let path = self.attachment_path(id);
        if !path.exists() {
            return Err(NotesError::AttachmentNotFound(id));
        }
        let blob = fs::read(path)?;
        decrypt_and_decode(&blob, key)
    }

    /// Lists metadata for all encrypted attachments stored locally (newest first).
    pub fn list_meta(&self, key: &MasterKey) -> Result<Vec<AttachmentMeta>> {
        let mut items = Vec::new();
        for id in self.list_ids()? {
            if let Ok((meta, _)) = self.load(id, key) {
                items.push(meta);
            }
        }
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(items)
    }

    /// Lists all attachment UUIDs on disk.
    pub fn list_ids(&self) -> Result<Vec<Uuid>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some(ENCRYPTED_ATTACHMENT_EXT) {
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

    pub fn load_raw(&self, id: Uuid) -> Result<Vec<u8>> {
        let path = self.attachment_path(id);
        if !path.exists() {
            return Err(NotesError::AttachmentNotFound(id));
        }
        Ok(fs::read(path)?)
    }

    pub fn save_raw(&self, id: Uuid, blob: &[u8]) -> Result<()> {
        let final_path = self.attachment_path(id);
        let tmp_path = self.dir.join(format!("{}.{}.tmp", id, Uuid::new_v4()));
        fs::write(&tmp_path, blob)?;
        fs::rename(&tmp_path, &final_path)?;
        Ok(())
    }

    pub fn delete(&self, id: Uuid) -> Result<()> {
        let path = self.attachment_path(id);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

pub(crate) fn encode_and_encrypt(
    meta: &AttachmentMeta,
    bytes: &[u8],
    key: &MasterKey,
) -> Result<Vec<u8>> {
    let meta_json = serde_json::to_vec(meta)?;
    let meta_len = u32::try_from(meta_json.len())
        .map_err(|_| NotesError::InvalidEnvelope("attachment metadata too large".into()))?;

    let mut payload = Zeroizing::new(Vec::with_capacity(
        ATTACHMENT_MAGIC.len() + 1 + 4 + meta_json.len() + bytes.len(),
    ));
    payload.extend_from_slice(ATTACHMENT_MAGIC);
    payload.push(ATTACHMENT_VERSION);
    payload.extend_from_slice(&meta_len.to_be_bytes());
    payload.extend_from_slice(&meta_json);
    payload.extend_from_slice(bytes);

    encrypt_with_key(&payload, key)
}

pub(crate) fn decrypt_and_decode(
    blob: &[u8],
    key: &MasterKey,
) -> Result<(AttachmentMeta, Zeroizing<Vec<u8>>)> {
    let payload = decrypt_with_key(blob, key)?;
    let header_len = ATTACHMENT_MAGIC.len() + 1 + 4;
    if payload.len() < header_len {
        return Err(NotesError::InvalidEnvelope("attachment payload too short".into()));
    }
    if &payload[..4] != ATTACHMENT_MAGIC {
        return Err(NotesError::InvalidEnvelope(
            "bad attachment magic header (expected RB01)".into(),
        ));
    }
    if payload[4] != ATTACHMENT_VERSION {
        return Err(NotesError::InvalidEnvelope(format!(
            "unsupported attachment version: {}",
            payload[4]
        )));
    }

    let mut len_bytes = [0u8; 4];
    len_bytes.copy_from_slice(&payload[5..9]);
    let meta_len = u32::from_be_bytes(len_bytes) as usize;
    let body_start = header_len + meta_len;
    if payload.len() < body_start {
        return Err(NotesError::InvalidEnvelope(
            "truncated attachment metadata".into(),
        ));
    }

    let meta: AttachmentMeta = serde_json::from_slice(&payload[header_len..body_start])?;
    let bytes = Zeroizing::new(payload[body_start..].to_vec());
    Ok((meta, bytes))
}

fn sanitize_filename(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("attachment")
        .trim();
    if base.is_empty() {
        "attachment".to_string()
    } else {
        base.chars().take(120).collect()
    }
}
