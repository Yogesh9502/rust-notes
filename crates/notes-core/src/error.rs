use thiserror::Error;
use uuid::Uuid;

/// Unified error type for all `notes-core` operations.
///
/// Using `thiserror` lets callers match on exact failure variants
/// while still automatically implementing `std::error::Error` and `Display`.
#[derive(Debug, Error)]
pub enum NotesError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("SQLite database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("cryptographic error: {0}")]
    Crypto(String),

    #[error("invalid passphrase or salt (decryption failed)")]
    InvalidCredentials,

    #[error("corrupted encrypted envelope: {0}")]
    InvalidEnvelope(String),

    #[error("vault not found at {0}")]
    VaultNotFound(String),

    #[error("vault already exists at {0}")]
    VaultAlreadyExists(String),

    #[error("note not found: {0}")]
    NoteNotFound(Uuid),

    #[error("invalid note format: {0}")]
    InvalidNoteFormat(String),

    #[error("account label cannot be empty")]
    EmptyAccountLabel,

    #[error("passphrase must be at least 8 characters")]
    WeakPassphrase,

    #[error("cloud sync error ({provider}): {message}")]
    Sync { provider: String, message: String },

    #[error("remote object not found: {0}")]
    RemoteNotFound(String),

    #[error("cloud account mismatch: local account {local_id} does not match remote account {remote_id}")]
    AccountMismatch { local_id: Uuid, remote_id: Uuid },

    #[error("invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("attachment not found: {0}")]
    AttachmentNotFound(Uuid),

    #[error("attachment exceeds maximum size of {max_mb} MB")]
    AttachmentTooLarge { max_mb: usize },

    #[error("remote vault passphrase was rotated (key v{remote_version} > local v{local_version}); sign in again with the new passphrase")]
    RemoteKeyRotated {
        local_version: u32,
        remote_version: u32,
    },
}

pub type Result<T> = std::result::Result<T, NotesError>;
