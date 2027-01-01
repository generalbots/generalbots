use axum::{
    extract::OriginalUri,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
#[cfg(not(feature = "embed-ui"))]
use log::info;

use crate::ui_server::constants::get_ui_root;
#[cfg(feature = "embed-ui")]
use crate::ui_server::constants::Assets;
use crate::ui_server::js_escape::js_window_script;
use crate::ui_server::safe_path::{is_safe_relative_path, resolve_static_path};

fn get_login_url() -> String {
    // #3312 — one source for the login origin: `LOGIN_URL`, defaulting to the
    // local login server. The suite's static pages use the same helper.
    crate::ui_server::html_login_url::login_url()
}

fn get_chat_url() -> String {
    std::env::var("CHAT_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
}

fn get_platform_domain() -> String {
    std::env::var("GB_PLATFORM_DOMAIN").unwrap_or_else(|_| "generalbots.org".to_string())
}

/// Shared static assets that suite apps request from the cloud origin (#2942).
///
/// Cloud pages are served statically by this router, so when a suite app is
/// embedded in a cloud page its `/suite/...` CSS and the site-root PWA manifest
/// resolve against port 4000 as well as port 3000. There was no static route on
/// 4000: both requests fell through to `serve_cloud_fallback`, which returned a
/// 404 with an empty Content-Type. With the global `nosniff` header Chrome then
/// refused the stylesheet (strict-MIME) and could not parse the manifest.
///
/// MIME types are pinned here instead of inferred with `mime_guess`: it does
/// not reliably map `.webmanifest` to `application/manifest+json`, and a wrong
/// Content-Type is exactly what triggers the strict-MIME refusal. The list is
/// an allowlist, not a wildcard — no other cloud path becomes file-served.
const CLOUD_SHARED_ASSETS: &[(&str, &str)] = &[
    ("suite/css/palette-tokens.css", "text/css"),
    ("suite/css/palette-tokens-part2.css", "text/css"),
    // DESIGN-SYSTEM.md is mandatory on every UI, including the cloud pages:
    // they link the identity tokens to resolve --id-* instead of ad-hoc colours.
    ("suite/css/identity-tokens.css", "text/css"),
    ("suite/js/gb-open.js", "text/javascript"),
    ("suite/js/cloud-plan-compare.js", "text/javascript"),
    ("suite/css/plan-compare.css", "text/css"),
    // Cloud and Login shells can open Suite Assistant views in an iframe or
    // embedded app. Keep this single stylesheet explicit rather than exposing
    // the whole assistant asset tree on public origins.
    ("suite/assistant/assistant-shell.css", "text/css"),
    ("manifest.webmanifest", "application/manifest+json"),
];

/// Pinned Content-Type for an allowlisted shared asset, or `None` for every
/// other path. Keeping the mapping in one place makes the served bytes and the
/// header impossible to drift apart.
///
/// #4241 — Cloud and Login serve the bundled HTMX runtime, the identity font
/// stylesheet/font files and the touch icons from the same local UI tree as
/// the suite. The allowlist stays narrow: only these exact files and the two
/// icon/font prefixes can ever be answered by this handler.
fn cloud_shared_asset_mime(path: &str) -> Option<&'static str> {
    let pinned = CLOUD_SHARED_ASSETS
        .iter()
        .find(|(asset, _)| *asset == path)
        .map(|(_, mime)| *mime);
    if pinned.is_some() {
        return pinned;
    }
    match path {
        "suite/js/vendor/htmx.min.js" => return Some("text/javascript"),
        "suite/identity/fonts.css" => return Some("text/css"),
        _ => {}
    }
    if let Some(rest) = path.strip_prefix("suite/identity/fonts/") {
        if !rest.is_empty() && !rest.contains('/') && is_safe_relative_path(path) {
            let lower = rest.to_ascii_lowercase();
            if lower.ends_with(".woff2") {
                return Some("font/woff2");
            }
            if lower.ends_with(".woff") {
                return Some("font/woff");
            }
            if lower.ends_with(".ttf") {
                return Some("font/ttf");
            }
            if lower.ends_with(".css") {
                return Some("text/css");
            }
            if lower.ends_with(".txt") {
                return Some("text/plain; charset=utf-8");
            }
        }
    }
    if let Some(rest) = path.strip_prefix("suite/assets/icons/") {
        if !rest.is_empty() && !rest.contains('/') && is_safe_relative_path(path) {
            let lower = rest.to_ascii_lowercase();
            if lower.ends_with(".svg") {
                return Some("image/svg+xml");
            }
            if lower.ends_with(".png") {
                return Some("image/png");
            }
            if lower.ends_with(".ico") {
                return Some("image/x-icon");
            }
            if lower.ends_with(".webp") {
                return Some("image/webp");
            }
        }
    }
    None
}

/// Query keys that may survive a Login/Cloud handoff. Only public provider and
/// offer handles, selected plan/template, locale, embedded flag, auth request
/// continuation and an approved relative return path are carried. Auth
/// material (tokens, passwords, emails) is never forwarded in navigable links.
pub const AUTH_PUBLIC_QUERY_KEYS: &[&str] = &[
    "provider",
    "offer",
    "plan",
    "template",
    "locale",
    "embedded",
    "authRequestID",
    "authRequest",
    "redirect",
    "return_to",
    "ref",
    "campaign",
    "source",
];

fn safe_public_query_value(key: &str, value: &str) -> bool {
    if value.is_empty() || value.len() > 512 {
        return false;
    }
    if value.chars().any(|c| c.is_control() || c == '\\') {
        return false;
    }
    match key {
        "redirect" | "return_to" => {
            value.starts_with('/') && !value.starts_with("//") && !value.contains('\r')
        }
        "provider" | "offer" | "plan" | "locale" | "ref" | "campaign" | "source" => value.len() <= 80
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')),
        "template" | "authRequestID" | "authRequest" => value.len() <= 160
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/')),
        "embedded" => value == "1" || value == "true",
        _ => false,
    }
}

#[path = "cloud_return.rs"]
mod cloud_return;

/// Filter a raw query string down to the validated public handoff state.
/// Returns a query without the leading `?`, or `None` when nothing survives.
pub fn filtered_public_query(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (key, value) in url::form_urlencoded::parse(raw.as_bytes()) {
        let key = key.as_ref();
        let value = value.as_ref();
        if !AUTH_PUBLIC_QUERY_KEYS.contains(&key) {
            continue;
        }
        if !safe_public_query_value(key, value) {
            continue;
        }
        if !pairs.iter().any(|(k, _)| k == key) {
            let clean = match key {
                "redirect" | "return_to" => {
                    let Some(path) = cloud_return::public_return_path(value) else {
                        continue;
                    };
                    path
                }
                _ => value.to_owned(),
            };
            pairs.push((key.to_string(), clean));
        }
    }
    if pairs.is_empty() {
        return None;
    }
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in pairs {
        serializer.append_pair(&key, &value);
    }
    Some(serializer.finish())
}

/// Build a redirect URL on an origin, preserving only validated public query
/// state through legacy `/cloud/signup` and `/cloud/login` redirects.
pub fn auth_redirect_url(origin: &str, path: &str, raw_query: Option<&str>) -> String {
    let mut target = format!("{}{}", origin.trim_end_matches('/'), path);
    if let Some(query) = filtered_public_query(raw_query) {
        target.push('?');
        target.push_str(&query);
    }
    target
}

/// Narrow fragment policy (#4241). Public offer/template fragments, the
/// browser-bound signup status fragment and protected Cloud fragments have
/// different policy; every other `/cloud/partials/*` path is denied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudFragmentPolicy {
    Public,
    SignupStatus,
    Protected,
}

pub fn cloud_fragment_policy(path: &str) -> Option<CloudFragmentPolicy> {
    let rest = path.strip_prefix("/cloud/partials/")?;
    if rest.is_empty()
        || rest.contains("..")
        || rest.contains("//")
        || rest.contains('\\')
        || !is_safe_relative_path(rest)
    {
        return None;
    }
    if rest == "public/offers"
        || rest == "public/templates"
        || rest == "offers"
        || rest.starts_with("offers/")
        || rest == "templates"
        || rest.starts_with("templates/")
    {
        return Some(CloudFragmentPolicy::Public);
    }
    if rest == "signup/status" || rest.starts_with("signup/status/") {
        return Some(CloudFragmentPolicy::SignupStatus);
    }
    if rest == "plans/standard/compare" {
        return Some(CloudFragmentPolicy::Public);
    }
    if rest == "home"
        || rest.starts_with("home/")
        || rest.starts_with("dashboard/")
        || rest.starts_with("account/")
        || rest.starts_with("services/")
        || rest.starts_with("invoices/")
        || rest.starts_with("organizations/")
        || rest == "bots/new"
        || rest == "bots/create"
        || rest.starts_with("bots/status/")
        || rest == "migrations"
        || rest.starts_with("migrations/")
        || rest == "admin/ownership-summary"
        || rest == "admin/eligible-organizations"
        || rest == "admin/saas-providers"
    {
        return Some(CloudFragmentPolicy::Protected);
    }
    None
}

pub async fn redirect_to_login(OriginalUri(uri): OriginalUri) -> Response {
    Redirect::to(&auth_redirect_url(&get_login_url(), "/login", uri.query())).into_response()
}

pub async fn redirect_to_signup(OriginalUri(uri): OriginalUri) -> Response {
    Redirect::to(&auth_redirect_url(&get_login_url(), "/signup", uri.query())).into_response()
}

pub async fn redirect_to_store() -> Response {
    Redirect::to("/store").into_response()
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

fn get_preview_banner_html() -> String {
    String::new()
}

fn inject_banner_into_html(bytes: &[u8], banner: &str) -> Vec<u8> {
    if let Ok(content) = std::str::from_utf8(bytes) {
        if let Some(body_start) = content.find("<body") {
            if let Some(body_end) = content[body_start..].find('>') {
                let insert_pos = body_start + body_end + 1;
                let mut new_content = String::with_capacity(content.len() + banner.len());
                new_content.push_str(&content[..insert_pos]);
                new_content.push_str(banner);
                new_content.push_str(&content[insert_pos..]);
                return new_content.into_bytes();
            }
        }
    }
    bytes.to_vec()
}

fn build_html_injection_script(login_url: &str, chat_url: &str, platform_domain: &str) -> String {
    js_window_script(&[
        ("GB_LOGIN_URL", login_url),
        ("GB_CHAT_URL", chat_url),
        ("GB_PLATFORM_DOMAIN", platform_domain),
    ])
}

fn get_html_injection_script() -> String {
    build_html_injection_script(&get_login_url(), &get_chat_url(), &get_platform_domain())
}

async fn serve_cloud_file(file_path: std::path::PathBuf) -> Response {
    let ui_root = get_ui_root();
    // #2700: wildcard captures are attacker-controlled. Reject traversal
    // before either the embedded or the filesystem read path uses the path.
    let relative = file_path
        .strip_prefix(&ui_root)
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    if !is_safe_relative_path(&relative) {
        return StatusCode::NOT_FOUND.into_response();
    }

    let injection = get_html_injection_script();
    let banner = get_preview_banner_html();

    #[cfg(feature = "embed-ui")]
    {
        let cloud_root = get_ui_root().join("cloud");
        let relative = file_path.strip_prefix(&cloud_root).unwrap_or(&file_path);
        if !is_safe_relative_path(&relative.to_string_lossy().replace('\\', "/")) {
            return StatusCode::NOT_FOUND.into_response();
        }
        let asset_path = format!("cloud/{}", relative.display()).replace('\\', "/");
        if let Some(content) = Assets::get(&asset_path) {
            let mime = mime_guess::from_path(&asset_path).first_or_octet_stream();
            let data = if mime.as_ref() == "text/html" {
                let d = inject_script_into_html(&content.data, &injection);
                inject_banner_into_html(&d, &banner).into()
            } else {
                content.data
            };
            return (
                [(
                    axum::http::header::CONTENT_TYPE,
                    crate::ui_server::embedded_content_type(mime.as_ref()),
                )],
                data,
            )
                .into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    }

    #[cfg(not(feature = "embed-ui"))]
    {
        // Canonicalize so a symlink inside the UI tree cannot point at `.env`
        // or any other file outside the served root.
        let Some(safe_path) = resolve_static_path(&ui_root, &file_path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        match tokio::fs::read(&safe_path).await {
            Ok(bytes) => {
                let mime = mime_guess::from_path(&file_path).first_or_octet_stream();
                let data = if mime.as_ref() == "text/html" {
                    let d = inject_script_into_html(&bytes, &injection);
                    let d2 = inject_banner_into_html(&d, &banner);
                    info!(
                        "Injected GB_LOGIN_URL, GB_CHAT_URL, and preview banner into {}",
                        file_path.display()
                    );
                    d2
                } else {
                    bytes
                };
                (
                    [
                        (axum::http::header::CONTENT_TYPE, mime.as_ref()),
                        (axum::http::header::CACHE_CONTROL, "no-store"),
                    ],
                    data,
                )
                    .into_response()
            }
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        }
    }
}

/// Serve an allowlisted shared asset from botui's own `ui/` tree (#2942).
///
/// The routes are registered as literal paths (one per `CLOUD_SHARED_ASSETS`
/// entry), so the handler must not declare a `Path` extractor: axum would
/// reject the request with "Expected 1 but got 0". The filename comes from the
/// request URI instead, exactly like `handle_site_root_asset` on port 3000.
/// Unknown paths are never served — there is no wildcard file serving here.
pub async fn serve_cloud_shared_asset(
    axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
) -> Response {
    let filename = uri.path().trim_start_matches('/');
    let Some(mime) = cloud_shared_asset_mime(filename) else {
        return StatusCode::NOT_FOUND.into_response();
    };

    #[cfg(feature = "embed-ui")]
    {
        return match Assets::get(filename) {
            Some(content) => {
                ([(axum::http::header::CONTENT_TYPE, mime)], content.data).into_response()
            }
            None => StatusCode::NOT_FOUND.into_response(),
        };
    }

    #[cfg(not(feature = "embed-ui"))]
    {
        let root = get_ui_root();
        let Some(safe_path) = resolve_static_path(&root, &root.join(filename)) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        match tokio::fs::read(&safe_path).await {
            Ok(bytes) => (
                [
                    (axum::http::header::CONTENT_TYPE, mime),
                    (axum::http::header::CACHE_CONTROL, "no-cache"),
                ],
                bytes,
            )
                .into_response(),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        }
    }
}

/// Resolve a path to a cloud file and serve it.
/// Used by both `/cloud/*path` (legacy) and root-level page fallback.
async fn resolve_and_serve_cloud(path: &str) -> Response {
    let cloud_root = get_ui_root().join("cloud");
    let normalized = path.strip_prefix('/').unwrap_or(path);
    if !is_safe_relative_path(normalized) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let file_path = if normalized.contains('.') {
        cloud_root.join(normalized)
    } else if normalized.is_empty() || normalized.ends_with('/') {
        cloud_root.join("index.html")
    } else {
        let first_seg = normalized.split('/').next().unwrap_or(normalized);
        cloud_root.join(format!("{first_seg}.html"))
    };

    serve_cloud_file(file_path).await
}

pub async fn serve_cloud(
    axum::extract::Path(path): axum::extract::Path<String>,
    OriginalUri(uri): OriginalUri,
) -> Response {
    if path == "signup"
        || path == "login"
        || path.starts_with("signup/")
        || path.starts_with("login/")
    {
        return Redirect::to(&auth_redirect_url(
            &get_login_url(),
            &format!("/{path}"),
            uri.query(),
        ))
        .into_response();
    }
    resolve_and_serve_cloud(&path).await
}

/// Cloud page fallback: serves cloud HTML/JS/CSS from root-level paths.
/// `/store` → `cloud/store.html`, `/js/cloud.js` → `cloud/js/cloud.js`
/// Login/signup routes are served exclusively on port 5000, never on cloud.
pub async fn serve_cloud_fallback(original_uri: OriginalUri) -> Response {
    let path = original_uri.path();
    let query = original_uri.query();
    if let Some(_mime) = cloud_shared_asset_mime(path.trim_start_matches('/')) {
        return serve_cloud_shared_asset(OriginalUri(original_uri.0.clone())).await;
    }
    if path == "/login" || path == "/login/" {
        return Redirect::to(&auth_redirect_url(&get_login_url(), "/login", query)).into_response();
    }
    if path == "/signup" || path == "/signup/" {
        return Redirect::to(&auth_redirect_url(&get_login_url(), "/signup", query)).into_response();
    }
    if path == "/chat" || path == "/chat/" {
        let suite_url =
            std::env::var("SUITE_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
        return Redirect::to(&format!("{suite_url}/")).into_response();
    }
    resolve_and_serve_cloud(path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_shared_assets_pin_their_content_types() {
        assert_eq!(
            cloud_shared_asset_mime("suite/css/palette-tokens.css"),
            Some("text/css")
        );
        assert_eq!(
            cloud_shared_asset_mime("suite/css/identity-tokens.css"),
            Some("text/css")
        );
        assert_eq!(
            cloud_shared_asset_mime("manifest.webmanifest"),
            Some("application/manifest+json")
        );
        assert_eq!(CLOUD_SHARED_ASSETS.len(), 8);
        assert_eq!(
            cloud_shared_asset_mime("suite/js/cloud-plan-compare.js"),
            Some("text/javascript")
        );
        assert_eq!(
            cloud_shared_asset_mime("suite/css/plan-compare.css"),
            Some("text/css")
        );
        assert_eq!(
            cloud_shared_asset_mime("suite/assistant/assistant-shell.css"),
            Some("text/css")
        );
        assert_eq!(cloud_shared_asset_mime("store.html"), None);
        assert_eq!(cloud_shared_asset_mime("suite/css/other.css"), None);
        assert_eq!(cloud_shared_asset_mime("../.env"), None);
    }

    #[test]
    fn cloud_fragment_allowlist_and_offer_redirect_remain_scoped() {
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/public/offers"),
            Some(CloudFragmentPolicy::Public)
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/public/templates"),
            Some(CloudFragmentPolicy::Public)
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/public/unregistered"),
            None,
            "public is not a blanket fragment namespace"
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/offers/current"),
            Some(CloudFragmentPolicy::Public)
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/templates/retail"),
            Some(CloudFragmentPolicy::Public)
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/home/bots"),
            Some(CloudFragmentPolicy::Protected)
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/admin/eligible-organizations"),
            Some(CloudFragmentPolicy::Protected)
        );
        assert_eq!(
            cloud_fragment_policy("/cloud/partials/admin/saas-providers"),
            Some(CloudFragmentPolicy::Protected)
        );
        assert_eq!(cloud_fragment_policy("/cloud/partials/unknown"), None);
        assert_eq!(cloud_fragment_policy("/cloud/partials/../secret"), None);

        assert_eq!(
            auth_redirect_url(
                "https://login.example.test",
                "/signup",
                Some("provider=acme&offer=gold&template=retail&locale=en&token=secret")
            ),
            "https://login.example.test/signup?provider=acme&offer=gold&template=retail&locale=en"
        );
    }

    #[test]
    fn cloud_wildcards_reject_traversal_before_join() {
        // Axum decodes `%2e%2e%2f` into `../` before the handler sees it; the
        // same guard also catches double-encoded forms from front proxies.
        for path in [
            "../.env",
            "js/../../../.env",
            "%2e%2e%2f.env",
            "%252e%252e%2f.env",
            "/etc/passwd",
            "js\\..\\..\\.env",
        ] {
            assert!(!is_safe_relative_path(path), "must reject: {path}");
        }
        for path in ["store.html", "js/cloud.js", "css/site.css", "plans"] {
            assert!(is_safe_relative_path(path), "must accept: {path}");
        }
    }

    #[test]
    fn hostile_env_values_cannot_break_out_of_the_injected_script() {
        // #2702: each value below can come from LOGIN_URL / CHAT_URL /
        // GB_PLATFORM_DOMAIN. None may close the string or the <script> tag.
        let hostile = "</script><img src=x onerror=alert(1)>\";\u{2028}&";
        let script = build_html_injection_script(hostile, hostile, hostile);
        assert_eq!(script.matches("</script>").count(), 1, "{script}");
        assert!(!script.contains("<img"), "{script}");
        assert!(!script.contains('\u{2028}'), "{script}");
        assert!(script.contains("\\u003c/script\\u003e"), "{script}");
        assert!(script.contains("\\\""), "{script}");
        assert!(script.contains("\\u0026"), "{script}");
    }

    #[tokio::test]
    async fn cloud_handler_rejects_traversal_payloads() {
        // Exercise the real handler, not only the string gate: a payload that
        // slipped past `is_safe_relative_path` must still fail containment and
        // never return file bytes from outside the UI root.
        for payload in [
            "../.env",
            "js/../../../.env",
            "%2e%2e%2f.env",
            "%252e%252e%2f.env",
            "/etc/passwd",
            "//etc/passwd",
            "js\\..\\..\\.env",
            "C:\\Windows\\win.ini",
            "js/%00/../../etc/passwd",
        ] {
            let response = resolve_and_serve_cloud(payload).await;
            assert_eq!(
                response.status(),
                StatusCode::NOT_FOUND,
                "must reject: {payload}"
            );
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap_or_default();
            assert!(body.is_empty(), "no bytes may leak for: {payload}");
        }
    }

    #[tokio::test]
    async fn cloud_handler_serves_legitimate_asset() {
        let response = resolve_and_serve_cloud("js/cloud.js").await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap_or_default();
        assert!(!body.is_empty(), "legitimate asset must be served");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cloud_handler_rejects_symlink_outside_ui_root() {
        use std::os::unix::fs::symlink;

        let base = std::env::temp_dir().join(format!(
            "gb-cloud-link-{}-{}",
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

        let response = serve_cloud_file(link).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap_or_default();
        assert!(!String::from_utf8_lossy(&body).contains("TOP SECRET"));

        std::fs::remove_dir_all(&base).ok();
    }
}
