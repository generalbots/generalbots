//! The Drive connection resolves from Vault only (#3242).
//!
//! These tests arm the retired `OTTERIO_*` variables and prove they change
//! nothing: the field map is the whole input of `parse_drive_fields`.

use super::*;
use std::collections::HashMap;

fn drive_spec() -> &'static SecretSpec {
    secret_spec(DRIVE_SECRET_NAME).expect("OTTERIO_ACCESS_KEY is not registered")
}

fn vault_fields() -> HashMap<String, String> {
    HashMap::from([
        ("host".to_string(), "drive.internal".to_string()),
        ("port".to_string(), "9100".to_string()),
        ("accesskey".to_string(), "vault-access".to_string()),
        ("secret".to_string(), "vault-secret".to_string()),
        ("bucket".to_string(), "vault-bucket".to_string()),
    ])
}

#[test]
fn a_vault_field_map_beats_the_environment() {
    std::env::set_var("OTTERIO_ACCESS_KEY", "environment-access");
    std::env::set_var("OTTERIO_SECRET_KEY", "environment-secret");
    std::env::set_var("OTTERIO_ENDPOINT", "http://environment.invalid");
    std::env::set_var("OTTERIO_BUCKET", "environment-bucket");
    std::env::set_var("OTTERIO_SERVER", "environment.invalid:1");

    let config =
        parse_drive_fields(drive_spec(), &vault_fields()).expect("the Vault map builds Drive");

    assert_eq!(config.access_key, "vault-access");
    assert_eq!(config.secret_key, "vault-secret");
    assert_eq!(config.bucket, "vault-bucket");
    assert_eq!(config.server, "drive.internal:9100");
    assert_eq!(config.endpoint, "http://drive.internal:9100");
    assert_eq!(config.backend, "otterio");
    assert_eq!(config.region, "auto");
}

#[test]
fn the_environment_alone_does_not_configure_drive() {
    std::env::set_var("OTTERIO_ACCESS_KEY", "environment-access");
    std::env::set_var("OTTERIO_SECRET_KEY", "environment-secret");

    let error = parse_drive_fields(drive_spec(), &HashMap::new())
        .expect_err("the environment configured Drive");

    assert_eq!(
        error,
        SecretError::not_configured("OTTERIO_ACCESS_KEY", "gbo/drive", "host")
    );
    let message = error.to_string();
    assert!(
        message.contains("gbo/drive"),
        "the path is missing: {message}"
    );
    assert!(!message.contains("environment-access"));
    assert!(!message.contains("environment-secret"));
}

#[test]
fn a_missing_credential_names_the_field_key() {
    let mut fields = vault_fields();
    fields.remove("secret");

    let error = parse_drive_fields(drive_spec(), &fields)
        .expect_err("a Drive connection without a secret key");

    assert_eq!(
        error,
        SecretError::not_configured("OTTERIO_ACCESS_KEY", "gbo/drive", "secret")
    );
}

#[test]
fn the_optional_backend_fields_are_read_from_the_same_path() {
    let mut fields = vault_fields();
    fields.insert("endpoint".to_string(), "https://s3.example.com/".to_string());
    fields.insert("backend".to_string(), "b2".to_string());
    fields.insert("region".to_string(), "eu-central-1".to_string());
    fields.insert(
        "fallback_endpoint".to_string(),
        "https://fallback.example.com/".to_string(),
    );

    let config = parse_drive_fields(drive_spec(), &fields).expect("the backend fields are optional");

    assert_eq!(config.endpoint, "https://s3.example.com");
    assert_eq!(config.backend, "b2");
    assert_eq!(config.region, "eu-central-1");
    assert_eq!(config.fallback_endpoint, "https://fallback.example.com");
    assert_eq!(config.server, "drive.internal:9100");
}
