//! Status, resend, retry and start-over actions for resumable signup (#4230).
//!
//! All resume actions are POST actions on `/api/cloud/auth/signup`, which keeps
//! the existing anonymous route/CSRF/origin allow-list unchanged. Authorization
//! is the HttpOnly `gb-signup-resume` cookie whose SHA-256 hash is stored on the
//! attempt; the raw token never appears in a body or URL.

use super::*;
use super::login::signup_resume_cookie;
use crate::resume::{
    build_public_status, cookie_value, hash_resume_token, poll_budget, resend_decision,
    save_attempt, request_verification_email, advance_verified_attempt,
    delete_directory_identity, effective_status, load_attempt_by_resume_hash,
    release_reservation, SignupStatus, VerificationState, RESEND_WINDOW_SECONDS,
    SIGNUP_RESUME_COOKIE,
};
use axum::http::{header, HeaderValue};
use chrono::Utc;
use serde_json::{json, Value};

pub(crate) fn json_response(
    status: StatusCode,
    body: Value,
    cookies: Vec<HeaderValue>,
) -> Response {
    let mut response = (status, Json(body)).into_response();
    for cookie in cookies {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    response
}

pub(crate) fn resume_token_from_headers(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        if let Ok(raw) = value.to_str() {
            if let Some(token) = cookie_value(raw, SIGNUP_RESUME_COOKIE) {
                return Some(token);
            }
        }
    }
    None
}

pub(crate) fn resume_cookie_header(
    token: &str,
    max_age_secs: i64,
    headers: &HeaderMap,
) -> Option<HeaderValue> {
    let host = botsecurity_auth::sso_cookie::request_host(headers);
    signup_resume_cookie(token, max_age_secs.max(1) as u64, host.as_deref())
}

fn unauthorized() -> (StatusCode, String) {
    (
        StatusCode::UNAUTHORIZED,
        json!({"error": "signup_session_required", "message": "Signup session required"}).to_string(),
    )
}

fn internal_error(context: &str, error: String) -> (StatusCode, String) {
    tracing::error!("{context}: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({"error": "signup_unavailable", "message": "Please try again in a moment."}).to_string(),
    )
}

fn authorized_attempt(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
) -> Result<(crate::resume::AttemptRow, String), (StatusCode, String)> {
    let token = resume_token_from_headers(headers).ok_or_else(unauthorized)?;
    let hash = hash_resume_token(&token);
    let attempt = load_attempt_by_resume_hash(conn, &hash)
        .map_err(|e| internal_error("signup session lookup", e))?
        .ok_or_else(unauthorized)?;
    Ok((attempt, token))
}

pub(crate) fn public_response_body(
    attempt: &crate::resume::AttemptRow,
    now: chrono::DateTime<Utc>,
) -> Value {
    let public = build_public_status(&attempt.snapshot(), now);
    let mut body = match serde_json::to_value(&public) {
        Ok(Value::Object(map)) => Value::Object(map),
        _ => json!({}),
    };
    if let Some(map) = body.as_object_mut() {
        map.insert("status".to_string(), json!("ok"));
    }
    body
}

pub(crate) fn signup_response_body(
    attempt: &crate::resume::AttemptRow,
    now: chrono::DateTime<Utc>,
) -> Value {
    let mut body = public_response_body(attempt, now);
    if let Some(map) = body.as_object_mut() {
        map.insert(
            "account".to_string(),
            json!({"email": &attempt.email, "name": &attempt.display_name}),
        );
        if let Some(org_id) = attempt.org_id {
            map.insert("org_id".to_string(), json!(org_id));
        }
        if let Some(branch_id) = attempt.branch_id {
            map.insert("branch_id".to_string(), json!(branch_id));
        }
        if let Some(bot_id) = attempt.bot_id {
            map.insert("bot_id".to_string(), json!(bot_id));
        }
        if let Some(contact_id) = attempt.contact_id {
            map.insert("contact_id".to_string(), json!(contact_id));
        }
        if let Some(subscription_id) = attempt.subscription_id {
            map.insert("subscription_id".to_string(), json!(subscription_id));
        }
        if let Some(bucket) = &attempt.bucket {
            map.insert("bucket".to_string(), json!(bucket));
        }
        if let Some(provider_id) = attempt.provider_id {
            map.insert("provider_id".to_string(), json!(provider_id));
        }
        if let Some(provider_slug) = &attempt.provider_slug {
            map.insert("provider_slug".to_string(), json!(provider_slug));
        }
        if let Some(customer_account_id) = attempt.customer_account_id {
            map.insert("customer_account_id".to_string(), json!(customer_account_id));
        }
    }
    body
}

pub(crate) fn error_response_with_public(
    attempt: &crate::resume::AttemptRow,
    now: chrono::DateTime<Utc>,
    status: StatusCode,
    code: &str,
    message: &str,
    retryable: bool,
    cookies: Vec<HeaderValue>,
) -> Response {
    let mut body = public_response_body(attempt, now);
    if let Some(map) = body.as_object_mut() {
        map.insert("status".to_string(), json!("error"));
        map.insert("error".to_string(), json!(code));
        map.insert("message".to_string(), json!(message));
        map.insert("retryable".to_string(), json!(retryable));
    }
    json_response(status, body, cookies)
}

/// Mints a session only for a verified, fully provisioned first bot. The
/// caller decides whether the token goes in the HttpOnly cookie (platform
/// hosts) or the legacy body fallback (hosts outside the cookie domain).
pub(crate) async fn mint_ready_session_token(
    service: &Arc<SaasService>,
    conn: &mut diesel::PgConnection,
    attempt: &crate::resume::AttemptRow,
) -> Result<Option<String>, String> {
    if attempt.parsed_status() != SignupStatus::Ready
        || attempt.parsed_verification() != VerificationState::Verified
        || !attempt.first_bot_ready
    {
        return Ok(None);
    }
    let (Some(org_id), Some(branch_id), Some(bot_id)) =
        (attempt.org_id, attempt.branch_id, attempt.bot_id)
    else {
        return Ok(None);
    };
    let bucket = attempt
        .bucket
        .clone()
        .unwrap_or_else(|| format!("{}.gborg", attempt.bot_slug));
    let header = base64_url_encode(b"{\"alg\":\"HS256\",\"typ\":\"JWT\"}");
    let exp = (Utc::now() + chrono::Duration::hours(24)).timestamp();
    let jti = botsecurity_auth::jwt::revocation::generate_jti();
    let claims = serde_json::json!({
        "sub": bot_id.to_string(),
        "email": &attempt.email,
        "org_id": org_id.to_string(),
        "branch_id": branch_id.to_string(),
        "bot_id": bot_id.to_string(),
        "bucket": &bucket,
        "exp": exp,
        "jti": jti,
    });
    let payload = base64_url_encode(claims.to_string().as_bytes());
    let signed = jwt_sign(&header, &payload, service.config.jwt_secret.as_bytes())?;
    use botcoredirectory::auth_routes::{persist_session, SessionUserData, SESSION_CACHE};
    let session_user = SessionUserData {
        user_id: bot_id.to_string(),
        email: attempt.email.clone(),
        username: attempt.bot_name.clone(),
        first_name: Some(attempt.display_name.clone()),
        last_name: None,
        display_name: Some(attempt.display_name.clone()),
        organization_id: Some(org_id.to_string()),
        roles: resolve_rbac_roles(conn, &bot_id.to_string()),
        bucket: Some(bucket),
        created_at: Utc::now().timestamp(),
    };
    SESSION_CACHE.write().await.insert(signed.clone(), session_user.clone());
    persist_session(&signed, &session_user);
    Ok(Some(signed))
}

pub(crate) async fn handle_signup_status(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| internal_error("signup status pool", format!("DB pool: {e}")))?;
    let (mut attempt, _) = authorized_attempt(&mut conn, &headers)?;
    let now = Utc::now();
    let current = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if current == SignupStatus::Expired && attempt.parsed_status() != SignupStatus::Expired {
        attempt.status = SignupStatus::Expired.as_str().to_string();
        attempt.updated_at = now;
        save_attempt(&mut conn, &attempt)
            .map_err(|e| internal_error("signup expiry save", e))?;
        release_reservation(&mut conn, attempt.id, now)
            .map_err(|e| internal_error("signup reservation release", e))?;
    }
    if !current.is_terminal() && poll_budget(attempt.refresh_count).allowed {
        attempt.refresh_count += 1;
        attempt.updated_at = now;
        save_attempt(&mut conn, &attempt)
            .map_err(|e| internal_error("signup poll save", e))?;
    }
    Ok(json_response(
        StatusCode::OK,
        public_response_body(&attempt, Utc::now()),
        Vec::new(),
    ))
}

pub(crate) async fn handle_signup_retry(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    body: &SignupBody,
) -> Result<Response, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| internal_error("signup retry pool", format!("DB pool: {e}")))?;
    let (mut attempt, _) = authorized_attempt(&mut conn, &headers)?;
    let now = Utc::now();
    let current = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if current == SignupStatus::Expired && attempt.parsed_status() != SignupStatus::Expired {
        attempt.status = SignupStatus::Expired.as_str().to_string();
        attempt.updated_at = now;
        save_attempt(&mut conn, &attempt)
            .map_err(|e| internal_error("signup expiry save", e))?;
        release_reservation(&mut conn, attempt.id, now)
            .map_err(|e| internal_error("signup reservation release", e))?;
    }
    if matches!(
        attempt.parsed_status(),
        SignupStatus::Ready | SignupStatus::QuoteRequested | SignupStatus::Cancelled | SignupStatus::Expired
    ) {
        return Ok(json_response(
            StatusCode::OK,
            public_response_body(&attempt, Utc::now()),
            Vec::new(),
        ));
    }
    if attempt.parsed_verification() != VerificationState::Verified {
        return Ok(error_response_with_public(
            &attempt,
            now,
            StatusCode::CONFLICT,
            "verification_required",
            "Verify your email and sign in to continue setup.",
            false,
            Vec::new(),
        ));
    }
    if attempt.parsed_status() == SignupStatus::NeedsTemplateChoice
        && body.use_default_template != Some(true)
    {
        return Ok(json_response(
            StatusCode::OK,
            public_response_body(&attempt, Utc::now()),
            Vec::new(),
        ));
    }
    attempt.retry_count += 1;
    attempt.updated_at = now;
    save_attempt(&mut conn, &attempt).map_err(|e| internal_error("signup retry save", e))?;
    advance_verified_attempt(
        &service,
        &mut conn,
        &mut attempt,
        body.use_default_template == Some(true),
    )
    .map_err(|e| internal_error("signup retry advance", e))?;
    Ok(json_response(
        StatusCode::OK,
        public_response_body(&attempt, Utc::now()),
        Vec::new(),
    ))
}

pub(crate) async fn handle_signup_resend(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| internal_error("signup resend pool", format!("DB pool: {e}")))?;
    let (mut attempt, _) = authorized_attempt(&mut conn, &headers)?;
    let now = Utc::now();
    let current = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if current != SignupStatus::AwaitingVerification
        || attempt.parsed_verification() == VerificationState::Verified
    {
        let mut body = public_response_body(&attempt, now);
        if let Some(map) = body.as_object_mut() {
            map.insert("resent".to_string(), json!(false));
        }
        return Ok(json_response(StatusCode::OK, body, Vec::new()));
    }
    let decision = resend_decision(
        now,
        attempt.last_notification_at,
        attempt.resend_window_started_at,
        attempt.resend_count_in_window,
    );
    let retry_after = match decision {
        crate::resume::ResendDecision::Allowed => None,
        crate::resume::ResendDecision::Cooldown { retry_after_seconds }
        | crate::resume::ResendDecision::WindowExhausted { retry_after_seconds } => {
            Some(retry_after_seconds)
        }
    };
    if let Some(seconds) = retry_after {
        let mut body = public_response_body(&attempt, now);
        if let Some(map) = body.as_object_mut() {
            map.insert("status".to_string(), json!("error"));
            map.insert("error".to_string(), json!("resend_rate_limited"));
            map.insert(
                "message".to_string(),
                json!("Please wait before requesting another verification email."),
            );
            map.insert("retry_after_seconds".to_string(), json!(seconds));
        }
        let mut response = json_response(StatusCode::TOO_MANY_REQUESTS, body, Vec::new());
        if let Ok(value) = HeaderValue::from_str(&seconds.max(1).to_string()) {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        return Ok(response);
    }
    if !request_verification_email(&service, &attempt).await {
        return Ok(error_response_with_public(
            &attempt,
            now,
            StatusCode::BAD_GATEWAY,
            "verification_delivery_unavailable",
            "The verification email could not be sent. Please try again.",
            true,
            Vec::new(),
        ));
    }
    let window_open = attempt
        .resend_window_started_at
        .is_some_and(|start| (now - start).num_seconds() < RESEND_WINDOW_SECONDS);
    if window_open {
        attempt.resend_count_in_window += 1;
    } else {
        attempt.resend_window_started_at = Some(now);
        attempt.resend_count_in_window = 1;
    }
    attempt.notification_count += 1;
    attempt.last_notification_at = Some(now);
    attempt.updated_at = now;
    save_attempt(&mut conn, &attempt).map_err(|e| internal_error("signup resend save", e))?;
    let mut body = public_response_body(&attempt, Utc::now());
    if let Some(map) = body.as_object_mut() {
        map.insert("resent".to_string(), json!(true));
    }
    Ok(json_response(StatusCode::OK, body, Vec::new()))
}

pub(crate) async fn handle_signup_start_over(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| internal_error("signup start-over pool", format!("DB pool: {e}")))?;
    let (mut attempt, _) = authorized_attempt(&mut conn, &headers)?;
    let now = Utc::now();
    let current = effective_status(attempt.parsed_status(), attempt.completed_at, attempt.expires_at, now);
    if matches!(current, SignupStatus::Ready | SignupStatus::QuoteRequested) {
        return Ok(error_response_with_public(
            &attempt,
            now,
            StatusCode::CONFLICT,
            "signin_required",
            "Sign in to continue with this account instead of creating another organization.",
            false,
            Vec::new(),
        ));
    }
    if matches!(current, SignupStatus::Cancelled | SignupStatus::Expired) {
        return Ok(json_response(
            StatusCode::OK,
            public_response_body(&attempt, Utc::now()),
            Vec::new(),
        ));
    }
    if let Some(user_id) = attempt.directory_user_id.clone() {
        drop(conn);
        delete_directory_identity(&service, &user_id).await;
        conn = service
            .pool()
            .get()
            .map_err(|e| internal_error("signup start-over pool", format!("DB pool: {e}")))?;
    }
    attempt.status = SignupStatus::Cancelled.as_str().to_string();
    attempt.last_safe_error = None;
    attempt.completed_at = Some(now);
    attempt.updated_at = now;
    save_attempt(&mut conn, &attempt).map_err(|e| internal_error("signup cancel save", e))?;
    release_reservation(&mut conn, attempt.id, now)
        .map_err(|e| internal_error("signup reservation release", e))?;
    let mut body = public_response_body(&attempt, Utc::now());
    if let Some(map) = body.as_object_mut() {
        map.insert("cancelled".to_string(), json!(true));
    }
    Ok(json_response(StatusCode::OK, body, Vec::new()))
}
