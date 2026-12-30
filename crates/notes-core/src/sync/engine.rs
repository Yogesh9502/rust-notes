use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use chrono::Utc;
use uuid::Uuid;

use crate::{
    crypto::decrypt_with_key,
    error::{NotesError, Result},
    model::Note,
    store::ENCRYPTED_NOTE_EXT,
    sync::CloudSync,
    vault::{hash_account_label, VaultAccount, VaultMeta, VAULT_META_FILE},
    VaultSession,
};

const SYNC_STATE_FILE: &str = "sync_state.json";

/// Summary returned after running [`sync_vault`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncReport {
    pub provider: String,
    pub uploaded: usize,
    pub downloaded: usize,
    pub conflicts: usize,
    pub unchanged: usize,
    pub meta_uploaded: bool,
}

/// Tracks the last-synced `content_hash` for each note UUID so offline edits
/// can be distinguished from true two-sided conflicts.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SyncState {
    pub hashes: BTreeMap<Uuid, String>,
}

impl SyncState {
    pub fn load(vault_dir: &Path) -> Result<Self> {
        let path = vault_dir.join(SYNC_STATE_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save(&self, vault_dir: &Path) -> Result<()> {
        let path = vault_dir.join(SYNC_STATE_FILE);
        fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Signs into an existing cloud-synced account on a **new device** (Windows / Android).
///
/// Downloads `vault.meta.json`, verifies the passphrase (+ optional user salt/pepper),
/// creates the local vault directory, and pulls all encrypted `.rnote` files.
pub async fn clone_vault_from_cloud(
    backend: &dyn CloudSync,
    vault_dir: impl AsRef<Path>,
    account_label: &str,
    passphrase: &str,
    user_salt: Option<&str>,
) -> Result<(VaultSession, SyncReport)> {
    let prefix = format!("rust-notes/{}", hash_account_label(account_label));
    let meta_bytes = backend.download(&prefix, VAULT_META_FILE).await?;
    let meta: VaultMeta = serde_json::from_slice(&meta_bytes)?;

    // Verifies passphrase + optional salt before writing anything to disk.
    let _account = VaultAccount::from_remote_meta(&vault_dir, meta, passphrase, user_salt)?;
    let mut session = VaultSession::unlock(&vault_dir, passphrase, user_salt)?;
    let report = sync_vault(&mut session, backend).await?;
    Ok((session, report))
}

/// Performs a conflict-safe, zero-knowledge two-way sync between a local unlocked
/// [`VaultSession`] and a remote [`CloudSync`] backend (Koofr WebDAV or Backblaze B2 S3).
pub async fn sync_vault(session: &mut VaultSession, backend: &dyn CloudSync) -> Result<SyncReport> {
    let prefix = session.meta().cloud_prefix();
    let mut report = SyncReport {
        provider: backend.provider_name().to_string(),
        ..Default::default()
    };

    backend.ensure_prefix(&prefix).await?;

    // 1. Verify or upload `vault.meta.json`.
    match backend.download(&prefix, VAULT_META_FILE).await {
        Ok(remote_bytes) => {
            let remote_meta: VaultMeta = serde_json::from_slice(&remote_bytes)?;
            if remote_meta.account_id != session.meta().account_id {
                return Err(NotesError::AccountMismatch {
                    local_id: session.meta().account_id,
                    remote_id: remote_meta.account_id,
                });
            }
        }
        Err(NotesError::RemoteNotFound(_)) => {
            let meta_bytes = serde_json::to_vec_pretty(session.meta())?;
            backend.upload(&prefix, VAULT_META_FILE, meta_bytes).await?;
            report.meta_uploaded = true;
        }
        Err(e) => return Err(e),
    }

    // 2. Collect local & remote note UUIDs.
    let local_ids: BTreeSet<Uuid> = session.store.list_ids()?.into_iter().collect();
    let remote_objects = backend.list(&prefix).await?;
    let remote_ids: BTreeSet<Uuid> = remote_objects
        .iter()
        .filter_map(|obj| parse_note_id(&obj.name))
        .collect();

    let all_ids: BTreeSet<Uuid> = local_ids.union(&remote_ids).copied().collect();
    let mut state = SyncState::load(&session.account.dir)?;
    let key = session.account.master_key();

    // 3. Reconcile each note UUID.
    let mut conflict_notes: Vec<Note> = Vec::new();
    for id in all_ids {
        let in_local = local_ids.contains(&id);
        let in_remote = remote_ids.contains(&id);
        let file_name = format!("{id}.{ENCRYPTED_NOTE_EXT}");

        match (in_local, in_remote) {
            (true, false) => {
                let local_note = session.store.load(id, key)?;
                let raw = session.store.load_raw(id)?;
                backend.upload(&prefix, &file_name, raw).await?;
                state.hashes.insert(id, local_note.content_hash);
                report.uploaded += 1;
            }
            (false, true) => {
                let raw = backend.download(&prefix, &file_name).await?;
                let remote_note = decrypt_note(&raw, key)?;
                session.store.save_raw(id, &raw)?;
                session.index.upsert(&remote_note)?;
                state.hashes.insert(id, remote_note.content_hash);
                report.downloaded += 1;
            }
            (true, true) => {
                let local_note = session.store.load(id, key)?;
                let remote_raw = backend.download(&prefix, &file_name).await?;
                let remote_note = decrypt_note(&remote_raw, key)?;

                if local_note.content_hash == remote_note.content_hash {
                    state.hashes.insert(id, local_note.content_hash);
                    report.unchanged += 1;
                    continue;
                }

                let base_hash = state.hashes.get(&id).map(String::as_str);
                let local_changed = base_hash != Some(local_note.content_hash.as_str());
                let remote_changed = base_hash != Some(remote_note.content_hash.as_str());

                match (local_changed, remote_changed) {
                    (true, false) => {
                        let raw = session.store.load_raw(id)?;
                        backend.upload(&prefix, &file_name, raw).await?;
                        state.hashes.insert(id, local_note.content_hash);
                        report.uploaded += 1;
                    }
                    (false, true) => {
                        session.store.save_raw(id, &remote_raw)?;
                        session.index.upsert(&remote_note)?;
                        state.hashes.insert(id, remote_note.content_hash);
                        report.downloaded += 1;
                    }
                    _ => {
                        // True two-sided conflict: never silently lose text!
                        // Keep the newer edit under `id`, and preserve the older edit as a new note.
                        let (winner_is_local, winner_hash, loser) =
                            if local_note.updated_at >= remote_note.updated_at {
                                (true, local_note.content_hash.clone(), remote_note)
                            } else {
                                (false, remote_note.content_hash.clone(), local_note)
                            };

                        if winner_is_local {
                            let raw = session.store.load_raw(id)?;
                            backend.upload(&prefix, &file_name, raw).await?;
                        } else {
                            let winner_note = decrypt_note(&remote_raw, key)?;
                            session.store.save_raw(id, &remote_raw)?;
                            session.index.upsert(&winner_note)?;
                        }
                        state.hashes.insert(id, winner_hash);

                        if !loser.deleted {
                            let stamp = Utc::now().format("%Y-%m-%d %H:%M UTC");
                            let copy = Note::new(
                                format!("{} (conflict {})", loser.title, stamp),
                                loser.body,
                                loser.tags,
                            );
                            conflict_notes.push(copy);
                        }
                        report.conflicts += 1;
                    }
                }
            }
            (false, false) => unreachable!(),
        }
    }

    // 4. Save and upload any conflict-copy notes so both devices see both versions.
    for copy in conflict_notes {
        let id = copy.id;
        let file_name = format!("{id}.{ENCRYPTED_NOTE_EXT}");
        session.store.save(&copy, session.account.master_key())?;
        session.index.upsert(&copy)?;
        let raw = session.store.load_raw(id)?;
        backend.upload(&prefix, &file_name, raw).await?;
        state.hashes.insert(id, copy.content_hash);
        report.uploaded += 1;
    }

    state.save(&session.account.dir)?;
    Ok(report)
}

fn decrypt_note(blob: &[u8], key: &crate::crypto::MasterKey) -> Result<Note> {
    let plaintext = decrypt_with_key(blob, key)?;
    Ok(serde_json::from_slice(&plaintext)?)
}

fn parse_note_id(file_name: &str) -> Option<Uuid> {
    let stem = file_name.strip_suffix(&format!(".{ENCRYPTED_NOTE_EXT}"))?;
    Uuid::parse_str(stem).ok()
}
