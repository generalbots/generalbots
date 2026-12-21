//! Domain-scoped `gb-access-token` cookie for a successful cloud login.
//!
//! # Why the login response sets the suite cookie
//!
//! `/api/auth/suite-sso` already sets `gb-access-token` `HttpOnly`, but without
//! a `Domain`, so the cookie is host-only: signing in at `login.generalbots.org`
//! left `pragmatismo.generalbots.org` anonymous and the frontend had to carry
//! the JWT in the URL. A successful login therefore also sets the same cookie
//! scoped to the configured platform domain, so every sibling host is
//! authenticated by the cookie alone and no token ever needs to travel in a
//! URL.
//!
//! # Trust rule
//!
//! The `Domain` value is never derived from the request: it is the configured
//! parent (`GB_SSO_COOKIE_DOMAIN`, default `generalbots.org`) and is only used
//! when the request host is that parent or a true subdomain of it, checked with
//! a strict label-boundary suffix match. `evilgeneralbots.org` and
//! `generalbots.org.evil.example` therefore stay host-only, and a host outside
//! the platform gets the previous host-only behaviour.
//!
//! The request host arrives as `x-forwarded-host`: botui proxies `/api/*` to
//! botserver and replaces the `Host` header with the backend address, keeping
//! the browser's value in `x-forwarded-host` (`ui_server/proxy.rs`). `Host` is
//! the fallback for direct (non-proxied) deployments.

use axum::{
    http::{header, HeaderMap, HeaderValue},
    response::{IntoResponse, Response},
    Json,
};
use botsecurity_auth::sso_cookie::{request_host, sso_cookie_domain_for_host};

use crate::resume::model::{SIGNUP_RESUME_COOKIE, SIGNUP_RESUME_PATH};

/// Name of the credential cookie shared by every host under the platform domain.
const SSO_COOKIE_NAME: &str = botsecurity_auth::sso_cookie::ACCESS_TOKEN_COOKIE;
/// The login JWT lives for seven days; the cookie must not outlive it.
pub(super) const LOGIN_TOKEN_TTL_SECS: u64 = 86400 * 7;

/// Build the `Set-Cookie` value for a successful login.
///
/// The cookie is always `HttpOnly`/`Secure`/`SameSite=Lax`; `Domain` is added
/// only for a verified host under the configured parent, so a foreign host
/// keeps a host-only cookie instead of broadcasting it domain-wide. The scope
/// rule lives in `botsecurity_auth::sso_cookie` so login and logout cannot
/// disagree about which cookie they mean.
fn login_session_cookie(token: &str, host: Option<&str>) -> Option<HeaderValue> {
    let mut value = format!(
        "{SSO_COOKIE_NAME}={token}; Path=/; Max-Age={LOGIN_TOKEN_TTL_SECS}; HttpOnly; Secure; SameSite=Lax"
    );
    if let Some(domain) = sso_cookie_domain_for_host(host) {
        value.push_str(&format!("; Domain={domain}"));
    }
    HeaderValue::from_str(&value).ok()
}

/// Session cookie header for callers that mint a verified signup session.
pub(crate) fn session_cookie_header(token: &str, host: Option<&str>) -> Option<HeaderValue> {
    login_session_cookie(token, host)
}

/// On a cookie-domain host the HttpOnly cookie is the only credential; the
/// token is echoed in the body only for hosts outside the platform domain.
pub(crate) fn body_token_allowed(host: Option<&str>) -> bool {
    sso_cookie_domain_for_host(host).is_none()
}

/// Browser-bound signup resume token cookie. Only its SHA-256 hash is stored
/// server-side; the raw token never appears in response bodies, redirects or
/// browser storage.
pub(crate) fn signup_resume_cookie(
    token: &str,
    max_age_secs: u64,
    host: Option<&str>,
) -> Option<HeaderValue> {
    let mut value = format!(
        "{SIGNUP_RESUME_COOKIE}={token}; Path={SIGNUP_RESUME_PATH}; Max-Age={max_age_secs}; HttpOnly; Secure; SameSite=Lax"
    );
    if let Some(domain) = sso_cookie_domain_for_host(host) {
        value.push_str(&format!("; Domain={domain}"));
    }
    HeaderValue::from_str(&value).ok()
}

pub(super) struct LoginSignupAttachment<'a> {
    pub status: &'a serde_json::Value,
    pub resume_token: Option<&'a str>,
    pub resume_ttl_secs: u64,
    pub pending: bool,
}

/// Successful login response: the session token, the profile and the caller's
/// workspace landing URL, plus the domain-scoped session cookie.
#[cfg(test)]
pub(super) fn login_success_response(
    token: &str,
    host: Option<&str>,
    claim_email: &str,
    user_name: &str,
    is_new: bool,
    workspace_url: Option<&str>,
) -> Response {
    login_success_response_with_signup(
        token,
        host,
        claim_email,
        user_name,
        is_new,
        workspace_url,
        None,
    )
}

pub(super) fn login_success_response_with_signup(
    token: &str,
    host: Option<&str>,
    claim_email: &str,
    user_name: &str,
    is_new: bool,
    workspace_url: Option<&str>,
    signup: Option<LoginSignupAttachment<'_>>,
) -> Response {
    let cookie_scoped = sso_cookie_domain_for_host(host).is_some();
    let pending = signup.as_ref().is_some_and(|attachment| attachment.pending);
    let mut body = serde_json::json!({
        "status": "ok",
        "email": claim_email,
        "name": user_name,
        "is_new": is_new,
        "workspace_url": workspace_url,
    });
    if let Some(attachment) = &signup {
        body["signup"] = attachment.status.clone();
        body["setup_pending"] = serde_json::Value::Bool(attachment.pending);
    }
    if pending {
        body["workspace_url"] = serde_json::Value::Null;
    }
    // The body is JavaScript-readable. On a cookie-domain host the HttpOnly
    // `Set-Cookie` is the credential; echoing the same JWT here would hand a
    // copy back to the page and defeat the cookie-only contract. Hosts outside
    // the domain keep the token for the legacy fragment hand-off.
    if !cookie_scoped {
        body["token"] = serde_json::Value::String(token.to_string());
    }
    let mut response = Json(body).into_response();
    if let Some(cookie) = login_session_cookie(token, host) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    if let Some(marker) = botsecurity_auth::sso_cookie::ui_auth_marker_cookie(
        host,
        LOGIN_TOKEN_TTL_SECS,
    ) {
        response.headers_mut().append(header::SET_COOKIE, marker);
    }
    if let Some(attachment) = &signup {
        if let Some(raw_token) = attachment.resume_token {
            if let Some(cookie) = signup_resume_cookie(
                raw_token,
                attachment.resume_ttl_secs,
                host,
            ) {
                response.headers_mut().append(header::SET_COOKIE, cookie);
            }
        }
    }
    response
}

/// Reconciles a verified login with the same signup attempt and logs only a
/// safe warning on failure; login itself must still succeed.
pub(super) fn reconcile_login_signup(
    conn: &mut diesel::PgConnection,
    service: &std::sync::Arc<crate::SaasService>,
    email: &str,
    directory_user_id: Option<&str>,
) -> Option<crate::resume::LoginResume> {
    match crate::resume::reconcile_login_attempt(conn, service, email, directory_user_id) {
        Ok(resume) => resume,
        Err(error) => {
            tracing::warn!("signup resume reconciliation failed: {error}");
            None
        }
    }
}

/// Login response for a caller that may also have a resumable signup attempt.
pub(super) fn login_success_response_for_resume(
    token: &str,
    host: Option<&str>,
    claim_email: &str,
    user_name: &str,
    is_new: bool,
    workspace_url: Option<&str>,
    resume: Option<&crate::resume::LoginResume>,
) -> Response {
    let signup_value = resume.and_then(|item| serde_json::to_value(&item.public).ok());
    let attachment = match (signup_value.as_ref(), resume) {
        (Some(value), Some(item)) => Some(LoginSignupAttachment {
            status: value,
            resume_token: Some(item.resume_token.as_str()),
            resume_ttl_secs: item.resume_ttl_seconds.max(1) as u64,
            pending: item.pending,
        }),
        _ => None,
    };
    login_success_response_with_signup(
        token,
        host,
        claim_email,
        user_name,
        is_new,
        workspace_url,
        attachment,
    )
}

/// Finalizes a verified login with optional signup resume reconciliation.
pub(super) fn complete_login_response(
    token: &str,
    headers: &HeaderMap,
    service: &std::sync::Arc<crate::SaasService>,
    conn: &mut diesel::PgConnection,
    login_email: &str,
    directory_user_id: Option<&str>,
    full_email_verified: bool,
    claim_email: &str,
    user_name: &str,
    is_new: bool,
    branch_scope: Option<uuid::Uuid>,
) -> Response {
    let login_resume = if full_email_verified {
        reconcile_login_signup(conn, service, login_email, directory_user_id)
    } else {
        None
    };
    let signup_pending = login_resume.as_ref().is_some_and(|resume| resume.pending);
    let workspace_url = crate::api::landing_url_for_signup(
        branch_scope.and_then(|branch| crate::api::workspace_url_for_branch(conn, branch)),
        signup_pending,
    );
    login_success_response_for_resume(
        token,
        scoping_host(headers).as_deref(),
        claim_email,
        user_name,
        is_new,
        workspace_url.as_deref(),
        login_resume.as_ref(),
    )
}

/// The request host used for cookie scoping, if the request carries one.
pub(super) fn scoping_host(headers: &HeaderMap) -> Option<String> {
    request_host(headers)
}

#[cfg(test)]
mod sso_cookie_tests {
    use super::*;

    #[test]
    fn cookie_is_httponly_secure_and_domain_scoped() {
        let cookie = login_session_cookie("TOKEN", Some("login.generalbots.org"))
            .expect("cookie value")
            .to_str()
            .expect("ascii")
            .to_string();
        assert!(cookie.starts_with("gb-access-token=TOKEN; Path=/;"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Domain=.generalbots.org"));
        assert!(cookie.contains("Max-Age=604800"));

        let host_only = login_session_cookie("TOKEN", Some("localhost:5000"))
            .expect("cookie value")
            .to_str()
            .expect("ascii")
            .to_string();
        assert!(!host_only.contains("Domain="), "{host_only}");
    }

    #[test]
    fn scoping_host_reads_the_browser_facing_name() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-host",
            HeaderValue::from_static("pragmatismo.generalbots.org, proxy.internal"),
        );
        assert_eq!(
            scoping_host(&headers).as_deref(),
            Some("pragmatismo.generalbots.org")
        );
    }

    #[tokio::test]
    async fn cookie_scoped_login_does_not_echo_the_token_to_javascript() {
        let response = login_success_response(
            "TOKEN",
            Some("login.generalbots.org"),
            "person@example.test",
            "Person",
            false,
            Some("https://pragmatismo.generalbots.org"),
        );
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("response body");
        let text = String::from_utf8(body.to_vec()).expect("utf8");
        assert!(!text.contains("TOKEN"), "{text}");
        assert!(text.contains("workspace_url"), "{text}");
    }

    #[tokio::test]
    async fn host_outside_the_cookie_domain_keeps_the_token_fallback() {
        let response = login_success_response(
            "TOKEN",
            Some("localhost"),
            "person@example.test",
            "Person",
            false,
            None,
        );
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("response body");
        let text = String::from_utf8(body.to_vec()).expect("utf8");
        assert!(text.contains("\"token\":\"TOKEN\""), "{text}");
    }

    #[test]
    fn signup_resume_cookie_is_httponly_path_scoped_and_never_in_a_body() {
        let cookie = super::signup_resume_cookie("RESUME", 3600, Some("login.generalbots.org"))
            .expect("cookie value")
            .to_str()
            .expect("ascii")
            .to_string();
        assert!(cookie.starts_with("gb-signup-resume=RESUME; Path=/api/cloud/auth/signup;"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Domain=.generalbots.org"));
        assert!(cookie.contains("Max-Age=3600"));
    }

    #[tokio::test]
    async fn pending_login_sets_resume_cookie_and_withholds_workspace_redirect() {
        let status = serde_json::json!({
            "state": "verified_setup_pending",
            "setup_pending": true,
        });
        let response = login_success_response_with_signup(
            "TOKEN",
            Some("login.generalbots.org"),
            "person@example.test",
            "Person",
            false,
            Some("https://pragmatismo.generalbots.org"),
            Some(LoginSignupAttachment {
                status: &status,
                resume_token: Some("RESUME_TOKEN"),
                resume_ttl_secs: 3600,
                pending: true,
            }),
        );
        let cookies: Vec<String> = response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|value| value.to_str().ok().map(str::to_string))
            .collect();
        assert!(cookies.iter().any(|c| c.contains("gb-signup-resume=RESUME_TOKEN")));
        assert!(cookies.iter().any(|c| c.contains("gb-access-token=TOKEN")));
        let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("response body");
        let text = String::from_utf8(body.to_vec()).expect("utf8");
        assert!(!text.contains("TOKEN"), "{text}");
        assert!(!text.contains("RESUME_TOKEN"), "{text}");
        assert!(text.contains("\"setup_pending\":true"), "{text}");
        assert!(text.contains("\"workspace_url\":null"), "{text}");
    }
}
