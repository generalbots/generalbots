//! Handler-level refusals for the credential route (#3198).

use super::*;
use crate::auth::SheetUser;
use axum::extract::Extension;
use axum::http::StatusCode;

#[tokio::test]
async fn an_unauthenticated_call_is_refused_before_any_read() {
    let error = handle_resolve_credential(
        None,
        Json(CredentialResolveRequest {
            reference: "vault://secret/gbo/connectors/acme/db".to_string(),
        }),
    )
    .await
    .expect_err("unauthenticated");
    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_literal_value_answers_a_typed_4xx_and_echoes_nothing() {
    let error = handle_resolve_credential(
        Some(Extension(SheetUser::verified("u-alice", "Alice"))),
        Json(CredentialResolveRequest {
            reference: "hunter2".to_string(),
        }),
    )
    .await
    .expect_err("literal refused");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    let body = error.1 .0;
    assert_eq!(
        body.get("code").and_then(|value| value.as_str()),
        Some(crate::credentials::credential_codes::VALUE_REJECTED)
    );
    assert!(!body.to_string().contains("hunter2"));
}

#[tokio::test]
async fn an_empty_reference_answers_its_own_code() {
    let error = handle_resolve_credential(
        Some(Extension(SheetUser::verified("u-alice", "Alice"))),
        Json(CredentialResolveRequest::default()),
    )
    .await
    .expect_err("empty refused");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        error
            .1
             .0
            .get("code")
            .and_then(|value| value.as_str()),
        Some(crate::credentials::credential_codes::REFERENCE_REQUIRED)
    );
}
