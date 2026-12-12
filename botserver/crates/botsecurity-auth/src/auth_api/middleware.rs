use super::{
    auth_api_auth::authenticate_with_extracted_data,
    auth_api_utils::{authorization_scheme, ExtractedAuthData},
    config::AuthConfig,
    error::AuthError,
    types::{AuthenticatedUser, Permission, PublicPathAllowed, Role},
};
use axum::{
    body::Body,
    extract::{ConnectInfo, Path, State},
    http::{header, Request},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tracing::{debug, info};
use uuid::Uuid;

use crate::auth_provider::AuthProviderRegistry;

/// Sliding-window budget for requests that arrive with no credential.
///
/// A stale browser can poll in a loop; each request is cheap now but still
/// needs a bounded answer. One client gets this many credential-less requests
/// per window before the gate returns 429 instead of another 401 (#3335).
const FAILURE_WINDOW: Duration = Duration::from_secs(60);
const MAX_FAILURES_PER_WINDOW: u32 = 30;

struct FailureBudget {
    window_started: Instant,
    per_client: HashMap<String, u32>,
}

impl FailureBudget {
    fn new() -> Self {
        Self {
            window_started: Instant::now(),
            per_client: HashMap::new(),
        }
    }
}

impl Default for FailureBudget {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct AuthMiddlewareState {
    pub config: Arc<AuthConfig>,
    pub provider_registry: Arc<AuthProviderRegistry>,
    failures: Arc<Mutex<FailureBudget>>,
}

impl AuthMiddlewareState {
    pub fn new(config: Arc<AuthConfig>, provider_registry: Arc<AuthProviderRegistry>) -> Self {
        Self {
            config,
            provider_registry,
            failures: Arc::new(Mutex::new(FailureBudget::default())),
        }
    }

    /// Records one credential-less request and reports whether the client is
    /// over its budget for the current window.
    fn over_failure_budget(&self, request: &Request<Body>) -> bool {
        let client = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(addr)| addr.ip().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let mut budget = match self.failures.lock() {
            Ok(budget) => budget,
            Err(poisoned) => poisoned.into_inner(),
        };
        if budget.window_started.elapsed() >= FAILURE_WINDOW {
            budget.window_started = Instant::now();
            budget.per_client.clear();
        }
        let count = budget.per_client.entry(client).or_insert(0);
        *count = count.saturating_add(1);
        *count > MAX_FAILURES_PER_WINDOW
    }
}

/// Log-safe view of a caller-supplied Authorization header. Never log the raw
/// value: even a truncated prefix leaks a usable share of the token; use a fixed
/// marker plus a non-reversible fingerprint instead of any secret material.
fn redact_auth_header(header: Option<&str>) -> String {
    let Some(header) = header else {
        return "<absent>".to_string();
    };
    let mut hasher = DefaultHasher::new();
    header.hash(&mut hasher);
    format!("<redacted> fp={:016x}", hasher.finish())
}

/// The suite API's one authentication gate.
///
/// # Identity rule (#3313)
///
/// `Authorization: Bearer <token>` is **canonical**; the `gb-access-token`
/// cookie is the documented fallback, resolved here and nowhere else, so no
/// handler can accept a different set of credentials than this gate. The full
/// precedence (`header` → `?token=` → cookie → legacy `session_id`) and the
/// reasons live in `auth_api_utils::extraction`, and the precedence itself in
/// `ExtractedAuthData::credentials_in_order`.
///
/// Why the header is canonical: it is the only shape a native client, a
/// service-to-service call, `curl` or a proxy can produce, it never rides on
/// ambient browser state (so a cross-site request cannot borrow it), and the
/// provider chain is header-shaped end to end. The cookie is still accepted
/// because the SSO hop sets it `HttpOnly`: the page cannot read it, so a
/// cookie-only browser session must be honoured by the server or it looks
/// signed in on public routes and 401 on everything else.
pub async fn auth_middleware_with_providers(
    mut request: Request<Body>,
    next: Next,
    state: AuthMiddlewareState,
) -> Response {
    let path = request.uri().path().to_string();
    let method = request.method().clone();

    debug!("Processing {} {}", method, path);

    if state.config.is_public_route(&method, &path) {
        debug!("Path is public/anonymous, skipping auth: {}", path);
        // Public/anonymous paths must still resolve a supplied Bearer token
        // so handlers (e.g. the bot access check) can tell real users apart
        // from anonymous callers. Fall back to the profile's anonymous/local
        // identity when the token is absent or invalid; never reject on a bad
        // token here.
        let extracted = ExtractedAuthData::from_request(&request, &state.config);
        let user = match authenticate_with_extracted_data(
            extracted,
            &state.config,
            &state.provider_registry,
        )
        .await
        {
            Ok(user) => user,
            Err(e) => {
                debug!(
                    "Public path token resolution failed, using fallback identity: {:?}",
                    e
                );
                fallback_user(&state.config)
            }
        };
        request.extensions_mut().insert(user);
        request.extensions_mut().insert(PublicPathAllowed);
        let response = next.run(request).await;
        debug!("Public path response status: {}", response.status());
        return response;
    }

    if let Some(expected) = state.config.internal_token.as_deref() {
        let supplied = request
            .headers()
            .get(&state.config.internal_token_header)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !supplied.is_empty() && botsecurity_core::constant_time::eq_str(supplied, expected) {
            debug!("Internal token accepted for {} {}", method, path);
            request
                .extensions_mut()
                .insert(AuthenticatedUser::service("internal"));
            request.extensions_mut().insert(PublicPathAllowed);
            let response = next.run(request).await;
            debug!("Internal path response status: {}", response.status());
            return response;
        }
    }

    // Only presence and scheme are logged: no part of the credential itself.
    let auth_header = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());

    // Never log the raw header or any part of the bearer token. Log only a fixed
    // marker plus a non-reversible fingerprint (see `redact_auth_header`).
    debug!("Authorization header: {}", redact_auth_header(auth_header));

    let extracted = ExtractedAuthData::from_request(&request, &state.config);
    if !extracted.has_credential() {
        if state.over_failure_budget(&request) {
            return (
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, "60")],
                "Too many unauthenticated requests; sign in again.",
            )
                .into_response();
        }
        // Nothing to verify: skip the provider chain and any tenant/branch
        // lookup. A stale browser with a missing cookie must not cost a DB
        // round trip on every poll (#3335).
        if anonymous_warn_due() {
            info!(
                "Rejecting {} {} without a credential (one log line per minute)",
                method, path
            );
        }
        return AuthError::MissingToken.into_response();
    }
    let user =
        authenticate_with_extracted_data(extracted, &state.config, &state.provider_registry).await;

    match user {
        Ok(authenticated_user) => {
            debug!(
                "Success: user={} roles={:?}",
                authenticated_user.username, authenticated_user.roles
            );
            request.extensions_mut().insert(authenticated_user);
            next.run(request).await
        }
        Err(e) => {
            if !state.config.require_auth {
                debug!(
                    "Failed but not required, using local desktop identity: {:?}",
                    e
                );
                request
                    .extensions_mut()
                    .insert(AuthenticatedUser::desktop_local());
                return next.run(request).await;
            }
            debug!("Failed: {:?}", e);
            e.into_response()
        }
    }
}

/// Principal used when a request carries no valid credential.
///
/// Normal deployments require auth, so the fallback stays anonymous (and RBAC
/// normally rejects it). A single-user desktop install sets
/// `require_auth=false`; there the local OS user owns the instance, so
/// handlers receive an explicit local identity instead of an anonymous one.
/// Logs the anonymous-401 path at most once per minute so a stale browser
/// polling in a loop cannot flood the journal.
fn anonymous_warn_due() -> bool {
    static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let last = LAST.get_or_init(|| Mutex::new(None));
    let mut guard = match last.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let now = Instant::now();
    match *guard {
        Some(previous) if now.duration_since(previous) < Duration::from_secs(60) => false,
        _ => {
            *guard = Some(now);
            true
        }
    }
}

fn fallback_user(config: &AuthConfig) -> AuthenticatedUser {
    if config.require_auth {
        AuthenticatedUser::anonymous()
    } else {
        AuthenticatedUser::desktop_local()
    }
}

pub async fn auth_middleware(
    State(config): State<std::sync::Arc<AuthConfig>>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let path = request.uri().path().to_string();
    let method = request.method().clone();

    if config.is_public_route(&method, &path) {
        request.extensions_mut().insert(fallback_user(&config));
        return Ok(next.run(request).await);
    }

    match super::auth_api_utils::extract_user_from_request(&request, &config) {
        Ok(user) => {
            request.extensions_mut().insert(user);
            Ok(next.run(request).await)
        }
        Err(e) => {
            if !config.require_auth {
                request
                    .extensions_mut()
                    .insert(AuthenticatedUser::desktop_local());
                return Ok(next.run(request).await);
            }
            Err(e)
        }
    }
}

pub async fn require_auth_middleware(
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.is_authenticated() {
        return Err(AuthError::MissingToken);
    }

    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}

pub fn require_permission(
    permission: Permission,
) -> impl Fn(Request<Body>) -> Result<Request<Body>, AuthError> + Clone {
    move |request: Request<Body>| {
        let user = request
            .extensions()
            .get::<AuthenticatedUser>()
            .cloned()
            .unwrap_or_else(AuthenticatedUser::anonymous);

        if !user.has_permission(&permission) {
            return Err(AuthError::InsufficientPermissions);
        }

        Ok(request)
    }
}

pub fn require_role(
    role: Role,
) -> impl Fn(Request<Body>) -> Result<Request<Body>, AuthError> + Clone {
    move |request: Request<Body>| {
        let user = request
            .extensions()
            .get::<AuthenticatedUser>()
            .cloned()
            .unwrap_or_else(AuthenticatedUser::anonymous);

        if !user.has_role(&role) {
            return Err(AuthError::InsufficientPermissions);
        }

        Ok(request)
    }
}

pub fn require_admin() -> impl Fn(Request<Body>) -> Result<Request<Body>, AuthError> + Clone {
    move |request: Request<Body>| {
        let user = request
            .extensions()
            .get::<AuthenticatedUser>()
            .cloned()
            .unwrap_or_else(AuthenticatedUser::anonymous);

        if !user.is_admin() {
            return Err(AuthError::InsufficientPermissions);
        }

        Ok(request)
    }
}

pub fn require_bot_access(
    bot_id: Uuid,
) -> impl Fn(Request<Body>) -> Result<Request<Body>, AuthError> + Clone {
    move |request: Request<Body>| {
        let user = request
            .extensions()
            .get::<AuthenticatedUser>()
            .cloned()
            .unwrap_or_else(AuthenticatedUser::anonymous);

        if !user.can_access_bot(&bot_id) {
            return Err(AuthError::BotAccessDenied);
        }

        Ok(request)
    }
}

pub fn require_bot_permission(
    bot_id: Uuid,
    permission: Permission,
) -> impl Fn(Request<Body>) -> Result<Request<Body>, AuthError> + Clone {
    move |request: Request<Body>| {
        let user = request
            .extensions()
            .get::<AuthenticatedUser>()
            .cloned()
            .unwrap_or_else(AuthenticatedUser::anonymous);

        if !user.has_bot_permission(&bot_id, &permission) {
            return Err(AuthError::InsufficientPermissions);
        }

        Ok(request)
    }
}

pub async fn require_permission_middleware(
    permission: Permission,
    request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.has_permission(&permission) {
        return Err(AuthError::InsufficientPermissions);
    }

    Ok(next.run(request).await)
}

pub async fn require_role_middleware(
    role: Role,
    request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.has_role(&role) {
        return Err(AuthError::InsufficientPermissions);
    }

    Ok(next.run(request).await)
}

pub async fn admin_only_middleware(
    request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.is_admin() {
        return Err(AuthError::InsufficientPermissions);
    }

    Ok(next.run(request).await)
}

pub async fn bot_scope_middleware(
    Path(bot_id): Path<Uuid>,
    mut request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.can_access_bot(&bot_id) {
        return Err(AuthError::BotAccessDenied);
    }

    let user = user.with_current_bot(bot_id);
    request.extensions_mut().insert(user);

    Ok(next.run(request).await)
}

pub async fn bot_owner_middleware(
    Path(bot_id): Path<Uuid>,
    request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.can_manage_bot(&bot_id) {
        return Err(AuthError::InsufficientPermissions);
    }

    Ok(next.run(request).await)
}

pub async fn bot_operator_middleware(
    Path(bot_id): Path<Uuid>,
    request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let user = request
        .extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .unwrap_or_else(AuthenticatedUser::anonymous);

    if !user.can_operate_bot(&bot_id) {
        return Err(AuthError::InsufficientPermissions);
    }

    Ok(next.run(request).await)
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod middleware_tests;
