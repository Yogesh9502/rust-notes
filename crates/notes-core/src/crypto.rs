use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use argon2::{Algorithm, Argon2, Params, Version};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::error::{NotesError, Result};

/// Magic bytes for self-contained passphrase+salt encrypted envelopes (`RN01`).
pub const ENVELOPE_MAGIC: &[u8; 4] = b"RN01";
/// Magic bytes for fast master-key encrypted note payloads (`RK01`).
pub const KEY_BLOB_MAGIC: &[u8; 4] = b"RK01";
pub const CRYPTO_VERSION: u8 = 1;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
pub const KEY_LEN: usize = 32;

/// Argon2id parameters stored in `vault.meta.json` so future versions can tune them cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// Memory cost in KiB (default: 19 MiB, OWASP-recommended baseline for interactive logins).
    pub m_cost_kib: u32,
    /// Number of passes / iterations.
    pub t_cost: u32,
    /// Degree of parallelism (lanes).
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_cost_kib: 19_456, // 19 MiB
            t_cost: 2,
            p_cost: 1,
        }
    }
}

/// 256-bit master encryption key that is automatically wiped from memory when dropped.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct MasterKey([u8; KEY_LEN]);

impl MasterKey {
    /// Exposes raw key bytes only inside crate internals.
    pub(crate) fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

/// Generates a cryptographically secure random 16-byte salt.
pub fn generate_salt() -> [u8; SALT_LEN] {
    let mut salt = [0u8; SALT_LEN];
    OsRng.fill_bytes(&mut salt);
    salt
}

/// Generates a cryptographically secure random 12-byte GCM nonce.
fn generate_nonce() -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    nonce
}

/// Combines the user's passphrase with an optional user-supplied secret salt ("pepper")
/// using length-prefixed framing to prevent ambiguity between the two inputs.
fn build_kdf_input(passphrase: &str, user_salt: Option<&str>) -> Zeroizing<Vec<u8>> {
    let pass_bytes = passphrase.as_bytes();
    let salt_bytes = user_salt.unwrap_or("").as_bytes();

    if salt_bytes.is_empty() {
        return Zeroizing::new(pass_bytes.to_vec());
    }

    // Domain-separated SHA-256 pre-hash of (passphrase, user_salt) keeps input fixed-size
    // and guarantees ("ab", "c") never collides with ("a", "bc").
    let mut hasher = Sha256::new();
    hasher.update(b"rust-notes:kdf-v1");
    hasher.update((pass_bytes.len() as u64).to_be_bytes());
    hasher.update(pass_bytes);
    hasher.update((salt_bytes.len() as u64).to_be_bytes());
    hasher.update(salt_bytes);
    Zeroizing::new(hasher.finalize().to_vec())
}

/// Derives a 256-bit `MasterKey` using Argon2id with a random salt (and optional user salt/pepper).
pub fn derive_key(
    passphrase: &str,
    salt: &[u8; SALT_LEN],
    user_salt: Option<&str>,
    params: KdfParams,
) -> Result<MasterKey> {
    let argon_params = Params::new(params.m_cost_kib, params.t_cost, params.p_cost, Some(KEY_LEN))
        .map_err(|e| NotesError::Crypto(format!("invalid Argon2id parameters: {e}")))?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let input = build_kdf_input(passphrase, user_salt);

    let mut key_bytes = [0u8; KEY_LEN];
    argon2
        .hash_password_into(&input, salt, &mut key_bytes)
        .map_err(|e| NotesError::Crypto(format!("Argon2id key derivation failed: {e}")))?;

    Ok(MasterKey(key_bytes))
}

/// Encrypts `plaintext` with an already-derived `MasterKey` using AES-256-GCM.
///
/// Binary layout: `[RK01 (4)] [version (1)] [nonce (12)] [ciphertext + 16-byte tag]`
pub fn encrypt_with_key(plaintext: &[u8], key: &MasterKey) -> Result<Vec<u8>> {
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|e| NotesError::Crypto(format!("cipher init failed: {e}")))?;
    let nonce_bytes = generate_nonce();
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| NotesError::Crypto(format!("encryption failed: {e}")))?;

    let mut out = Vec::with_capacity(KEY_BLOB_MAGIC.len() + 1 + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(KEY_BLOB_MAGIC);
    out.push(CRYPTO_VERSION);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts a `RK01` payload with an already-derived `MasterKey`.
/// Returns `Zeroizing<Vec<u8>>` so decrypted bytes are wiped on drop.
pub fn decrypt_with_key(blob: &[u8], key: &MasterKey) -> Result<Zeroizing<Vec<u8>>> {
    let header_len = KEY_BLOB_MAGIC.len() + 1 + NONCE_LEN;
    if blob.len() < header_len + 16 {
        return Err(NotesError::InvalidEnvelope("payload too short".into()));
    }
    if &blob[..4] != KEY_BLOB_MAGIC {
        return Err(NotesError::InvalidEnvelope("bad magic header (expected RK01)".into()));
    }
    let version = blob[4];
    if version != CRYPTO_VERSION {
        return Err(NotesError::InvalidEnvelope(format!(
            "unsupported crypto version: {version}"
        )));
    }

    let nonce = Nonce::from_slice(&blob[5..5 + NONCE_LEN]);
    let ciphertext = &blob[header_len..];

    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|e| NotesError::Crypto(format!("cipher init failed: {e}")))?;

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| NotesError::InvalidCredentials)?;

    Ok(Zeroizing::new(plaintext))
}

/// Encrypts `plaintext` into a self-contained salted `RN01` envelope using a fresh random salt.
///
/// Binary layout: `[RN01 (4)] [version (1)] [salt (16)] [nonce (12)] [ciphertext + 16-byte tag]`
pub fn encrypt_envelope(
    plaintext: &[u8],
    passphrase: &str,
    user_salt: Option<&str>,
    params: KdfParams,
) -> Result<Vec<u8>> {
    let salt = generate_salt();
    let key = derive_key(passphrase, &salt, user_salt, params)?;
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|e| NotesError::Crypto(format!("cipher init failed: {e}")))?;
    let nonce_bytes = generate_nonce();
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| NotesError::Crypto(format!("encryption failed: {e}")))?;

    let mut out =
        Vec::with_capacity(ENVELOPE_MAGIC.len() + 1 + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(ENVELOPE_MAGIC);
    out.push(CRYPTO_VERSION);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts a self-contained salted `RN01` envelope using the passphrase and optional user salt.
pub fn decrypt_envelope(
    envelope: &[u8],
    passphrase: &str,
    user_salt: Option<&str>,
    params: KdfParams,
) -> Result<Zeroizing<Vec<u8>>> {
    let header_len = ENVELOPE_MAGIC.len() + 1 + SALT_LEN + NONCE_LEN;
    if envelope.len() < header_len + 16 {
        return Err(NotesError::InvalidEnvelope("envelope too short".into()));
    }
    if &envelope[..4] != ENVELOPE_MAGIC {
        return Err(NotesError::InvalidEnvelope("bad magic header (expected RN01)".into()));
    }
    let version = envelope[4];
    if version != CRYPTO_VERSION {
        return Err(NotesError::InvalidEnvelope(format!(
            "unsupported crypto version: {version}"
        )));
    }

    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&envelope[5..5 + SALT_LEN]);
    let nonce_start = 5 + SALT_LEN;
    let nonce = Nonce::from_slice(&envelope[nonce_start..nonce_start + NONCE_LEN]);
    let ciphertext = &envelope[header_len..];

    let key = derive_key(passphrase, &salt, user_salt, params)?;
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|e| NotesError::Crypto(format!("cipher init failed: {e}")))?;

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| NotesError::InvalidCredentials)?;

    Ok(Zeroizing::new(plaintext))
}
