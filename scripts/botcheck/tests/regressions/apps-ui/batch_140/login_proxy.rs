//! Port of `botui/ui/suite/tests/issue_4176_login_proxy_offline.js`.

use super::support::{
    exists, forbid_text, locale_catalog, production_source, read, require_match, require_text,
};
use regex::Regex;
use serde_json::{json, Value};

const CLOUD_HTML: &str = "botui/ui/login/index.html";
const CLOUD_AUTH: &str = "botui/ui/login/js/cloud-auth.js";
const SSO: &str = "botui/ui/login/js/sso-handoff.js";
const PROXY: &str = "botui/src/ui_server/proxy.rs";
const STATE: &str = "botui/src/shared/state.rs";
const LOGIN_RS: &str = "botui/src/ui_server/login.rs";

fn field_text(data: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = data.get(*key).and_then(Value::as_str) {
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    String::new()
}

fn regex_matches(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(rx) => rx.is_match(text),
        Err(error) => {
            assert!(false, "bad regex {pattern}: {error}");
            false
        }
    }
}

fn is_backend_unavailable(status: u16, data: Option<&Value>) -> bool {
    if status >= 500 {
        return true;
    }
    let Some(value) = data else {
        return false;
    };
    if value.as_object().is_none() {
        return false;
    }
    let code = field_text(value, &["error_code", "code", "error"]);
    if regex_matches(
        r"(?i)^(proxy_error|backend_unavailable|service_unavailable)$",
        &code,
    ) {
        return true;
    }
    let detail = field_text(value, &["detail", "message"]);
    regex_matches(
        r"(?i)proxy error|error sending request|backend[_ ]unavailable|service[_ ]unavailable",
        &detail,
    ) || regex_matches(r"(?i)\b(?:localhost|127\.0\.0\.1|\[::1\]):\d+\b", &detail)
}

fn auth_error_message(
    status: u16,
    data: Option<&Value>,
    fallback_key: &str,
    fallback_text: &str,
) -> (Option<String>, String) {
    if is_backend_unavailable(status, data) {
        let signup = fallback_key == "signup-error-failed";
        let key = if signup {
            "signup-error-service-unavailable"
        } else {
            "login-error-service-unavailable"
        };
        let text = if signup {
            "The account service is temporarily unavailable. Try again in a moment; if it persists, contact your administrator."
        } else {
            "The sign-in service is temporarily unavailable. Try again in a moment; if it persists, contact your administrator."
        };
        return (Some(key.to_string()), text.to_string());
    }
    let raw = match data {
        Some(value) if value.is_object() => field_text(value, &["detail", "message", "error"]),
        _ => String::new(),
    };
    let trimmed = raw.trim();
    if !trimmed.is_empty() {
        return (None, trimmed.to_string());
    }
    (Some(fallback_key.to_string()), fallback_text.to_string())
}

fn show_form_error(err_el_present: bool, message: &str) -> (String, String, String) {
    let text = message.to_string();
    if err_el_present {
        let display = if text.is_empty() { "none" } else { "block" };
        (display.to_string(), text, String::new())
    } else {
        ("none".to_string(), String::new(), text)
    }
}

#[test]
fn login_proxy_sources_and_catalogs_keep_same_origin_contract() {
    let html = read(CLOUD_HTML);
    let auth = read(CLOUD_AUTH);
    let proxy = read(PROXY);
    let state = read(STATE);
    let login_rs = read(LOGIN_RS);

    assert!(exists(SSO), "missing sso-handoff source");
    require_text(
        &auth,
        "const API_BASE = '/api/cloud';",
        "login API base is same-origin /api/cloud",
    );
    require_text(
        &html,
        "fetch('/api/cloud/auth/login'",
        "login page posts to same-origin /api/cloud/auth/login",
    );
    require_text(
        &auth,
        "credentials: 'same-origin'",
        "login fetch keeps the same-origin cookie",
    );
    require_text(&auth, "base + '/auth/login'", "login path derives from API base");
    forbid_text(
        &html,
        "http://localhost:4000",
        "login page has no hard-coded localhost cloud origin",
    );
    forbid_text(
        &html,
        "http://localhost:5858",
        "login page never hard-codes the loopback backend port",
    );
    forbid_text(
        &auth,
        "http://localhost:5858",
        "login frontend never hard-codes the loopback backend port",
    );
    require_text(&html, "id=\"login-error\"", "visible login error surface");
    require_text(&html, "id=\"login-live\"", "screen-reader live region");
    require_text(&html, "id=\"login-btn\"", "login submit button");
    require_text(
        &auth,
        "errEl.style.display = text ? 'block' : 'none';",
        "form errors toggle the visible box",
    );
    require_text(
        &auth,
        "if (liveEl) liveEl.textContent = errEl ? '' : text;",
        "visible error box is not duplicated in the live region",
    );
    require_text(
        &auth,
        "if (btn) btn.disabled = false;",
        "button is re-enabled after failures",
    );

    require_text(&proxy, "proxy_error", "proxy stable error code");
    require_text(&proxy, "backend_unavailable", "proxy backend-unavailable code");
    require_text(
        &proxy,
        "\"detail\": \"The service is temporarily unavailable. Try again in a moment.\"",
        "proxy returns structured friendly detail",
    );
    forbid_text(
        &proxy,
        "format!(\"Proxy error: {e}\")",
        "proxy no longer exposes the raw reqwest target as plain text",
    );
    let state_prod = production_source(&state);
    require_text(&state_prod, "127.0.0.1", "backend URL resolution targets IPv4 loopback");
    require_text(&state_prod, "localhost", "backend URL resolution canonicalizes localhost");
    let login_prod = production_source(&login_rs);
    forbid_text(
        login_prod,
        "http://localhost:4000",
        "login server does not inject localhost:4000 into deployed auth pages",
    );

    for locale in super::support::LOCALES {
        let catalog = locale_catalog(locale, "login.ftl");
        require_match(
            &catalog,
            r"(?m)^login-error-service-unavailable = .+",
            &format!("catalog {locale} localizes login-error-service-unavailable"),
        );
        require_match(
            &catalog,
            r"(?m)^signup-error-service-unavailable = .+",
            &format!("catalog {locale} localizes signup-error-service-unavailable"),
        );
    }
}

#[test]
fn login_proxy_failure_maps_to_one_localized_message() {
    let raw_proxy = "Proxy error: error sending request for url (http://localhost:5858/api/cloud/auth/login)";
    let raw_data = json!({ "detail": raw_proxy });
    let (key, message) = auth_error_message(
        502,
        Some(&raw_data),
        "login-error-failed",
        "Login failed. Check your credentials.",
    );
    assert_eq!(key.as_deref(), Some("login-error-service-unavailable"));
    let (display, err_text, live_text) = show_form_error(true, &message);
    assert_eq!(display, "block", "proxy failure is visible");
    assert!(!err_text.is_empty());
    assert!(!err_text.contains("localhost:5858"));
    assert!(!err_text.contains("Proxy error"));
    assert_eq!(
        err_text.matches("temporarily unavailable").count(),
        1,
        "proxy failure appears once in the error box: {err_text}"
    );
    assert_eq!(live_text, "", "error is not duplicated into the live region");
    assert_eq!(
        format!("{}{}", "/api/cloud", "/auth/login"),
        "/api/cloud/auth/login",
        "form posts to same-origin login path"
    );

    let structured = json!({
        "error": "proxy_error",
        "error_code": "backend_unavailable",
        "detail": "The service is temporarily unavailable. Try again in a moment."
    });
    let (key, message) = auth_error_message(
        502,
        Some(&structured),
        "login-error-failed",
        "Login failed. Check your credentials.",
    );
    assert_eq!(key.as_deref(), Some("login-error-service-unavailable"));
    assert!(!message.contains("localhost"));
    assert!(!message.contains("Proxy error"));

    let credentials = json!({ "detail": "Invalid email or password" });
    let (key, message) = auth_error_message(
        401,
        Some(&credentials),
        "login-error-failed",
        "Login failed. Check your credentials.",
    );
    assert_eq!(message, "Invalid email or password");
    assert_eq!(key, None, "credential errors are not mislabeled as outages");

    let signup_outage = auth_error_message(503, None, "signup-error-failed", "Signup failed.");
    assert_eq!(
        signup_outage.0.as_deref(),
        Some("signup-error-service-unavailable")
    );
    assert!(signup_outage.1.contains("account service is temporarily unavailable"));
}

#[test]
fn login_proxy_unavailable_detection_covers_structured_and_loopback_errors() {
    assert!(is_backend_unavailable(500, None));
    assert!(is_backend_unavailable(503, Some(&json!({}))));
    assert!(is_backend_unavailable(
        400,
        Some(&json!({ "error_code": "service_unavailable" }))
    ));
    assert!(is_backend_unavailable(
        400,
        Some(&json!({ "detail": "upstream localhost:8080 refused" }))
    ));
    assert!(!is_backend_unavailable(
        401,
        Some(&json!({ "detail": "Invalid email or password" }))
    ));
    assert!(!is_backend_unavailable(400, Some(&json!({ "error": "bad_request" }))));
}
