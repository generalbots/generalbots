//! The Meet credentials of the #3242 contract resolve from Vault only.
//!
//! `MEET_TURN_SECRET`, `TURN_CREDENTIAL` and `BOTMODELS_API_KEY` used to be read
//! from the process environment. The resolver receives a field map and nothing
//! else, so these tests can arm the old variables and prove they change nothing.

use botcoresecrets::{resolve_from, SecretError};
use std::collections::HashMap;

/// The three names, their Vault home and the failure they must report.
const MEET_SECRETS: [(&str, &str, &str); 3] = [
    ("MEET_TURN_SECRET", "gbo/meet", "turn_secret"),
    ("TURN_CREDENTIAL", "gbo/meet", "turn_credential"),
    ("BOTMODELS_API_KEY", "gbo/system/models", "api_key"),
];

#[test]
fn a_vault_value_wins_for_every_meet_credential() {
    for (name, path, key) in MEET_SECRETS {
        let value = resolve_from(name, |read_path| {
            assert_eq!(read_path, path, "{name} read the wrong path");
            Ok(HashMap::from([(key.to_string(), "vault-owned".to_string())]))
        })
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(value, "vault-owned", "{name} did not use the Vault value");
    }
}

#[test]
fn the_environment_alone_does_not_configure_a_meet_credential() {
    for (name, path, key) in MEET_SECRETS {
        std::env::set_var(name, "ghp_meet_environment_only");
        let error = resolve_from(name, |_| Ok(HashMap::new()))
            .expect_err("a Meet credential cannot come from the environment");
        assert_eq!(error, SecretError::not_configured(name, path, key));
        let message = error.to_string();
        assert!(message.contains(path), "{name}: message lost the path");
        assert!(message.contains(key), "{name}: message lost the key");
        assert!(!message.contains("ghp_meet_environment_only"));
    }
}

#[test]
fn every_meet_entry_is_registered_with_the_expected_home() {
    for (name, path, key) in MEET_SECRETS {
        let spec = botcoresecrets::secret_spec(name).unwrap_or_else(|| panic!("{name} unregistered"));
        assert_eq!(spec.vault_path, path);
        assert_eq!(spec.vault_key, key);
    }
}
