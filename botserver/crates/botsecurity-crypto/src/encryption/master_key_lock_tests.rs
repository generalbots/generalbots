//! The platform master key comes from Vault and nowhere else (#3242).
//!
//! `MESSAGE_ENCRYPTION_KEY` and `JWT_SECRET` used to be read from the process
//! environment. These tests pin the two properties that replace them: the
//! derivation is deterministic for a given Vault value, and an environment
//! value cannot manufacture a key.

use super::{derive_master_key, MASTER_KEY_SECRET};
use botcoresecrets::resolve_from;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[test]
fn a_64_character_hex_value_is_the_key_itself() {
    let hex_value = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let key = derive_master_key(hex_value);
    assert_eq!(key.len(), 32);
    assert_eq!(hex::encode(&key), hex_value);
}

#[test]
fn any_other_value_is_hashed_to_32_bytes() {
    let passphrase = "operator chosen master passphrase";
    let key = derive_master_key(passphrase);
    assert_eq!(key.len(), 32);
    assert_eq!(key, Sha256::digest(passphrase.as_bytes()).to_vec());
    // Deterministic across calls: a restart must derive the same key.
    assert_eq!(key, derive_master_key(passphrase));
    // A 62-character hex string is not a key (not 32 bytes): it is hashed.
    let short_hex = "00112233445566778899aabbccddeeff00112233445566778899aabbccddee";
    assert_eq!(short_hex.len(), 62);
    assert_eq!(
        derive_master_key(short_hex),
        Sha256::digest(short_hex.as_bytes()).to_vec()
    );
}

#[test]
fn the_master_key_lives_at_the_encryption_path() {
    let spec = botcoresecrets::secret_spec(MASTER_KEY_SECRET).expect("registered credential");
    assert_eq!(spec.vault_path, "gbo/encryption");
    assert_eq!(spec.vault_key, "master_key");
}

#[test]
fn an_environment_value_cannot_supply_the_master_key() {
    std::env::set_var(MASTER_KEY_SECRET, "sk_live_environment_only_master_key");
    std::env::set_var("JWT_SECRET", "ghp_environment_only_signing_key");

    let from_vault = resolve_from(MASTER_KEY_SECRET, |path| {
        assert_eq!(path, "gbo/encryption");
        Ok(HashMap::from([(
            "master_key".to_string(),
            "vault-master-key".to_string(),
        )]))
    })
    .expect("Vault resolves the key");
    assert_eq!(from_vault, "vault-master-key");

    let error = resolve_from(MASTER_KEY_SECRET, |_| Ok(HashMap::new()))
        .expect_err("the environment is not a source");
    let message = error.to_string();
    assert!(message.contains("gbo/encryption"));
    assert!(message.contains("master_key"));
    assert!(!message.contains("sk_live_environment_only_master_key"));
    assert!(!message.contains("ghp_environment_only_signing_key"));
}
