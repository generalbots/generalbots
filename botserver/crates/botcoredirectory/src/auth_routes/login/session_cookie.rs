//! #3622 — the login response sets the HttpOnly session cookie.
//!
//! The suite login page used to copy the JWT into `localStorage` and append it
//! as `?token=` to the navigation URL. Both surfaces are readable by scripts,
//! extensions, history and proxy logs. The login handler now emits the same
//! `gb-access-token` cookie the SSO hop uses, so the page navigates clean.

use super::*;
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::Response;

/// Successful logins set the same HttpOnly session cookie the SSO hop uses.
///
/// Hosts inside the configured platform domain get the shared scope; every
/// other host (including localhost) gets a host-only cookie that still covers
/// the suite origin.
pub(super) fn login_response_with_cookie(response: LoginResponse, headers: &HeaderMap) -> Response {
    let Some(token) = response.access_token.as_deref() else {
        return Json(response).into_response();
    };
    let max_age = response
        .expires_in
        .filter(|value| *value > 0)
        .unwrap_or(604_800);
    let mut cookie = format!(
        "{}={token}; Path=/; Max-Age={max_age}; HttpOnly; Secure; SameSite=Lax",
        botsecurity::botsecurity_auth::sso_cookie::ACCESS_TOKEN_COOKIE
    );
    if let Some(domain) = botsecurity::botsecurity_auth::sso_cookie::sso_cookie_domain_for_host(
        botsecurity::botsecurity_auth::sso_cookie::request_host(headers).as_deref(),
    ) {
        cookie.push_str(&format!("; Domain={domain}"));
    }
    match HeaderValue::from_str(&cookie) {
        Ok(value) => {
            let mut res = Json(response).into_response();
            res.headers_mut().append(header::SET_COOKIE, value);
            let host = botsecurity::botsecurity_auth::sso_cookie::request_host(headers);
            if let Some(marker) = botsecurity::botsecurity_auth::sso_cookie::ui_auth_marker_cookie(
                host.as_deref(),
                max_age.max(0) as u64,
            ) {
                res.headers_mut().append(header::SET_COOKIE, marker);
            }
            res
        }
        Err(e) => {
            log::warn!("login: refusing to set an unusable session cookie: {e}");
            Json(response).into_response()
        }
    }
}

#[cfg(test)]
mod session_cookie_tests {
    use super::*;

    fn successful_login() -> LoginResponse {
        LoginResponse {
            success: true,
            user_id: Some("user-1".to_string()),
            session_id: None,
            access_token: Some("gb_0123456789abcdef_1700000000".to_string()),
            refresh_token: None,
            expires_in: Some(604_800),
            requires_2fa: false,
            session_token: None,
            redirect: Some("/".to_string()),
            message: Some("Login successful".to_string()),
        }
    }

    fn cookie_for(host: &'static str) -> String {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-host", HeaderValue::from_static(host));
        let response = login_response_with_cookie(successful_login(), &headers);
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("login response must set the session cookie")
            .to_str()
            .expect("cookie is ascii")
            .to_string()
    }

    #[test]
    fn login_sets_an_httponly_cookie_instead_of_handing_the_jwt_to_javascript() {
        let cookie = cookie_for("localhost:3000");
        assert!(cookie.starts_with("gb-access-token=gb_0123456789abcdef_1700000000;"));
        assert!(cookie.contains("Path=/"));
        assert!(cookie.contains("Max-Age=604800"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(!cookie.contains("Domain="), "localhost must stay host-only");
    }

    #[test]
    fn platform_hosts_get_the_shared_domain_scope() {
        let cookie = cookie_for("login.generalbots.org");
        assert!(cookie.contains("Domain=.generalbots.org"));
    }
}
