//! `GET /api/cloud/auth/oauth/:provider/start` — begin Cloud OIDC login.

use super::*;
use super::audit::record_oidc_audit;

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Response,
};
use std::sync::Arc;

use crate::SaasService;

use botsecurity_auth::oidc_login::{
    build_authorization_url, derive_signing_key, nonce_cookie, pkce_s256_challenge,
    register_nonce, FlowSigner, OidcFlowState, OidcProvider,
};
use super::config::{load_provider_runtime, RuntimeError};
use super::flow::OidcStartQuery;

fn provider_unavailable(status: StatusCode) -> (StatusCode, String) {
    (
        status,
        serde_json::json!({
            "error": "provider_unavailable",
            "message": "This sign-in provider is not available.",
        })
        .to_string(),
    )
}

/// Begins an OIDC flow only for an enabled, fully configured provider. No
/// redirect is emitted for unknown, disabled or secret-less providers.
pub(crate) async fn handle_oidc_start(
    State(service): State<Arc<SaasService>>,
    Path(provider_name): Path<String>,
    Query(query): Query<OidcStartQuery>,
) -> Result<Response, (StatusCode, String)> {
    let Some(provider) = OidcProvider::parse(&provider_name) else {
        return Err(provider_unavailable(StatusCode::NOT_FOUND));
    };
    let runtime = match load_provider_runtime(&service, provider).await {
        Ok(runtime) => runtime,
        Err(error) => {
            let reason = match error {
                RuntimeError::StorageUnavailable => {
                    record_oidc_audit(
                        &service,
                        None,
                        "oidc.login.failed",
                        provider.as_str(),
                        Some("provider_storage_unavailable"),
                        false,
                    );
                    return Err(provider_unavailable(StatusCode::SERVICE_UNAVAILABLE));
                }
                RuntimeError::InvalidConfiguration => "invalid_provider_configuration",
                RuntimeError::DisabledOrMissing => "provider_unavailable",
            };
            record_oidc_audit(
                &service,
                None,
                "oidc.login.denied",
                provider.as_str(),
                Some(reason),
                false,
            );
            return Err(provider_unavailable(StatusCode::NOT_FOUND));
        }
    };
    let state = OidcFlowState::new(
        provider.as_str(),
        query.redirect_after(),
        query.public_query(),
    );
    let signing_key = derive_signing_key(&service.config.jwt_secret);
    let signer = FlowSigner::from_secret(&signing_key).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({
                "error": "signin_unavailable",
                "message": "Sign-in state could not be created.",
            })
            .to_string(),
        )
    })?;
    let signed_state = signer.sign(&state).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({
                "error": "signin_unavailable",
                "message": "Sign-in state could not be created.",
            })
            .to_string(),
        )
    })?;
    let challenge = pkce_s256_challenge(&state.pkce_verifier);
    let authorization_url = build_authorization_url(
        provider,
        &runtime.meta.client_id,
        &runtime.meta.redirect_uri,
        runtime.tenant.as_deref(),
        &signed_state,
        &state.nonce,
        &challenge,
    )
    .map_err(|_| provider_unavailable(StatusCode::NOT_FOUND))?;
    register_nonce(&state.nonce, state.created_at);
    let Some(cookie) = nonce_cookie(&state.nonce) else {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({
                "error": "signin_unavailable",
                "message": "Sign-in state could not be bound to this browser.",
            })
            .to_string(),
        ));
    };
    Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(header::LOCATION, authorization_url)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::REFERRER_POLICY, "no-referrer")
        .header(header::SET_COOKIE, cookie)
        .body(Body::empty())
        .map_err(|error| {
            tracing::error!("OIDC start response failed: {error}");
            provider_unavailable(StatusCode::INTERNAL_SERVER_ERROR)
        })
}
