use axum::{
    http::{StatusCode, Uri},
    response::{IntoResponse, Redirect, Response},
};

use crate::ui_server::constants::get_ui_root;
#[cfg(feature = "embed-ui")]
use crate::ui_server::constants::Assets;
use crate::ui_server::js_escape::js_window_script;
use crate::ui_server::safe_path::{is_safe_relative_path, resolve_static_path};

fn get_cloud_url() -> Option<String> {
    std::env::var("CLOUD_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
}

/// Parent domain the platform's `gb-access-token` cookie is scoped to.
///
/// The login frontend navigates straight to a destination on this domain (the
/// HttpOnly cookie already authenticates it) and keeps the token hand-off only
/// for hosts outside it. `GB_SSO_COOKIE_DOMAIN` is the single source of truth,
/// shared with the login handler that emits the `Set-Cookie`.
fn get_sso_cookie_domain() -> String {
    std::env::var("GB_SSO_COOKIE_DOMAIN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| ".generalbots.org".to_string())
}

/// Build the config script served on auth pages (#2702): the env-derived
/// `CLOUD_URL` and SSO cookie domain are escaped by the shared helper before
/// they reach the HTML.
fn build_cloud_script(cloud_url: &str, sso_cookie_domain: &str) -> String {
    let cloud_url = cloud_url.trim();
    if cloud_url.is_empty() {
        return js_window_script(&[("GB_SSO_COOKIE_DOMAIN", sso_cookie_domain)]);
    }
    js_window_script(&[
        ("GB_CLOUD_URL", cloud_url),
        ("GB_SSO_COOKIE_DOMAIN", sso_cookie_domain),
    ])
}

/// Pure header-shaping rule for every response served by the auth origin
/// (login/signup HTML and the injected `GB_CLOUD_URL` config JS, #2705).
///
/// `no-store` plus the legacy `Pragma`/`Expires` trio keeps credentials and
/// the injected config out of browser and intermediary caches even for clients
/// that ignore `Cache-Control`. Kept pure (mime in, headers out) so the
/// never-store invariant is unit-testable without building an HTTP response.
fn auth_response_headers(mime: &str) -> [(axum::http::HeaderName, String); 4] {
    [
        (axum::http::header::CONTENT_TYPE, mime.to_string()),
        (axum::http::header::CACHE_CONTROL, "no-store".to_string()),
        (axum::http::header::PRAGMA, "no-cache".to_string()),
        (axum::http::header::EXPIRES, "0".to_string()),
    ]
}

fn login_response(mime: &str, data: Vec<u8>) -> Response {
    (auth_response_headers(mime), data).into_response()
}

async fn serve_login_file(file_path: std::path::PathBuf) -> Response {
    let cloud_url = get_cloud_url().unwrap_or_default();
    let injection = build_cloud_script(&cloud_url, &get_sso_cookie_domain());

    let ui_root = get_ui_root();
    // #2700: every wildcard capture is attacker-controlled. Reject `..`,
    // encoded traversal and absolute paths before the path is used at all.
    let relative = file_path
        .strip_prefix(&ui_root)
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    if !is_safe_relative_path(&relative) {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Login pages reference shared cloud assets (e.g. /js/cloud-auth.js from
    // cloud/js/) — the login UI has no copy of them. Fall back to the cloud
    // tree per the "login serves CSS/JS/images from cloud via proxy" design;
    // otherwise the 404 HTML body reaches the browser as the script response
    // and strict MIME checking blocks it ("MIME type ('text/html') is not
    // executable").
    let cloud_fallback = file_path
        .strip_prefix(&ui_root)
        .ok()
        .and_then(|rel| rel.to_str())
        .and_then(|rel| rel.strip_prefix("login/"))
        .map(|rel| ui_root.join("cloud").join(rel));

    #[cfg(feature = "embed-ui")]
    {
        let relative = file_path.strip_prefix(&ui_root).unwrap_or(&file_path);
        let asset_path = relative.display().to_string().replace('\\', "/");
        let embedded = Assets::get(&asset_path).or_else(|| {
            cloud_fallback
                .as_ref()
                .and_then(|p| p.strip_prefix(&ui_root).ok())
                .and_then(|rel| rel.to_str())
                .map(|rel| rel.replace('\\', "/"))
                .and_then(|rel| Assets::get(&rel))
        });
        if let Some(content) = embedded {
            let mime = mime_guess::from_path(&asset_path).first_or_octet_stream();
            let data = if mime.as_ref() == "text/html" {
                inject_script_into_html(&content.data, &injection)
            } else {
                content.data.to_vec()
            };
            return login_response(
                &crate::ui_server::embedded_content_type(mime.as_ref()),
                data,
            );
        }
        return StatusCode::NOT_FOUND.into_response();
    }

    #[cfg(not(feature = "embed-ui"))]
    {
        // Canonicalize both candidates: a symlink inside the UI tree must not
        // be able to expose files outside it, including the repository `.env`.
        if let Some(safe_path) = resolve_static_path(&ui_root, &file_path) {
            if let Ok(bytes) = tokio::fs::read(&safe_path).await {
                let mime = mime_guess::from_path(&safe_path).first_or_octet_stream();
                let data = if mime.as_ref() == "text/html" {
                    inject_script_into_html(&bytes, &injection)
                } else {
                    bytes
                };
                return login_response(
                    &crate::ui_server::embedded_content_type(mime.as_ref()),
                    data,
                );
            }
        }
        if let Some(fallback) = cloud_fallback {
            if let Some(safe_fallback) = resolve_static_path(&ui_root, &fallback) {
                if let Ok(bytes) = tokio::fs::read(&safe_fallback).await {
                    let mime = mime_guess::from_path(&safe_fallback).first_or_octet_stream();
                    return login_response(
                        &crate::ui_server::embedded_content_type(mime.as_ref()),
                        bytes,
                    );
                }
            }
        }
        StatusCode::NOT_FOUND.into_response()
    }
}

fn inject_script_into_html(bytes: &[u8], script: &str) -> Vec<u8> {
    if let Ok(content) = std::str::from_utf8(bytes) {
        if let Some(head_end) = content.find("</head>") {
            let mut new_content = String::with_capacity(content.len() + script.len());
            new_content.push_str(&content[..head_end]);
            new_content.push_str(script);
            new_content.push_str(&content[head_end..]);
            return new_content.into_bytes();
        }
    }
    bytes.to_vec()
}

/// Query keys that must never survive on an auth page URL.
const CREDENTIAL_QUERY_KEYS: &[&str] = &[
    "email",
    "password",
    "passwd",
    "pwd",
    "pass",
    "token",
    "access_token",
    "refresh_token",
    "id_token",
];

/// A default GET form submission would put credentials in the URL query.
/// If such a URL reaches the auth host, strip those keys and redirect cleanly
/// before rendering the page.
fn credential_query_redirect_target(uri: &Uri) -> Option<String> {
    let query = uri.query()?;
    let mut cleaned = url::form_urlencoded::Serializer::new(String::new());
    let mut stripped = false;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if CREDENTIAL_QUERY_KEYS
            .iter()
            .any(|sensitive| key.eq_ignore_ascii_case(sensitive))
        {
            stripped = true;
            continue;
        }
        cleaned.append_pair(&key, &value);
    }
    if !stripped {
        return None;
    }
    let query = cleaned.finish();
    let path = uri.path();
    let path = if path.starts_with('/') { path } else { "/login" };
    Some(if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    })
}

pub async fn serve_login_index(uri: Uri) -> Response {
    if let Some(target) = credential_query_redirect_target(&uri) {
        return Redirect::to(&target).into_response();
    }
    let login_root = get_ui_root().join("login");
    serve_login_file(login_root.join("index.html")).await
}

pub async fn serve_login_signup(uri: Uri) -> Response {
    if let Some(target) = credential_query_redirect_target(&uri) {
        return Redirect::to(&target).into_response();
    }
    let login_root = get_ui_root().join("login");
    serve_login_file(login_root.join("signup.html")).await
}

/// A no-JS login form POST must never leave credentials in a URL. Redirect to
/// the clean login page with a body-less GET instead of reflecting the body.
pub async fn serve_login_post() -> Response {
    Redirect::to("/login").into_response()
}

/// Same safe fallback for the signup form.
pub async fn serve_signup_post() -> Response {
    Redirect::to("/signup").into_response()
}

pub async fn serve_login_js(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    if !is_safe_relative_path(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let login_root = get_ui_root().join("login");
    serve_login_file(login_root.join("js").join(path.as_str())).await
}

pub async fn serve_login_images(
    axum::extract::Path(path): axum::extract::Path<String>,
) -> Response {
    if !is_safe_relative_path(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let login_root = get_ui_root().join("login");
    serve_login_file(login_root.join("images").join(path.as_str())).await
}

/// `/cloud/*path` on the login server — serves shared cloud assets (js,
/// images, css) directly from the cloud UI tree. Deployed login pages
/// reference `/cloud/js/cloud-auth.js` and `/cloud/images/logo.svg`; without
/// this route the request fell through to the index fallback and the browser
/// refused the HTML body as a script (strict MIME checking).
pub async fn serve_login_cloud(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    if !is_safe_relative_path(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let cloud_root = get_ui_root().join("cloud");
    serve_login_file(cloud_root.join(path.as_str())).await
}

/// `/suite/:dir/*path` on the login server, restricted to the shared static
/// trees the auth pages actually link: the palette/identity tokens
/// (`/suite/css/identity-tokens.css`), the local identity fonts
/// (`/suite/identity/fonts.css`) and the touch icons
/// (`/suite/assets/icons/apple-touch-icon.png`). The login router has no
/// catch-all static mount, so those requests used to fall through to
/// `serve_login_index` and the browser refused the HTML body as a stylesheet
/// ("MIME type ('text/html') is not a supported stylesheet MIME type").
pub async fn serve_login_suite(
    axum::extract::Path((dir, path)): axum::extract::Path<(String, String)>,
) -> Response {
    // #4241 — only the bundled HTMX runtime and the shared identity/icon
    // assets are exposed; no wildcard access to unrelated Suite files.
    let allowed = matches!(dir.as_str(), "css" | "assets" | "identity")
        || (dir == "assistant" && path == "assistant-shell.css")
        || (dir == "js" && path == "vendor/htmx.min.js");
    if !allowed || !is_safe_relative_path(&path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let suite_root = get_ui_root().join("suite");
    serve_login_file(suite_root.join(&dir).join(path.as_str())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_wildcards_reject_traversal() {
        for path in [
            "..%2f.env",
            "%2e%2e%2f.env",
            "js/../../../.env",
            "..\\..\\.env",
            "/etc/passwd",
        ] {
            assert!(!is_safe_relative_path(path), "must reject: {path}");
        }
        assert!(is_safe_relative_path("js/cloud-auth.js"));
    }

    #[test]
    fn hostile_env_values_cannot_break_out_of_the_injected_script() {
        // #2702: CLOUD_URL is env-controlled and must stay inert in the
        // <script> injected into every auth page.
        for hostile in [
            "\";alert(1);//",
            "</script><img src=x onerror=alert(1)>",
            "a\u{2028}b\u{2029}c",
            "&<>",
        ] {
            let script = build_cloud_script(hostile, hostile);
            assert_eq!(script.matches("</script>").count(), 1, "{script}");
            assert!(!script.contains("<img"), "{script}");
            assert!(!script.contains('\u{2028}'), "{script}");
            assert!(!script.contains('\u{2029}'), "{script}");
        }
        let script = build_cloud_script("</script>", "</script>");
        assert!(script.contains("\\u003c/script\\u003e"), "{script}");
    }

    #[test]
    fn auth_pages_carry_the_sso_cookie_domain() {
        let script = build_cloud_script("https://pragmatismo.generalbots.org", ".generalbots.org");
        assert!(
            script.contains("window.GB_SSO_COOKIE_DOMAIN = \".generalbots.org\";"),
            "{script}"
        );
    }

    #[test]
    fn cloud_url_is_only_injected_when_configured() {
        let script = build_cloud_script("", ".generalbots.org");
        assert!(!script.contains("GB_CLOUD_URL"), "{script}");
        assert!(!script.contains("localhost"), "{script}");
    }

    // #2700: exercise the real handlers, not only the string gate. Axum
    // decodes wildcard captures before the handler runs, so both literal and
    // encoded `..` reach these functions.
    #[tokio::test]
    async fn login_handlers_reject_traversal_payloads() {
        use axum::extract::Path;

        for payload in [
            "../.env",
            "..%2f.env",
            "%2e%2e%2f.env",
            "%252e%252e%2f.env",
            "js/../../../.env",
            "..\\..\\.env",
            "/etc/passwd",
            "//etc/passwd",
            "C:\\Windows\\win.ini",
            "js/%00/../../etc/passwd",
        ] {
            let js = serve_login_js(Path(payload.to_string())).await;
            assert_eq!(js.status(), StatusCode::NOT_FOUND, "js: {payload}");
            let images = serve_login_images(Path(payload.to_string())).await;
            assert_eq!(images.status(), StatusCode::NOT_FOUND, "images: {payload}");
            let cloud = serve_login_cloud(Path(payload.to_string())).await;
            assert_eq!(cloud.status(), StatusCode::NOT_FOUND, "cloud: {payload}");
            let suite = serve_login_suite(Path(("css".to_string(), payload.to_string()))).await;
            assert_eq!(suite.status(), StatusCode::NOT_FOUND, "suite: {payload}");
        }
    }

    #[tokio::test]
    async fn login_suite_handler_only_serves_shared_static_trees() {
        use axum::extract::Path;

        // The auth router has no catch-all static mount: only the trees the
        // login/signup pages link are exposed.
        let denied = serve_login_suite(Path(("chat".to_string(), "chat.html".to_string()))).await;
        assert_eq!(denied.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn login_file_rejects_path_outside_ui_root() {
        // `ui/../Cargo.toml` exists but sits outside the served UI tree.
        let outside = get_ui_root().join("../Cargo.toml");
        let response = serve_login_file(outside).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn login_handlers_serve_legitimate_assets() {
        use axum::extract::Path;

        let js = serve_login_js(Path("cloud-auth.js".to_string())).await;
        assert_eq!(js.status(), StatusCode::OK);
        let cloud = serve_login_cloud(Path("js/cloud.js".to_string())).await;
        assert_eq!(cloud.status(), StatusCode::OK);
        let suite =
            serve_login_suite(Path(("css".to_string(), "palette-tokens.css".to_string()))).await;
        assert_eq!(suite.status(), StatusCode::OK);
        let tokens =
            serve_login_suite(Path(("css".to_string(), "identity-tokens.css".to_string()))).await;
        assert_eq!(tokens.status(), StatusCode::OK);
        let fonts =
            serve_login_suite(Path(("identity".to_string(), "fonts.css".to_string()))).await;
        assert_eq!(fonts.status(), StatusCode::OK);
        let shell = serve_login_suite(
            Path(("assistant".to_string(), "assistant-shell.css".to_string())),
        )
        .await;
        assert_eq!(shell.status(), StatusCode::OK);
        for response in [suite, tokens, fonts, shell] {
            assert_eq!(
                response.headers()[axum::http::header::CONTENT_TYPE],
                "text/css; charset=utf-8"
            );
        }
        let shared = serve_login_js(Path("cloud-hx.js".to_string())).await;
        let progress = serve_login_js(Path("signup-progress.js".to_string())).await;
        for response in [js, cloud, shared, progress] {
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response.headers()[axum::http::header::CONTENT_TYPE],
                "text/javascript; charset=utf-8"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn login_file_rejects_symlink_outside_ui_root() {
        use std::os::unix::fs::symlink;

        let base = std::env::temp_dir().join(format!(
            "gb-login-link-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let outside = base.join("outside");
        std::fs::create_dir_all(&outside).expect("create temp dir");
        std::fs::write(outside.join("secret.txt"), b"TOP SECRET").expect("write secret");
        let link = base.join("escape.txt");
        symlink(outside.join("secret.txt"), &link).expect("create symlink");

        let response = serve_login_file(link).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap_or_default();
        assert!(!String::from_utf8_lossy(&body).contains("TOP SECRET"));

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn credential_query_redirects_are_clean() {
        let leaked: Uri = "/?email=user%40example.com&password=secret&redirect=%2Fdashboard"
            .parse()
            .expect("uri");
        assert_eq!(
            credential_query_redirect_target(&leaked).as_deref(),
            Some("/?redirect=%2Fdashboard")
        );
        let only_creds: Uri = "/login?email=user%40example.com&password=secret"
            .parse()
            .expect("uri");
        assert_eq!(
            credential_query_redirect_target(&only_creds).as_deref(),
            Some("/login")
        );
        let clean: Uri = "/login?redirect=%2Fdashboard&provider=acme"
            .parse()
            .expect("uri");
        assert_eq!(credential_query_redirect_target(&clean), None);
    }

    #[test]
    fn auth_forms_submit_post_and_cancel_default_get() {
        let login = include_str!("../../ui/login/index.html");
        let signup = include_str!("../../ui/login/signup.html");
        let suite_login = include_str!("../../ui/suite/login.html");
        let suite_login_js = include_str!("../../ui/suite/login-page.js");
        let lock_screen_js = include_str!("../../ui/suite/js/lock-screen.js");
        for html in [login, signup] {
            assert!(html.contains("method=\"post\""), "auth form must use POST");
            assert!(
                html.contains("onsubmit=\"return on"),
                "auth form must cancel default submission"
            );
            assert!(
                html.contains("scrubCredentialQuery") || html.contains("Never keep credentials"),
                "auth page must scrub credential query parameters"
            );
        }
        assert!(suite_login.contains("method=\"post\""));
        assert!(suite_login.contains("onsubmit=\"return false\""));
        assert!(suite_login.contains("Never keep credentials"));
        assert!(suite_login_js.contains("scrubCredentialQuery"));
        assert!(suite_login_js.contains("form.setAttribute(\"method\", \"post\")"));
        assert!(suite_login_js.contains("box.method = \"post\""));
        assert!(suite_login_js.contains("safeLoginTarget"));
        assert!(lock_screen_js.contains("method=\"post\""));
        assert!(lock_screen_js.contains("onsubmit=\"return false\""));
    }

    #[tokio::test]
    async fn leaked_credential_query_redirects_before_serving_html() {
        let uri: Uri = "/?email=user%40example.com&password=secret"
            .parse()
            .expect("uri");
        let response = serve_login_index(uri).await;
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            response
                .headers()
                .get(axum::http::header::LOCATION)
                .and_then(|value| value.to_str().ok()),
            Some("/")
        );
    }

    #[test]
    fn auth_header_shaping_marks_every_mime_never_storable() {
        use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, EXPIRES, PRAGMA};
        // Login/signup HTML and every shared-JS MIME served by the auth origin
        // must carry the full no-store trio (#2705).
        for mime in [
            "text/html",
            "text/javascript",
            "application/javascript",
            "text/css",
            "image/svg+xml",
        ] {
            let shaped = auth_response_headers(mime);
            assert_eq!(shaped[0].0, CONTENT_TYPE);
            assert_eq!(shaped[0].1.as_str(), mime);
            assert_eq!(shaped[1].0, CACHE_CONTROL);
            assert_eq!(shaped[1].1.as_str(), "no-store");
            assert_eq!(shaped[2].0, PRAGMA);
            assert_eq!(shaped[2].1.as_str(), "no-cache");
            assert_eq!(shaped[3].0, EXPIRES);
            assert_eq!(shaped[3].1.as_str(), "0");
        }
    }

    #[test]
    fn auth_responses_are_never_stored() {
        use axum::http::header::{CACHE_CONTROL, EXPIRES, PRAGMA};
        let response = login_response("text/html", b"page".to_vec());
        let headers = response.headers();
        assert_eq!(
            headers.get(CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        assert_eq!(
            headers.get(PRAGMA).and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );
        assert_eq!(
            headers.get(EXPIRES).and_then(|v| v.to_str().ok()),
            Some("0")
        );
    }
}
