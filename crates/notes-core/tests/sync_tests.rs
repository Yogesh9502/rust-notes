use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use notes_core::{
    clone_vault_from_cloud, sync_vault, CloudSync, NotesError, RemoteObject, Result, VaultSession,
};
use tempfile::tempdir;

#[derive(Clone, Default)]
struct MockCloud {
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MockCloud {
    fn key(prefix: &str, name: &str) -> String {
        format!("{}/{}", prefix.trim_matches('/'), name.trim_start_matches('/'))
    }
}

#[async_trait]
impl CloudSync for MockCloud {
    fn provider_name(&self) -> &'static str {
        "mock-cloud"
    }

    async fn ensure_prefix(&self, _prefix: &str) -> Result<()> {
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<RemoteObject>> {
        let dir_prefix = format!("{}/", prefix.trim_matches('/'));
        let map = self.files.lock().unwrap();
        let mut out = Vec::new();
        for (k, v) in map.iter() {
            if let Some(rel) = k.strip_prefix(&dir_prefix) {
                if !rel.contains('/') {
                    out.push(RemoteObject {
                        name: rel.to_string(),
                        size: Some(v.len() as u64),
                        etag: None,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    async fn download(&self, prefix: &str, name: &str) -> Result<Vec<u8>> {
        let map = self.files.lock().unwrap();
        map.get(&Self::key(prefix, name))
            .cloned()
            .ok_or_else(|| NotesError::RemoteNotFound(Self::key(prefix, name)))
    }

    async fn upload(&self, prefix: &str, name: &str, data: Vec<u8>) -> Result<()> {
        let mut map = self.files.lock().unwrap();
        map.insert(Self::key(prefix, name), data);
        Ok(())
    }

    async fn delete(&self, prefix: &str, name: &str) -> Result<()> {
        let mut map = self.files.lock().unwrap();
        map.remove(&Self::key(prefix, name));
        Ok(())
    }
}

#[tokio::test]
async fn multi_device_clone_sync_conflict_and_delete() {
    let cloud = MockCloud::default();
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();

    // Device A creates an account-protected vault and two notes.
    let mut dev_a = VaultSession::create(
        dir_a.path(),
        "Yogesh@Example.com",
        "very-strong-passphrase",
        Some("secret-pepper"),
    )
    .unwrap();
    let n1 = dev_a
        .create_note("Roadmap", "Step 1: Learn Rust.", vec!["rust".into()])
        .unwrap();
    let n2 = dev_a
        .create_note("Cloud", "Koofr + Backblaze B2.", vec!["cloud".into()])
        .unwrap();

    let r1 = sync_vault(&mut dev_a, &cloud).await.unwrap();
    assert!(r1.meta_uploaded);
    assert_eq!(r1.uploaded, 2);
    assert_eq!(r1.downloaded, 0);

    // Ensure raw bytes stored in the cloud never leak plaintext.
    let remote_note_bytes = cloud.download(&dev_a.meta().cloud_prefix(), &format!("{}.rnote", n1.id)).await.unwrap();
    assert!(!String::from_utf8_lossy(&remote_note_bytes).contains("Learn Rust"));

    // Wrong credentials on Device B must be rejected cleanly before writing anything.
    let bad_clone = clone_vault_from_cloud(
        &cloud,
        dir_b.path(),
        "yogesh@example.com",
        "very-strong-passphrase",
        Some("wrong-pepper"),
    )
    .await;
    assert!(bad_clone.is_err());
    assert!(!dir_b.path().join("vault.meta.json").exists());

    // Device B signs in with case-insensitive account label + correct passphrase + salt.
    let (mut dev_b, r_clone) = clone_vault_from_cloud(
        &cloud,
        dir_b.path(),
        "yogesh@example.com",
        "very-strong-passphrase",
        Some("secret-pepper"),
    )
    .await
    .unwrap();
    assert_eq!(r_clone.downloaded, 2);
    assert_eq!(dev_b.list_notes().unwrap().len(), 2);
    assert_eq!(dev_b.search_notes("koofr").unwrap().len(), 1);

    // Device B edits note 2; Device A edits note 1 -> clean two-way merge, no conflicts.
    dev_a.update_note(n1.id, None, Some("Step 1: Learn Rust + Async.".into()), None).unwrap();
    dev_b.update_note(n2.id, None, Some("Koofr WebDAV + Backblaze B2 S3.".into()), None).unwrap();

    let ra2 = sync_vault(&mut dev_a, &cloud).await.unwrap();
    assert_eq!(ra2.uploaded, 1);
    assert_eq!(ra2.conflicts, 0);

    let rb2 = sync_vault(&mut dev_b, &cloud).await.unwrap();
    assert_eq!(rb2.uploaded, 1);
    assert_eq!(rb2.downloaded, 1);
    assert_eq!(rb2.conflicts, 0);

    let ra3 = sync_vault(&mut dev_a, &cloud).await.unwrap();
    assert_eq!(ra3.downloaded, 1);
    assert_eq!(ra3.unchanged, 1);

    // Simulate a true offline conflict: both edit note 1 before syncing.
    dev_a.update_note(n1.id, None, Some("Device A offline edit".into()), None).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    dev_b.update_note(n1.id, None, Some("Device B newer offline edit".into()), None).unwrap();

    sync_vault(&mut dev_a, &cloud).await.unwrap();
    let rb_conflict = sync_vault(&mut dev_b, &cloud).await.unwrap();
    assert_eq!(rb_conflict.conflicts, 1);
    // Both versions are preserved: original + conflict copy + note 2 = 3 notes!
    assert_eq!(dev_b.list_notes().unwrap().len(), 3);
    assert_eq!(dev_b.search_notes("Device A offline edit").unwrap().len(), 1);
    assert_eq!(dev_b.search_notes("Device B newer offline edit").unwrap().len(), 1);

    // Soft-delete propagates cleanly via encrypted tombstones.
    dev_a.delete_note(n2.id).unwrap();
    sync_vault(&mut dev_a, &cloud).await.unwrap();
    sync_vault(&mut dev_b, &cloud).await.unwrap();
    assert!(dev_b.get_note(n2.id).is_err());
    assert!(dev_b.search_notes("WebDAV").unwrap().is_empty());
}

#[tokio::test]
async fn rejects_mismatched_account_in_same_prefix() {
    let cloud = MockCloud::default();
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();

    let mut acc_a = VaultSession::create(dir_a.path(), "same@example.com", "password-aaa", None).unwrap();
    sync_vault(&mut acc_a, &cloud).await.unwrap();

    // A brand-new local vault using the same label gets a different `account_id`.
    let mut acc_b = VaultSession::create(dir_b.path(), "same@example.com", "password-bbb", None).unwrap();
    let err = sync_vault(&mut acc_b, &cloud).await.unwrap_err();
    assert!(matches!(err, NotesError::AccountMismatch { .. }));
}

#[tokio::test]
async fn attachments_mirror_and_key_rotation() {
    let primary = MockCloud::default();
    let backup = MockCloud::default();
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();

    let mut dev_a =
        VaultSession::create(dir_a.path(), "mirror@example.com", "old-pass-123", None).unwrap();
    let note = dev_a
        .create_note("With File", "See encrypted attachment.", vec!["files".into()])
        .unwrap();
    let att = dev_a
        .save_attachment("secret-diagram.png", "image/png", b"\x89PNG-fake-bytes")
        .unwrap();

    // Ensure attachment bytes on disk don't expose filename or content.
    let raw_att = std::fs::read(dir_a.path().join("attachments").join(format!("{}.rbin", att.id))).unwrap();
    assert!(!String::from_utf8_lossy(&raw_att).contains("secret-diagram"));
    assert!(!String::from_utf8_lossy(&raw_att).contains("PNG-fake-bytes"));

    // Mirror to both primary (Koofr) and backup (Backblaze B2) in one call.
    let (r1, r2) = notes_core::mirror_vault(&mut dev_a, &primary, &backup).await.unwrap();
    assert_eq!(r1.uploaded, 1);
    assert_eq!(r1.attachments_uploaded, 1);
    assert_eq!(r2.uploaded, 1);
    assert_eq!(r2.attachments_uploaded, 1);

    // Second device clones from backup cloud and gets BOTH the note AND encrypted attachment!
    let (mut dev_b, rb) =
        clone_vault_from_cloud(&backup, dir_b.path(), "mirror@example.com", "old-pass-123", None)
            .await
            .unwrap();
    assert_eq!(rb.downloaded, 1);
    assert_eq!(rb.attachments_downloaded, 1);
    let (meta_b, bytes_b) = dev_b.load_attachment(att.id).unwrap();
    assert_eq!(meta_b.filename, "secret-diagram.png");
    assert_eq!(bytes_b.as_slice(), b"\x89PNG-fake-bytes");

    // Wrong current passphrase refuses rotation.
    assert!(dev_a
        .rotate_credentials("wrong-old-pass", None, "new-pass-456", Some("new-salt"))
        .is_err());

    // Valid rotation re-encrypts note + attachment and bumps key_version.
    dev_a
        .rotate_credentials("old-pass-123", None, "new-pass-456", Some("new-salt"))
        .unwrap();
    assert_eq!(dev_a.meta().key_version, 1);
    assert!(dev_a.meta().has_user_salt);

    // Old credentials no longer unlock dev_a locally.
    assert!(VaultSession::unlock(dir_a.path(), "old-pass-123", None).is_err());

    // Syncing dev_a pushes rotated vault.meta.json + re-encrypted note & attachment.
    let rot_rep = sync_vault(&mut dev_a, &primary).await.unwrap();
    assert!(rot_rep.meta_uploaded);
    assert_eq!(rot_rep.uploaded, 1);
    assert_eq!(rot_rep.attachments_uploaded, 1);

    // Stale dev_b sees RemoteKeyRotated error instead of corrupting data.
    let err = sync_vault(&mut dev_b, &primary).await.unwrap_err();
    assert!(matches!(err, NotesError::RemoteKeyRotated { .. }));

    // Fresh device unlocks from rotated primary cloud with new passphrase + salt!
    let dir_c = tempdir().unwrap();
    let (dev_c, rc) = clone_vault_from_cloud(
        &primary,
        dir_c.path(),
        "mirror@example.com",
        "new-pass-456",
        Some("new-salt"),
    )
    .await
    .unwrap();
    assert_eq!(rc.downloaded, 1);
    assert_eq!(rc.attachments_downloaded, 1);
    assert_eq!(dev_c.get_note(note.id).unwrap().title, "With File");
    assert_eq!(dev_c.load_attachment(att.id).unwrap().1.as_slice(), b"\x89PNG-fake-bytes");

    // Simulate Android replacing its stale local vault (dev_b) safely:
    // 1. Wrong passphrase must FAIL and leave dev_b's existing local vault intact.
    let bad_replace = notes_core::replace_vault_from_cloud(
        &primary,
        dir_b.path(),
        "mirror@example.com",
        "wrong-pass",
        Some("new-salt"),
    )
    .await;
    assert!(bad_replace.is_err());
    assert!(VaultSession::unlock(dir_b.path(), "old-pass-123", None).is_ok());

    // 2. Correct rotated passphrase + salt atomically replaces stale vault with key_version 1!
    let (dev_b_fixed, r_fix) = notes_core::replace_vault_from_cloud(
        &primary,
        dir_b.path(),
        "mirror@example.com",
        "new-pass-456",
        Some("new-salt"),
    )
    .await
    .unwrap();
    assert_eq!(dev_b_fixed.meta().key_version, 1);
    assert_eq!(r_fix.downloaded, 1);
    assert_eq!(r_fix.attachments_downloaded, 1);
    assert_eq!(dev_b_fixed.get_note(note.id).unwrap().title, "With File");
    assert!(VaultSession::unlock(dir_b.path(), "old-pass-123", None).is_err());
    assert!(VaultSession::unlock(dir_b.path(), "new-pass-456", Some("new-salt")).is_ok());
}

#[derive(Clone, Default)]
struct EtagMockCloud {
    files: Arc<Mutex<HashMap<String, (Vec<u8>, String)>>>,
    note_downloads: Arc<Mutex<usize>>,
    next_etag: Arc<Mutex<u64>>,
}

#[async_trait]
impl CloudSync for EtagMockCloud {
    fn provider_name(&self) -> &'static str {
        "etag-mock"
    }

    async fn ensure_prefix(&self, _prefix: &str) -> Result<()> {
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<RemoteObject>> {
        let dir_prefix = format!("{}/", prefix.trim_matches('/'));
        let map = self.files.lock().unwrap();
        let mut out = Vec::new();
        for (k, (v, etag)) in map.iter() {
            if let Some(rel) = k.strip_prefix(&dir_prefix) {
                if !rel.contains('/') {
                    out.push(RemoteObject {
                        name: rel.to_string(),
                        size: Some(v.len() as u64),
                        etag: Some(etag.clone()),
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    async fn download(&self, prefix: &str, name: &str) -> Result<Vec<u8>> {
        if name.ends_with(".rnote") {
            *self.note_downloads.lock().unwrap() += 1;
        }
        let map = self.files.lock().unwrap();
        map.get(&MockCloud::key(prefix, name))
            .map(|(data, _)| data.clone())
            .ok_or_else(|| NotesError::RemoteNotFound(MockCloud::key(prefix, name)))
    }

    async fn upload(&self, prefix: &str, name: &str, data: Vec<u8>) -> Result<()> {
        let mut seq = self.next_etag.lock().unwrap();
        *seq += 1;
        let etag = format!("\"etag-{}\"", *seq);
        self.files
            .lock()
            .unwrap()
            .insert(MockCloud::key(prefix, name), (data, etag));
        Ok(())
    }

    async fn delete(&self, prefix: &str, name: &str) -> Result<()> {
        self.files
            .lock()
            .unwrap()
            .remove(&MockCloud::key(prefix, name));
        Ok(())
    }
}

#[tokio::test]
async fn etag_delta_sync_skips_unchanged_downloads() {
    let cloud = EtagMockCloud::default();
    let dir = tempdir().unwrap();

    let mut session =
        VaultSession::create(dir.path(), "etag@example.com", "strong-pass-123", None).unwrap();
    let note = session
        .create_note("Delta Sync", "Should not re-download when ETag matches.", vec![])
        .unwrap();

    // Upload note (first sync).
    let r1 = sync_vault(&mut session, &cloud).await.unwrap();
    assert_eq!(r1.uploaded, 1);

    // Second sync sees no cached ETag yet -> downloads once to record ETag.
    let r2 = sync_vault(&mut session, &cloud).await.unwrap();
    assert_eq!(r2.unchanged, 1);
    assert_eq!(*cloud.note_downloads.lock().unwrap(), 1);

    // Third sync matches cached ETag -> skips download completely!
    let r3 = sync_vault(&mut session, &cloud).await.unwrap();
    assert_eq!(r3.unchanged, 1);
    assert_eq!(*cloud.note_downloads.lock().unwrap(), 1);

    // Local-only edit with unchanged remote ETag -> uploads directly without downloading!
    session
        .update_note(note.id, None, Some("Edited locally.".into()), None)
        .unwrap();
    let r4 = sync_vault(&mut session, &cloud).await.unwrap();
    assert_eq!(r4.uploaded, 1);
    assert_eq!(*cloud.note_downloads.lock().unwrap(), 1);
}
