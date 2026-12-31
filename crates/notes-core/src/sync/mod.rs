//! Pluggable cloud sync backends for zero-knowledge multi-device sync.
//!
//! Supported lifetime-free (no credit card required) providers:
//! - [`WebDavSync`] — **Koofr** (10 GB free forever, WebDAV)
//! - [`S3Sync`] — **Backblaze B2** (10 GB always free, S3-compatible API)

pub mod engine;
pub mod s3;
pub mod webdav;

use async_trait::async_trait;

use crate::error::Result;

pub use engine::{
    clone_vault_from_cloud, mirror_vault, replace_vault_from_cloud, sync_vault, SyncReport,
    SyncState,
};
pub use s3::{S3Config, S3Sync};
pub use webdav::{WebDavConfig, WebDavSync};

/// Metadata describing an object stored under an account's cloud prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteObject {
    /// File name relative to the account prefix, e.g. `vault.meta.json` or `<uuid>.rnote`.
    pub name: String,
    pub size: Option<u64>,
    pub etag: Option<String>,
}

/// Provider-agnostic async storage interface implemented by Koofr (WebDAV) and Backblaze B2 (S3).
#[async_trait]
pub trait CloudSync: Send + Sync {
    /// Short provider label used in logs and error messages (e.g. `"koofr-webdav"`).
    fn provider_name(&self) -> &'static str;

    /// Ensures the remote account prefix/folder exists (no-op for flat object stores like S3).
    async fn ensure_prefix(&self, prefix: &str) -> Result<()>;

    /// Lists objects stored directly inside `prefix`.
    async fn list(&self, prefix: &str) -> Result<Vec<RemoteObject>>;

    /// Downloads raw bytes for `name` inside `prefix`.
    /// Returns [`crate::NotesError::RemoteNotFound`] if the object does not exist.
    async fn download(&self, prefix: &str, name: &str) -> Result<Vec<u8>>;

    /// Uploads (creating or overwriting) `name` inside `prefix`.
    async fn upload(&self, prefix: &str, name: &str, data: Vec<u8>) -> Result<()>;

    /// Deletes `name` inside `prefix` (succeeds quietly if already absent).
    async fn delete(&self, prefix: &str, name: &str) -> Result<()>;
}
