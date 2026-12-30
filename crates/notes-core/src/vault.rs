use std::{
    fs,
    path::{Path, PathBuf},
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    crypto::{
        decrypt_with_key, derive_key, encrypt_with_key, generate_salt, KdfParams, MasterKey,
        SALT_LEN,
    },
    error::{NotesError, Result},
};

/// File name stored locally and in cloud account prefixes (`rust-notes/<account_hash>/vault.meta.json`).
pub const VAULT_META_FILE: &str = "vault.meta.json";
/// Fixed sentinel encrypted with the master key so new devices can verify passphrase + salt safely.
const VERIFIER_SENTINEL: &[u8] = b"rust-notes-vault-verifier-v1";
const MIN_PASSPHRASE_LEN: usize = 8;

/// Public account metadata safe to sync to Koofr / Backblaze B2.
///
/// Never contains the passphrase, user secret salt/pepper, or derived master key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultMeta {
    pub version: u8,
    pub account_id: Uuid,
    pub account_label: String,
    /// Deterministic SHA-256 prefix of the normalized account label, used as a safe cloud folder name.
    pub account_hash: String,
    pub created_at: DateTime<Utc>,
    /// Random 16-byte Argon2id salt (base64-encoded). Safe to store alongside the verifier.
    pub kdf_salt_b64: String,
    pub kdf_params: KdfParams,
    /// Indicates whether the user opted into an extra secret salt/pepper at account creation.
    pub has_user_salt: bool,
    /// Encrypted `VERIFIER_SENTINEL` proving the passphrase (+ optional salt) matches.
    pub verifier_b64: String,
    /// Monotonically incremented whenever the vault passphrase or secret salt is rotated.
    #[serde(default)]
    pub key_version: u32,
}

impl VaultMeta {
    /// Returns the isolated cloud prefix for this account, e.g. `rust-notes/8f3a...`.
    pub fn cloud_prefix(&self) -> String {
        format!("rust-notes/{}", self.account_hash)
    }

    fn decode_salt(&self) -> Result<[u8; SALT_LEN]> {
        let bytes = BASE64.decode(&self.kdf_salt_b64)?;
        if bytes.len() != SALT_LEN {
            return Err(NotesError::InvalidEnvelope(format!(
                "expected {SALT_LEN}-byte salt, got {}",
                bytes.len()
            )));
        }
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&bytes);
        Ok(salt)
    }
}

/// Represents an unlocked user account vault whose `MasterKey` lives only in RAM.
pub struct VaultAccount {
    pub dir: PathBuf,
    pub meta: VaultMeta,
    key: MasterKey,
}

impl VaultAccount {
    /// Creates a new account-protected vault at `vault_dir` and writes `vault.meta.json`.
    pub fn create(
        vault_dir: impl AsRef<Path>,
        account_label: &str,
        passphrase: &str,
        user_salt: Option<&str>,
    ) -> Result<Self> {
        Self::create_with_params(vault_dir, account_label, passphrase, user_salt, KdfParams::default())
    }

    /// Same as [`VaultAccount::create`] with custom Argon2id parameters (useful for fast unit tests).
    pub fn create_with_params(
        vault_dir: impl AsRef<Path>,
        account_label: &str,
        passphrase: &str,
        user_salt: Option<&str>,
        kdf_params: KdfParams,
    ) -> Result<Self> {
        let label = account_label.trim();
        if label.is_empty() {
            return Err(NotesError::EmptyAccountLabel);
        }
        if passphrase.chars().count() < MIN_PASSPHRASE_LEN {
            return Err(NotesError::WeakPassphrase);
        }

        let dir = vault_dir.as_ref().to_path_buf();
        let meta_path = dir.join(VAULT_META_FILE);
        if meta_path.exists() {
            return Err(NotesError::VaultAlreadyExists(dir.display().to_string()));
        }

        fs::create_dir_all(dir.join("notes"))?;
        fs::create_dir_all(dir.join("attachments"))?;

        let salt = generate_salt();
        let key = derive_key(passphrase, &salt, user_salt, kdf_params)?;
        let verifier = encrypt_with_key(VERIFIER_SENTINEL, &key)?;

        let meta = VaultMeta {
            version: 1,
            account_id: Uuid::new_v4(),
            account_label: label.to_string(),
            account_hash: hash_account_label(label),
            created_at: Utc::now(),
            kdf_salt_b64: BASE64.encode(salt),
            kdf_params,
            has_user_salt: user_salt.is_some_and(|s| !s.is_empty()),
            verifier_b64: BASE64.encode(verifier),
            key_version: 0,
        };

        let meta_json = serde_json::to_string_pretty(&meta)?;
        fs::write(&meta_path, meta_json)?;

        Ok(Self { dir, meta, key })
    }

    /// Unlocks an existing vault by verifying the passphrase (and optional user salt/pepper)
    /// against `vault.meta.json`.
    pub fn unlock(
        vault_dir: impl AsRef<Path>,
        passphrase: &str,
        user_salt: Option<&str>,
    ) -> Result<Self> {
        let dir = vault_dir.as_ref().to_path_buf();
        let meta_path = dir.join(VAULT_META_FILE);
        if !meta_path.exists() {
            return Err(NotesError::VaultNotFound(dir.display().to_string()));
        }

        let raw = fs::read_to_string(&meta_path)?;
        let meta: VaultMeta = serde_json::from_str(&raw)?;
        let salt = meta.decode_salt()?;
        let verifier = BASE64.decode(&meta.verifier_b64)?;

        let key = derive_key(passphrase, &salt, user_salt, meta.kdf_params)?;
        let check = decrypt_with_key(&verifier, &key)?;
        if check.as_slice() != VERIFIER_SENTINEL {
            return Err(NotesError::InvalidCredentials);
        }

        Ok(Self { dir, meta, key })
    }

    /// Saves a downloaded `vault.meta.json` locally after verifying passphrase + optional salt.
    /// Used when signing into an existing account on a new device (Windows / Android).
    pub fn from_remote_meta(
        vault_dir: impl AsRef<Path>,
        meta: VaultMeta,
        passphrase: &str,
        user_salt: Option<&str>,
    ) -> Result<Self> {
        let dir = vault_dir.as_ref().to_path_buf();
        let meta_path = dir.join(VAULT_META_FILE);
        if meta_path.exists() {
            return Err(NotesError::VaultAlreadyExists(dir.display().to_string()));
        }

        let salt = meta.decode_salt()?;
        let verifier = BASE64.decode(&meta.verifier_b64)?;
        let key = derive_key(passphrase, &salt, user_salt, meta.kdf_params)?;
        let check = decrypt_with_key(&verifier, &key)?;
        if check.as_slice() != VERIFIER_SENTINEL {
            return Err(NotesError::InvalidCredentials);
        }

        fs::create_dir_all(dir.join("notes"))?;
        fs::write(&meta_path, serde_json::to_string_pretty(&meta)?)?;

        Ok(Self { dir, meta, key })
    }

    /// Reads `vault.meta.json` without unlocking (useful for showing account info or salt hints).
    pub fn read_meta(vault_dir: impl AsRef<Path>) -> Result<VaultMeta> {
        let meta_path = vault_dir.as_ref().join(VAULT_META_FILE);
        if !meta_path.exists() {
            return Err(NotesError::VaultNotFound(vault_dir.as_ref().display().to_string()));
        }
        let raw = fs::read_to_string(meta_path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Verifies that the supplied passphrase (+ optional user salt) matches this vault.
    pub fn verify_current_credentials(
        &self,
        passphrase: &str,
        user_salt: Option<&str>,
    ) -> Result<()> {
        let salt = self.meta.decode_salt()?;
        let verifier = BASE64.decode(&self.meta.verifier_b64)?;
        let candidate = derive_key(passphrase, &salt, user_salt, self.meta.kdf_params)?;
        let check = decrypt_with_key(&verifier, &candidate)?;
        if check.as_slice() != VERIFIER_SENTINEL {
            return Err(NotesError::InvalidCredentials);
        }
        Ok(())
    }

    /// Generates a new random salt, derives a new `MasterKey`, and builds the updated `VaultMeta`
    /// without modifying disk until the caller finishes re-encrypting notes and attachments.
    pub(crate) fn prepare_rotation(
        &self,
        new_passphrase: &str,
        new_user_salt: Option<&str>,
    ) -> Result<(VaultMeta, MasterKey)> {
        if new_passphrase.chars().count() < MIN_PASSPHRASE_LEN {
            return Err(NotesError::WeakPassphrase);
        }
        let new_salt = generate_salt();
        let new_key = derive_key(new_passphrase, &new_salt, new_user_salt, self.meta.kdf_params)?;
        let new_verifier = encrypt_with_key(VERIFIER_SENTINEL, &new_key)?;

        let mut next_meta = self.meta.clone();
        next_meta.kdf_salt_b64 = BASE64.encode(new_salt);
        next_meta.has_user_salt = new_user_salt.is_some_and(|s| !s.is_empty());
        next_meta.verifier_b64 = BASE64.encode(new_verifier);
        next_meta.key_version = self.meta.key_version.saturating_add(1);
        Ok((next_meta, new_key))
    }

    /// Atomically persists the rotated `vault.meta.json` and replaces the in-memory `MasterKey`.
    pub(crate) fn commit_rotation(&mut self, next_meta: VaultMeta, new_key: MasterKey) -> Result<()> {
        let meta_path = self.dir.join(VAULT_META_FILE);
        let tmp_path = self.dir.join(format!("{}.{}.tmp", VAULT_META_FILE, Uuid::new_v4()));
        fs::write(&tmp_path, serde_json::to_string_pretty(&next_meta)?)?;
        fs::rename(&tmp_path, &meta_path)?;
        self.meta = next_meta;
        self.key = new_key;
        Ok(())
    }

    /// Provides crate-internal access to the unlocked master key.
    pub(crate) fn master_key(&self) -> &MasterKey {
        &self.key
    }
}

/// Computes a safe, deterministic folder prefix from a normalized account label/email.
pub fn hash_account_label(label: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(label.trim().to_lowercase().as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    hex[..24].to_string()
}
