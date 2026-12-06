//! The mail credentials of the #3242 contract resolve from Vault only.
//!
//! `MAIL_OAUTH_STATE_SECRET` and `ZITADEL_CLIENT_SECRET` used to be read from
//! the process environment. The resolver receives a field map and nothing else,
//! so these tests can arm the old variables and prove they change nothing.

use botcoresecrets::{resolve_from, SecretError};
use std::collections::HashMap;

/// Both names, their Vault home and the failure they must report.
const MAIL_SECRETS: [(&str, &str, &str); 2] = [
    ("MAIL_OAUTH_STATE_SECRET", "gbo/email", "oauth_state_secret"),
    ("ZITADEL_CLIENT_SECRET", "gbo/directory", "client_secret"),
];

#[test]
fn a_vault_value_wins_for_every_mail_credential() {
    for (name, path, key) in MAIL_SECRETS {
        let value = resolve_from(name, |read_path| {
            assert_eq!(read_path, path, "{name} read the wrong path");
            Ok(HashMap::from([(key.to_string(), "vault-owned".to_string())]))
        })
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(value, "vault-owned", "{name} did not use the Vault value");
    }
}

#[test]
fn the_environment_alone_does_not_configure_a_mail_credential() {
    for (name, path, key) in MAIL_SECRETS {
        std::env::set_var(name, "sk_live_mail_environment_only");
        let error = resolve_from(name, |_| Ok(HashMap::new()))
            .expect_err("a mail credential cannot come from the environment");
        assert_eq!(error, SecretError::not_configured(name, path, key));
        let message = error.to_string();
        assert!(message.contains(path), "{name}: message lost the path");
        assert!(message.contains(key), "{name}: message lost the key");
        assert!(!message.contains("sk_live_mail_environment_only"));
    }
}

#[test]
fn every_mail_entry_is_registered_with_the_expected_home() {
    for (name, path, key) in MAIL_SECRETS {
        let spec = botcoresecrets::secret_spec(name).unwrap_or_else(|| panic!("{name} unregistered"));
        assert_eq!(spec.vault_path, path);
        assert_eq!(spec.vault_key, key);
    }
}
