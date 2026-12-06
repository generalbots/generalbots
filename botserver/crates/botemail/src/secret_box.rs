//! Authenticated encryption for mail credentials at rest (GHSA-c5rc-7x8x-v9hr).
//!
//! Mailbox passwords and OAuth access/refresh tokens used to be stored as
//! reversible Base64, so a database, replica or backup leak exposed every
//! reusable credential. They are now sealed with AES-256-GCM under the platform
//! master key maintained by `botsecurity-crypto` — Vault
//! `secret/gbo/encryption` field `master_key` (#3242); no environment variable
//! can supply or replace it.
//!
//! Envelope layout: `v1:<standard-base64(nonce || ciphertext || tag)>`, where
//! `nonce` is 12 fresh random bytes per seal operation. The GCM tag
//! authenticates both the ciphertext and the associated data below, so a
//! modified value fails closed instead of decrypting to attacker-controlled
//! text.
//!
//! Decryption stays backward compatible: a value without the `v1:` prefix is a
//! legacy Base64 credential and is decoded as before, then re-sealed by the
//! next write. Standard Base64 never emits `:`, so a legacy value can not be
//! mistaken for an envelope.

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose, Engine as _};
use botsecurity_crypto::encryption::{derive_scope_key, load_master_encryption_key};
use rand::Rng;
use uuid::Uuid;

/// Prefix that marks an encrypted envelope; anything else is legacy Base64.
pub(crate) const ENVELOPE_PREFIX: &str = "v1:";

/// Associated data authenticated with every mail credential. It separates this
/// envelope from other users of the master key (messages, drive tokens, bot
/// configuration), so a sealed value can not be moved between them.
const ASSOCIATED_DATA: &[u8] = b"botemail:v1:credential";

/// Domain string mixed into the master key; mail credentials are not scoped to
/// a bot or branch, so the key is derived once for the whole mail subsystem.
const KEY_DOMAIN: &str = "email-credential";

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// Derives the AES-256 key from the platform master key.
fn credential_key() -> Vec<u8> {
    let master = load_master_encryption_key();
    derive_scope_key(&master, KEY_DOMAIN, &Uuid::nil())
}

fn cipher() -> Result<Aes256Gcm, String> {
    Aes256Gcm::new_from_slice(&credential_key())
        .map_err(|_| "Mail credential key has an invalid size".to_string())
}

/// Seals a password or OAuth token for storage.
///
/// Public so every writer of `user_email_accounts.password_encrypted` /
/// `*_token_encrypted` (provisioning, sample-data seeding) produces the same
/// envelope as the Mail app instead of storing a reversible credential.
///
/// An empty value stays empty: OAuth2 accounts created before their first
/// consent carry no secret, and an empty envelope would only add noise to rows
/// that are already meaningless.
pub fn seal(plaintext: &str) -> Result<String, String> {
    if plaintext.is_empty() {
        return Ok(String::new());
    }
    let mut rng = rand::rng();
    let nonce_bytes: [u8; NONCE_LEN] = std::array::from_fn(|_| rng.random());

    let ciphertext = cipher()?
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: plaintext.as_bytes(),
                aad: ASSOCIATED_DATA,
            },
        )
        .map_err(|_| "Mail credential encryption failed".to_string())?;

    let mut envelope = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    envelope.extend_from_slice(&nonce_bytes);
    envelope.extend_from_slice(&ciphertext);

    Ok(format!(
        "{ENVELOPE_PREFIX}{}",
        general_purpose::STANDARD.encode(envelope)
    ))
}

/// Whether a stored value still uses the pre-encryption format.
///
/// Empty values are not legacy credentials (OAuth2 accounts carry no secret
/// before their first consent), and a sealed envelope never needs a rewrite.
pub(crate) fn needs_reseal(value: &str) -> bool {
    !value.is_empty() && !value.starts_with(ENVELOPE_PREFIX)
}

/// Opens a stored password or OAuth token.
///
/// Legacy Base64 values are still readable so existing rows keep working; they
/// are migrated to an envelope by `credential_migration::migrate_legacy_credentials`.
/// A tampered or unauthentic envelope returns an error and never plaintext.
pub(crate) fn open(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return Ok(String::new());
    }
    match value.strip_prefix(ENVELOPE_PREFIX) {
        Some(payload) => open_envelope(payload),
        None => open_legacy(value),
    }
}

fn open_envelope(payload: &str) -> Result<String, String> {
    let raw = general_purpose::STANDARD
        .decode(payload)
        .map_err(|_| "Stored credential envelope is malformed".to_string())?;
    if raw.len() < NONCE_LEN + TAG_LEN {
        return Err("Stored credential envelope is truncated".to_string());
    }

    let (nonce_bytes, ciphertext) = raw.split_at(NONCE_LEN);
    let plaintext = cipher()?
        .decrypt(
            Nonce::from_slice(nonce_bytes),
            Payload {
                msg: ciphertext,
                aad: ASSOCIATED_DATA,
            },
        )
        .map_err(|_| "Stored credential failed authentication".to_string())?;

    String::from_utf8(plaintext).map_err(|_| "Stored credential is not valid UTF-8".to_string())
}

/// Decodes a credential written before encryption at rest was introduced.
fn open_legacy(value: &str) -> Result<String, String> {
    let bytes = general_purpose::STANDARD
        .decode(value)
        .map_err(|e| format!("Stored credential could not be decoded: {e}"))?;
    String::from_utf8(bytes).map_err(|e| format!("Stored credential is not valid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::{needs_reseal, open, seal, ENVELOPE_PREFIX, NONCE_LEN};
    use base64::{engine::general_purpose, Engine as _};

    #[test]
    fn seal_uses_the_versioned_envelope() {
        let sealed = seal("mailbox-password").expect("seal");

        assert!(sealed.starts_with(ENVELOPE_PREFIX), "{sealed}");
        // The plaintext must not be recoverable by Base64 alone.
        assert_ne!(sealed, general_purpose::STANDARD.encode("mailbox-password"));
    }

    #[test]
    fn seal_and_open_round_trip() {
        for plaintext in ["p@ssw0rd!", "refresh-token-value", "unicode-••-päss"] {
            let sealed = seal(plaintext).expect("seal");
            assert_eq!(open(&sealed).expect("open"), plaintext);
        }
    }

    #[test]
    fn two_seals_of_the_same_secret_differ() {
        let first = seal("same-secret").expect("seal");
        let second = seal("same-secret").expect("seal");

        assert_ne!(first, second, "the nonce must be random per row");
        assert_eq!(open(&first).expect("open"), open(&second).expect("open"));
    }

    #[test]
    fn tampered_tag_fails_authentication() {
        let sealed = seal("tamper-me").expect("seal");
        let payload = sealed
            .strip_prefix(ENVELOPE_PREFIX)
            .expect("envelope prefix");
        let mut raw = general_purpose::STANDARD
            .decode(payload)
            .expect("decode envelope");

        if let Some(last) = raw.last_mut() {
            *last ^= 0x01;
        }
        let tampered = format!("{ENVELOPE_PREFIX}{}", general_purpose::STANDARD.encode(raw));

        let error = open(&tampered).expect_err("tampered value must not open");
        assert!(error.contains("failed authentication"), "{error}");
    }

    #[test]
    fn truncated_envelope_is_rejected() {
        let sealed = format!(
            "{ENVELOPE_PREFIX}{}",
            general_purpose::STANDARD.encode([0u8; NONCE_LEN])
        );

        let error = open(&sealed).expect_err("truncated envelope");
        assert!(error.contains("truncated"), "{error}");
    }

    #[test]
    fn legacy_base64_still_decodes() {
        let legacy = general_purpose::STANDARD.encode("old-row-password");

        assert_eq!(open(&legacy).expect("legacy value"), "old-row-password");
        assert_eq!(open("").expect("empty credential"), "");
        assert_eq!(seal("").expect("seal empty"), "");
    }

    #[test]
    fn only_unsealed_non_empty_values_need_a_rewrite() {
        let sealed = seal("needs-no-rewrite").expect("seal");
        let legacy = general_purpose::STANDARD.encode("rewrite-me");

        assert!(!needs_reseal(&sealed));
        assert!(!needs_reseal(""));
        assert!(needs_reseal(&legacy));
        assert!(needs_reseal("not-base64"));
    }

    #[test]
    fn invalid_legacy_base64_is_an_error() {
        let error = open("not base64!!").expect_err("invalid base64");
        assert!(error.contains("could not be decoded"), "{error}");
    }
}
