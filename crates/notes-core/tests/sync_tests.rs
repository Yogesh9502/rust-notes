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
