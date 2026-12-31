use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use chrono::Utc;
use uuid::Uuid;

use crate::{
    attachments::{decrypt_and_decode, ENCRYPTED_ATTACHMENT_EXT},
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
    pub attachments_uploaded: usize,
    pub attachments_downloaded: usize,
    pub meta_uploaded: bool,
}

/// Tracks the last-synced `content_hash` and remote `ETag` for each note UUID so
/// offline edits are distinguished from conflicts and unchanged files aren't re-downloaded.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SyncState {
    pub hashes: BTreeMap<Uuid, String>,
    #[serde(default)]
    pub etags: BTreeMap<Uuid, String>,
    /// UUIDs permanently deleted from Trash so cloud sync removes remote copies instead of re-downloading.
    #[serde(default)]
    pub purged: BTreeSet<Uuid>,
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

    pub fn mark_purged(vault_dir: &Path, id: Uuid) -> Result<()> {
        let mut state = Self::load(vault_dir)?;
        state.hashes.remove(&id);
        state.etags.remove(&id);
        state.purged.insert(id);
        state.save(vault_dir)
    }
}

/// Signs into an existing cloud-synced account on a **new device** (Windows / Android).
///
/// Downloads `vault.meta.json`, verifies the passphrase (+ optional user salt/pepper),
/// creates the local vault directory, and pulls all encrypted `.rnote` and `.rbin` files.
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

    let _account = VaultAccount::from_remote_meta(&vault_dir, meta, passphrase, user_salt)?;
    let mut session = VaultSession::unlock(&vault_dir, passphrase, user_salt)?;
    let report = sync_vault(&mut session, backend).await?;
    Ok((session, report))
}

/// Safely **replaces** a stale local vault (for example, on Android after rotating the
/// passphrase/salt on Desktop) by verifying the new credentials against the cloud FIRST
/// inside a staging directory before swapping into `vault_dir`.
///
/// If the passphrase or salt is wrong, the existing local vault is completely untouched!
pub async fn replace_vault_from_cloud(
    backend: &dyn CloudSync,
    vault_dir: impl AsRef<Path>,
    account_label: &str,
    passphrase: &str,
    user_salt: Option<&str>,
) -> Result<(VaultSession, SyncReport)> {
    let target = vault_dir.as_ref().to_path_buf();
    let base_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("vault");
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let staging = parent.join(format!("{base_name}.staging-{}", Uuid::new_v4()));
    let backup = parent.join(format!("{base_name}.backup-{}", Uuid::new_v4()));

    let res = clone_vault_from_cloud(backend, &staging, account_label, passphrase, user_salt).await;
    let (_staged_session, report) = match res {
        Ok(ok) => ok,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    };

    if target.exists() {
        fs::rename(&target, &backup)?;
    }
    if let Err(e) = fs::rename(&staging, &target) {
        if backup.exists() {
            let _ = fs::rename(&backup, &target);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(e.into());
    }
    let _ = fs::remove_dir_all(&backup);

    let session = VaultSession::unlock(&target, passphrase, user_salt)?;
    Ok((session, report))
}

/// Mirrors the local unlocked vault to **both** a primary cloud (e.g. Koofr WebDAV)
/// and a backup cloud (e.g. Backblaze B2 S3) in one call.
pub async fn mirror_vault(
    session: &mut VaultSession,
    primary: &dyn CloudSync,
    backup: &dyn CloudSync,
) -> Result<(SyncReport, SyncReport)> {
    let r1 = sync_vault(session, primary).await?;
    let r2 = sync_vault(session, backup).await?;
    Ok((r1, r2))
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

    // 1. Verify, upload, or rotate `vault.meta.json`.
    let mut force_reupload_all = false;
    match backend.download(&prefix, VAULT_META_FILE).await {
        Ok(remote_bytes) => {
            let remote_meta: VaultMeta = serde_json::from_slice(&remote_bytes)?;
            if remote_meta.account_id != session.meta().account_id {
                return Err(NotesError::AccountMismatch {
                    local_id: session.meta().account_id,
                    remote_id: remote_meta.account_id,
                });
            }
            if session.meta().key_version > remote_meta.key_version {
                force_reupload_all = true;
            } else if remote_meta.key_version > session.meta().key_version {
                return Err(NotesError::RemoteKeyRotated {
                    local_version: session.meta().key_version,
                    remote_version: remote_meta.key_version,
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

    let remote_objects = backend.list(&prefix).await?;
    let mut state = SyncState::load(&session.account.dir)?;
    let key = session.account.master_key();

    // If local key rotated, upload all re-encrypted notes & attachments first, then new vault.meta.json.
    if force_reupload_all {
        state.etags.clear();
        for id in session.store.list_ids()? {
            let raw = session.store.load_raw(id)?;
            let note = decrypt_note(&raw, key)?;
            backend
                .upload(&prefix, &format!("{id}.{ENCRYPTED_NOTE_EXT}"), raw)
                .await?;
            state.hashes.insert(id, note.content_hash);
            report.uploaded += 1;
        }
        for id in session.attachments.list_ids()? {
            let raw = session.attachments.load_raw(id)?;
            backend
                .upload(&prefix, &format!("{id}.{ENCRYPTED_ATTACHMENT_EXT}"), raw)
                .await?;
            report.attachments_uploaded += 1;
        }
        let meta_bytes = serde_json::to_vec_pretty(session.meta())?;
        backend.upload(&prefix, VAULT_META_FILE, meta_bytes).await?;
        report.meta_uploaded = true;
        state.save(&session.account.dir)?;
        return Ok(report);
    }

    // 2. Collect local & remote note UUIDs (+ ETags for fast delta skip).
    let local_ids: BTreeSet<Uuid> = session.store.list_ids()?.into_iter().collect();
    let mut remote_etags: BTreeMap<Uuid, Option<String>> = BTreeMap::new();
    for obj in &remote_objects {
        if let Some(id) = parse_uuid_with_ext(&obj.name, ENCRYPTED_NOTE_EXT) {
            remote_etags.insert(id, obj.etag.clone());
        }
    }
    let remote_ids: BTreeSet<Uuid> = remote_etags.keys().copied().collect();
    let all_ids: BTreeSet<Uuid> = local_ids.union(&remote_ids).copied().collect();

    // 3. Reconcile each note UUID.
    let mut conflict_notes: Vec<Note> = Vec::new();
    for id in all_ids {
        let in_local = local_ids.contains(&id);
        let in_remote = remote_ids.contains(&id);
        let file_name = format!("{id}.{ENCRYPTED_NOTE_EXT}");

        if state.purged.contains(&id) {
            if in_remote {
                backend.delete(&prefix, &file_name).await?;
            }
            if in_local {
                let _ = session.store.delete_permanent(id);
                let _ = session.index.remove(id);
            }
            state.hashes.remove(&id);
            state.etags.remove(&id);
            continue;
        }

        match (in_local, in_remote) {
            (true, false) => {
                let local_note = session.store.load(id, key)?;
                let raw = session.store.load_raw(id)?;
                backend.upload(&prefix, &file_name, raw).await?;
                state.hashes.insert(id, local_note.content_hash);
                state.etags.remove(&id);
                report.uploaded += 1;
            }
            (false, true) => {
                let raw = backend.download(&prefix, &file_name).await?;
                let remote_note = decrypt_note(&raw, key)?;
                session.store.save_raw(id, &raw)?;
                session.index.upsert(&remote_note)?;
                state.hashes.insert(id, remote_note.content_hash);
                if let Some(Some(etag)) = remote_etags.get(&id) {
                    state.etags.insert(id, etag.clone());
                }
                report.downloaded += 1;
            }
            (true, true) => {
                let local_note = session.store.load(id, key)?;
                let current_etag = remote_etags.get(&id).and_then(|e| e.as_deref());
                let cached_etag = state.etags.get(&id).map(String::as_str);
                let base_hash = state.hashes.get(&id).map(String::as_str);

                // Fast ETag delta path: skip downloading unchanged remote blobs!
                let remote_unchanged_via_etag = current_etag.is_some()
                    && cached_etag.is_some()
                    && current_etag == cached_etag;
                if remote_unchanged_via_etag {
                    if base_hash == Some(local_note.content_hash.as_str()) {
                        report.unchanged += 1;
                        continue;
                    }
                    let raw = session.store.load_raw(id)?;
                    backend.upload(&prefix, &file_name, raw).await?;
                    state.hashes.insert(id, local_note.content_hash);
                    state.etags.remove(&id);
                    report.uploaded += 1;
                    continue;
                }

                let remote_raw = backend.download(&prefix, &file_name).await?;
                let remote_note = decrypt_note(&remote_raw, key)?;

                if local_note.content_hash == remote_note.content_hash {
                    state.hashes.insert(id, local_note.content_hash);
                    if let Some(etag) = current_etag {
                        state.etags.insert(id, etag.to_string());
                    }
                    report.unchanged += 1;
                    continue;
                }

                let local_changed = base_hash != Some(local_note.content_hash.as_str());
                let remote_changed = base_hash != Some(remote_note.content_hash.as_str());

                match (local_changed, remote_changed) {
                    (true, false) => {
                        let raw = session.store.load_raw(id)?;
                        backend.upload(&prefix, &file_name, raw).await?;
                        state.hashes.insert(id, local_note.content_hash);
                        state.etags.remove(&id);
                        report.uploaded += 1;
                    }
                    (false, true) => {
                        session.store.save_raw(id, &remote_raw)?;
                        session.index.upsert(&remote_note)?;
                        state.hashes.insert(id, remote_note.content_hash);
                        if let Some(etag) = current_etag {
                            state.etags.insert(id, etag.to_string());
                        }
                        report.downloaded += 1;
                    }
                    _ => {
                        let (winner_is_local, winner_hash, loser) =
                            if local_note.updated_at >= remote_note.updated_at {
                                (true, local_note.content_hash.clone(), remote_note)
                            } else {
                                (false, remote_note.content_hash.clone(), local_note)
                            };

                        if winner_is_local {
                            let raw = session.store.load_raw(id)?;
                            backend.upload(&prefix, &file_name, raw).await?;
                            state.etags.remove(&id);
                        } else {
                            let winner_note = decrypt_note(&remote_raw, key)?;
                            session.store.save_raw(id, &remote_raw)?;
                            session.index.upsert(&winner_note)?;
                            if let Some(etag) = current_etag {
                                state.etags.insert(id, etag.to_string());
                            }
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

    // 5. Sync immutable encrypted `.rbin` attachments (UUID-addressed, conflict-free).
    let local_att_ids: BTreeSet<Uuid> = session.attachments.list_ids()?.into_iter().collect();
    let remote_att_ids: BTreeSet<Uuid> = remote_objects
        .iter()
        .filter_map(|obj| parse_uuid_with_ext(&obj.name, ENCRYPTED_ATTACHMENT_EXT))
        .collect();

    for id in local_att_ids.difference(&remote_att_ids) {
        let raw = session.attachments.load_raw(*id)?;
        backend
            .upload(&prefix, &format!("{id}.{ENCRYPTED_ATTACHMENT_EXT}"), raw)
            .await?;
        report.attachments_uploaded += 1;
    }
    for id in remote_att_ids.difference(&local_att_ids) {
        let raw = backend
            .download(&prefix, &format!("{id}.{ENCRYPTED_ATTACHMENT_EXT}"))
            .await?;
        // Decrypt-verify before saving locally so corrupt/wrong-key blobs never land on disk.
        let _ = decrypt_and_decode(&raw, session.account.master_key())?;
        session.attachments.save_raw(*id, &raw)?;
        report.attachments_downloaded += 1;
    }

    state.save(&session.account.dir)?;
    Ok(report)
}

fn decrypt_note(blob: &[u8], key: &crate::crypto::MasterKey) -> Result<Note> {
    let plaintext = decrypt_with_key(blob, key)?;
    Ok(serde_json::from_slice(&plaintext)?)
}

fn parse_uuid_with_ext(file_name: &str, ext: &str) -> Option<Uuid> {
    let stem = file_name.strip_suffix(&format!(".{ext}"))?;
    Uuid::parse_str(stem).ok()
}
