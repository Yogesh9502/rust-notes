//! Encrypted device-pairing bundles (`RNP1:<base64>`).
//!
//! Lets a user transfer their cloud storage setup (Koofr WebDAV / Backblaze B2 S3)
//! and account label from an already-signed-in PC to a phone (or second PC)
//! **without** re-typing URLs, bucket names, key IDs, or app passwords — and
//! **without** any central server.
//!
//! The payload is encrypted with the exact same salted **Argon2id + AES-256-GCM**
//! envelope as notes, locked with a temporary pairing PIN chosen by the user.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};

use crate::{
    crypto::{decrypt_envelope, encrypt_envelope, KdfParams},
    error::{NotesError, Result},
};

pub const PAIRING_PREFIX: &str = "RNP1:";

/// Encrypts arbitrary JSON pairing bytes with `pin` into a copy-pastable `RNP1:...` code.
pub fn encode_pairing_code(payload_json: &[u8], pin: &str) -> Result<String> {
    encode_pairing_code_with_params(payload_json, pin, KdfParams::default())
}

pub fn encode_pairing_code_with_params(
    payload_json: &[u8],
    pin: &str,
    params: KdfParams,
) -> Result<String> {
    let trimmed_pin = pin.trim();
    if trimmed_pin.chars().count() < 6 {
        return Err(NotesError::Crypto(
            "Pairing PIN must be at least 6 characters.".into(),
        ));
    }
    let envelope = encrypt_envelope(payload_json, trimmed_pin, None, params)?;
    Ok(format!("{PAIRING_PREFIX}{}", BASE64.encode(envelope)))
}

/// Decrypts an `RNP1:...` pairing code (or raw `.rnlink` file text) using `pin`.
pub fn decode_pairing_code(code: &str, pin: &str) -> Result<Vec<u8>> {
    decode_pairing_code_with_params(code, pin, KdfParams::default())
}

pub fn decode_pairing_code_with_params(
    code: &str,
    pin: &str,
    params: KdfParams,
) -> Result<Vec<u8>> {
    let cleaned: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let b64 = cleaned
        .strip_prefix(PAIRING_PREFIX)
        .ok_or_else(|| {
            NotesError::InvalidEnvelope("Invalid pairing code (must start with RNP1:).".into())
        })?;
    let raw = BASE64
        .decode(b64)
        .map_err(|e| NotesError::InvalidEnvelope(format!("Invalid base64 in pairing code: {e}")))?;
    let plain = decrypt_envelope(&raw, pin.trim(), None, params)?;
    Ok(plain.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast_kdf() -> KdfParams {
        KdfParams {
            m_cost_kib: 1024,
            t_cost: 1,
            p_cost: 1,
        }
    }

    #[test]
    fn pairing_code_roundtrip_ignores_whitespace_and_rejects_bad_pin() {
        let payload = br#"{"account_label":"me@example.com","provider":"koofr"}"#;
        let code = encode_pairing_code_with_params(payload, "pin-1234", fast_kdf()).unwrap();
        assert!(code.starts_with(PAIRING_PREFIX));

        // Users pasting across chat apps often pick up stray newlines/spaces.
        let wrapped = format!("  {}\n  ", code.replace("RNP1:", "RNP1:\n"));
        let decoded = decode_pairing_code_with_params(&wrapped, "pin-1234", fast_kdf()).unwrap();
        assert_eq!(decoded.as_slice(), payload);

        // Wrong PIN must fail cleanly.
        assert!(decode_pairing_code_with_params(&code, "wrong-pin", fast_kdf()).is_err());

        // Short PIN rejected.
        assert!(encode_pairing_code_with_params(payload, "123", fast_kdf()).is_err());
    }
}
