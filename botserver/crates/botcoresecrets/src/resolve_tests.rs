//! Behaviour of the resolver itself: an injected map is the only input, a blank
//! field is missing, and the error text never carries a value.

use super::{resolve_blocking, resolve_from, resolve_key_from, SecretError};
use crate::registry::spec;
use std::collections::HashMap;

#[test]
fn an_unregistered_name_is_a_typed_failure() {
    let error = resolve_from("NOT_A_CREDENTIAL", |_| Ok(HashMap::new()))
        .expect_err("unregistered names never resolve");
    match &error {
        SecretError::UnknownName { name } => assert_eq!(name, "NOT_A_CREDENTIAL"),
        other => panic!("expected UnknownName, got {other:?}"),
    }
    assert!(resolve_blocking("NOT_A_CREDENTIAL").is_err());
}

#[test]
fn a_vault_read_failure_is_reported_as_unavailable() {
    let error = resolve_from("MASTER_KEY_PROBE", |_| Ok(HashMap::new())).expect_err("unknown");
    assert!(matches!(error, SecretError::UnknownName { .. }));

    let error = resolve_from("MESSAGE_ENCRYPTION_KEY", |_| {
        Err("connection refused".to_string())
    })
    .expect_err("a reader failure must not resolve");
    assert_eq!(
        error,
        SecretError::vault_unavailable("MESSAGE_ENCRYPTION_KEY", "gbo/encryption")
    );
    assert!(error.to_string().contains("gbo/encryption"));
}

#[test]
fn a_blank_field_is_missing_not_an_empty_secret() {
    for (value, label) in [("", "empty"), ("   ", "blank"), ("\n\t", "whitespace")] {
        let error = resolve_from("MESSAGE_ENCRYPTION_KEY", |_| {
            Ok(HashMap::from([(
                "master_key".to_string(),
                value.to_string(),
            )]))
        })
        .expect_err(&format!("{label} field must fail"));
        assert_eq!(
            error,
            SecretError::not_configured("MESSAGE_ENCRYPTION_KEY", "gbo/encryption", "master_key")
        );
        assert!(error.to_string().contains("gbo/encryption"));
        assert!(error.to_string().contains("master_key"));
    }
}

#[test]
fn the_value_is_trimmed_and_returned_verbatim_otherwise() {
    let value = resolve_from("MESSAGE_ENCRYPTION_KEY", |_| {
        Ok(HashMap::from([(
            "master_key".to_string(),
            "  abc123  ".to_string(),
        )]))
    })
    .expect("a present field resolves");
    assert_eq!(value, "abc123");
}

/// The environment is not part of the input at all: arming the old variable
/// changes nothing, in either direction.
#[test]
fn the_environment_is_not_an_input() {
    let spec = spec("MESSAGE_ENCRYPTION_KEY").expect("registered");
    std::env::set_var(spec.name, "sk_live_environment_only_value");

    let resolved = resolve_key_from(spec, |_| {
        Ok(HashMap::from([(
            spec.vault_key.to_string(),
            "vault-only-value".to_string(),
        )]))
    })
    .expect("Vault resolves");
    assert_eq!(resolved, "vault-only-value");

    let error = resolve_key_from(spec, |_| Ok(HashMap::new()))
        .expect_err("the environment cannot substitute for Vault");
    assert!(!error.to_string().contains("sk_live_environment_only_value"));
}

#[test]
fn the_internal_api_token_is_not_read_from_the_environment() {
    std::env::set_var(
        "INTERNAL_API_TOKEN",
        "internal-token-exported-by-a-unit-file",
    );
    let from_vault = resolve_from("INTERNAL_API_TOKEN", |path| {
        assert_eq!(path, "gbo/system/security");
        Ok(HashMap::from([(
            "internal_token".to_string(),
            "vault-token".to_string(),
        )]))
    })
    .expect("Vault resolves the internal token");
    assert_eq!(from_vault, "vault-token");

    let error = resolve_from("INTERNAL_API_TOKEN", |_| Ok(HashMap::new()))
        .expect_err("the environment is not a source");
    assert!(error.to_string().contains("gbo/system/security"));
    assert!(!error
        .to_string()
        .contains("internal-token-exported-by-a-unit-file"));
}

#[test]
fn location_reports_the_path_without_the_value() {
    let error = SecretError::not_configured("MAIL_PASS", "gbo/email", "smtp_password");
    assert_eq!(error.location(), Some(("gbo/email", "smtp_password")));
    let unavailable = SecretError::vault_unavailable("MAIL_PASS", "gbo/email");
    assert_eq!(unavailable.location(), Some(("gbo/email", "")));
    let unknown = SecretError::UnknownName {
        name: "WHATEVER".to_string(),
    };
    assert_eq!(unknown.location(), None);
}
