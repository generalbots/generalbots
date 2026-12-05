//! `vault://` resolution contract (#3198): parse, redaction, typed refusals.

use std::collections::HashMap;

use super::*;

fn secret(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

#[test]
fn a_literal_secret_is_refused_before_anything_is_read() {
    let error = parse_reference("postgres://user:hunter2@db/x").expect_err("literal refused");
    assert_eq!(error.code, credential_codes::VALUE_REJECTED);
    assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
    // The refusal message cannot echo the pasted value.
    assert!(!error.message.contains("hunter2"));
    assert_eq!(
        parse_reference("").expect_err("empty refused").code,
        credential_codes::REFERENCE_REQUIRED
    );
}

#[test]
fn a_reference_is_parsed_and_the_mount_prefix_is_optional() {
    let plain = parse_reference("vault://secret/gbo/connectors/acme/db").expect("valid");
    assert_eq!(plain.path, "gbo/connectors/acme/db");
    assert_eq!(plain.field, None);
    let short = parse_reference("vault://gbo/connectors/acme/db#password").expect("valid");
    assert_eq!(short.path, "gbo/connectors/acme/db");
    assert_eq!(short.field.as_deref(), Some("password"));
}

#[test]
fn a_malformed_reference_is_refused_with_its_own_code() {
    for bad in [
        "vault://",
        "vault://secret",
        "vault://secret/gbo/../escape",
        "vault://secret/gbo/connectors/UPPER/db",
        "vault://secret/gbo/connectors/acme/db#",
        "vault://secret/gbo/connectors/acme/db#bad field",
        // A connector may not resolve the deployment's own secrets.
        "vault://secret/gbo/tables",
        "vault://secret/gbo/connectors",
    ] {
        let error = parse_reference(bad).expect_err("malformed refused");
        assert_eq!(
            error.code,
            credential_codes::INVALID_REFERENCE,
            "wrong code for {bad}"
        );
    }
}

#[tokio::test]
async fn a_missing_secret_is_a_typed_4xx_not_a_500() {
    let reference = parse_reference("vault://secret/gbo/connectors/acme/db").expect("valid");
    let error = resolve_with(&reference, |_path| async move { Ok(HashMap::new()) })
        .await
        .expect_err("empty secret refused");
    assert_eq!(error.code, credential_codes::NOT_FOUND);
    assert_eq!(error.status, StatusCode::NOT_FOUND);
    assert!(
        error.status.is_client_error(),
        "a missing secret must not be a server error"
    );
}

#[tokio::test]
async fn a_missing_field_is_a_typed_4xx() {
    let reference =
        parse_reference("vault://secret/gbo/connectors/acme/db#password").expect("valid");
    let data = secret(&[("host", "db"), ("username", "acme")]);
    let error = resolve_with(&reference, move |_path| {
        let data = data.clone();
        async move { Ok(data) }
    })
    .await
    .expect_err("missing field refused");
    assert_eq!(error.code, credential_codes::NOT_FOUND);
    assert_eq!(error.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_summary_lists_field_names_and_never_a_path_or_value() {
    let reference = parse_reference("vault://secret/gbo/connectors/acme/db").expect("valid");
    let data = secret(&[
        ("username", "acme"),
        ("password", "hunter2"),
        ("host", "db.internal"),
    ]);
    let resolved = resolve_with(&reference, move |_path| {
        let data = data.clone();
        async move { Ok(data) }
    })
    .await
    .expect("secret resolved");
    assert_eq!(resolved.reference, REDACTED_REFERENCE);
    assert!(resolved.redacted);
    assert_eq!(resolved.fields, vec!["host", "password", "username"]);
    let json = serde_json::to_string(&resolved).expect("summary serializes");
    assert!(!json.contains("hunter2"), "a value leaked: {json}");
    assert!(!json.contains("db.internal"), "a value leaked: {json}");
    assert!(!json.contains("acme/db"), "the path leaked: {json}");
}

#[tokio::test]
async fn the_reader_refusal_is_propagated_unchanged() {
    let reference = parse_reference("vault://secret/gbo/connectors/acme/db").expect("valid");
    let error = resolve_with(&reference, |_path| async move {
        Err(CredentialError::unavailable(
            credential_codes::UNAVAILABLE,
            "The secret store is not available",
        ))
    })
    .await
    .expect_err("reader refused");
    assert_eq!(error.code, credential_codes::UNAVAILABLE);
    assert_eq!(error.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn the_refusal_body_carries_the_code_and_no_value() {
    let (status, axum::Json(body)) = parse_reference("plain-text-password")
        .expect_err("refused")
        .refusal();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        body.get("code").and_then(|value| value.as_str()),
        Some(credential_codes::VALUE_REJECTED)
    );
    assert!(!body.to_string().contains("plain-text-password"));
}
