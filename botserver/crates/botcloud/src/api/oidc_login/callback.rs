//! `GET /api/cloud/auth/oauth/:provider/callback` — complete Cloud OIDC login.

use std::time::Duration;

use super::*;
use serde::Deserialize;

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

use crate::SaasService;

use botsecurity_auth::oidc_login::{
    clear_nonce_cookie, derive_signing_key, now_secs, verify_browser_nonce,
    verify_id_token, FlowSigner, IdTokenExpectations, OidcProvider,
};
use super::account::{resolve_account, AccountFailure};
use super::audit::record_oidc_audit;
use super::config::{load_provider_runtime, RuntimeError};
use super::exchange::{exchange_code, ExchangeError};
use super::flow::{login_error_redirect, token_error_code};
use super::session::{create_oidc_session, session_redirect_response};

#[derive(Debug, Default, Deserialize)]
pub(crate) struct OidcCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

fn error_redirect(code: &str, public_query: &[(String, String)]) -> Response {
    let location = login_error_redirect(code, public_query);
    let mut builder = Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(header::LOCATION, location)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::REFERRER_POLICY, "no-referrer");
    if let Some(clear) = clear_nonce_cookie() {
        builder = builder.header(header::SET_COOKIE, clear);
    }
    match builder.body(Body::empty()) {
        Ok(response) => response,
        Err(error) => {
            tracing::error!("OIDC error redirect failed: {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Sign-in failed").into_response()
        }
    }
}

fn denied(
    service: &SaasService,
    provider: &str,
    reason: &str,
    ui_code: &str,
    public_query: &[(String, String)],
) -> Response {
    record_oidc_audit(
        service,
        None,
        "oidc.login.denied",
        provider,
        Some(reason),
        false,
    );
    error_redirect(ui_code, public_query)
}

fn failed(
    service: &SaasService,
    provider: &str,
    reason: &str,
    ui_code: &str,
    public_query: &[(String, String)],
) -> Response {
    record_oidc_audit(
        service,
        None,
        "oidc.login.failed",
        provider,
        Some(reason),
        false,
    );
    error_redirect(ui_code, public_query)
}

pub(crate) async fn handle_oidc_callback(
    State(service): State<Arc<SaasService>>,
    Path(provider_name): Path<String>,
    headers: HeaderMap,
    Query(query): Query<OidcCallbackQuery>,
) -> Response {
    let Some(provider) = OidcProvider::parse(&provider_name) else {
        return error_redirect("provider_unavailable", &[]);
    };
    let provider_key = provider.as_str();
    if let Some(provider_error) = query.error.as_deref() {
        let code = if provider_error.eq_ignore_ascii_case("access_denied") {
            "access_denied"
        } else {
            "provider_denied"
        };
        tracing::warn!("OIDC provider {} returned {code}", provider_key);
        return denied(&service, provider_key, code, code, &[]);
    }
    let Some(state_param) = query.state.as_deref().filter(|value| !value.is_empty()) else {
        return failed(
            &service,
            provider_key,
            "missing_state",
            "invalid_state",
            &[],
        );
    };
    let signing_key = derive_signing_key(&service.config.jwt_secret);
    let signer = match FlowSigner::from_secret(&signing_key) {
        Ok(signer) => signer,
        Err(_) => {
            return failed(
                &service,
                provider_key,
                "state_signer_unavailable",
                "signin_failed",
                &[],
            )
        }
    };
    let flow = match signer.verify(state_param) {
        Ok(flow) => flow,
        Err(error) => {
            tracing::warn!("OIDC state rejected for {provider_key}: {error}");
            return failed(
                &service,
                provider_key,
                "invalid_state",
                "invalid_state",
                &[],
            );
        }
    };
    let public_query = flow.public_query.clone();
    if flow.provider != provider_key {
        return failed(
            &service,
            provider_key,
            "provider_mismatch",
            "invalid_state",
            &public_query,
        );
    }
    if let Err(error) = verify_browser_nonce(&headers, &flow.nonce, now_secs()) {
        tracing::warn!("OIDC browser binding rejected for {provider_key}: {error}");
        return failed(
            &service,
            provider_key,
            "invalid_browser_binding",
            "invalid_state",
            &public_query,
        );
    }
    let runtime = match load_provider_runtime(&service, provider).await {
        Ok(runtime) => runtime,
        Err(error) => {
            let ui_code = if matches!(error, RuntimeError::StorageUnavailable) {
                "signin_failed"
            } else {
                "provider_unavailable"
            };
            return denied(
                &service,
                provider_key,
                "provider_unavailable",
                ui_code,
                &public_query,
            );
        }
    };
    let Some(code) = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 4096)
    else {
        return failed(
            &service,
            provider_key,
            "missing_code",
            "signin_failed",
            &public_query,
        );
    };
    let http_client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            tracing::error!("OIDC HTTP client unavailable: {error}");
            return failed(
                &service,
                provider_key,
                "http_client_unavailable",
                "provider_unavailable",
                &public_query,
            );
        }
    };
    let id_token = match exchange_code(
        &http_client,
        provider,
        runtime.tenant.as_deref(),
        &runtime.meta.client_id,
        &runtime.client_secret,
        &runtime.meta.redirect_uri,
        code,
        &flow.pkce_verifier,
    )
    .await
    {
        Ok(token) => token,
        Err(error) => {
            tracing::warn!(
                "OIDC code exchange failed for {provider_key}: {}",
                error.as_code()
            );
            let ui_code = if matches!(error, ExchangeError::Unavailable) {
                "provider_unavailable"
            } else {
                "signin_failed"
            };
            return failed(
                &service,
                provider_key,
                error.as_code(),
                ui_code,
                &public_query,
            );
        }
    };
    let expectations = IdTokenExpectations {
        provider,
        client_id: &runtime.meta.client_id,
        nonce: &flow.nonce,
        microsoft_tenant: runtime.tenant.as_deref(),
        allowed_email_domains: runtime.allowed_email_domains(),
    };
    let identity = match verify_id_token(&id_token, &expectations, &http_client).await {
        Ok(identity) => identity,
        Err(error) => {
            tracing::warn!(
                "OIDC ID token rejected for {provider_key}: {}",
                error.as_code()
            );
            return denied(
                &service,
                provider_key,
                error.as_code(),
                token_error_code(error),
                &public_query,
            );
        }
    };
    let mut conn = match service.pool().get() {
        Ok(conn) => conn,
        Err(error) => {
            tracing::error!("OIDC login database unavailable: {error}");
            return failed(
                &service,
                provider_key,
                "account_lookup_failed",
                "signin_failed",
                &public_query,
            );
        }
    };
    let outcome = match resolve_account(&mut conn, provider, &identity) {
        Ok(outcome) => outcome,
        Err(AccountFailure::Deny(reason)) => {
            return denied(
                &service,
                provider_key,
                reason.as_code(),
                reason.ui_code(),
                &public_query,
            );
        }
        Err(AccountFailure::Conflict) => {
            return denied(
                &service,
                provider_key,
                "account_conflict",
                "account_conflict",
                &public_query,
            );
        }
        Err(AccountFailure::Database(error)) => {
            tracing::error!("OIDC account lookup failed: {error}");
            return failed(
                &service,
                provider_key,
                "account_lookup_failed",
                "signin_failed",
                &public_query,
            );
        }
    };
    let session = match create_oidc_session(&service, &mut conn, &outcome.account).await {
        Ok(session) => session,
        Err(error) => {
            tracing::error!("OIDC session creation failed: {error}");
            return failed(
                &service,
                provider_key,
                "session_failed",
                "signin_failed",
                &public_query,
            );
        }
    };
    let action = if outcome.linked {
        "oidc.login.linked"
    } else {
        "oidc.login.success"
    };
    record_oidc_audit(
        &service,
        Some(&session.claim_email),
        action,
        provider_key,
        None,
        outcome.linked,
    );
    let request_origin_value = request_origin(&headers, &service.config.base_url);
    match session_redirect_response(
        &headers,
        &session,
        &service.config.base_url,
        flow.redirect_after.as_deref(),
        &public_query,
        &request_origin_value,
    ) {
        Ok(response) => response,
        Err(error) => {
            tracing::error!("OIDC redirect construction failed: {error}");
            failed(
                &service,
                provider_key,
                "redirect_failed",
                "signin_failed",
                &public_query,
            )
        }
    }
}
