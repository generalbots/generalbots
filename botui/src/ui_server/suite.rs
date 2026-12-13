use axum::{
    extract::{OriginalUri, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use log::{error, info, warn};
use serde::Deserialize;
use std::fs;

use crate::shared::AppState;
use crate::ui_server::constants::get_ui_root;
#[cfg(feature = "embed-ui")]
use crate::ui_server::constants::Assets;
use crate::ui_server::suite_ops::remove_section;

/// Bot names are safe-to-embed identifiers: letters, digits, `-`, `_` and `.`,
/// never a leading dot (hidden files) and never `..` (traversal). This mirrors
/// the backend allowlist in `botserver/src/core/bot/ws/handler.rs`.
pub fn is_valid_bot_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// #3376 — the standalone Message Templates app is retired into the Campaigns
/// Templates tab. A saved `/templates` link must land on that tab with the
/// template id (and preview mode) it carried, so the redirect target is built
/// from the old query instead of dropping it.
pub fn templates_redirect_target(query: Option<&str>) -> String {
    let mut target = String::from("/campaigns?tab=templates");
    let mut seen_template = false;
    for pair in query.unwrap_or("").split('&') {
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) if !value.is_empty() => (key, value),
            _ => continue,
        };
        // The value goes into a Location header: keep percent-encoded id
        // characters and the mode token only, never echo arbitrary input.
        let safe = value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'%' | b'+'));
        if !safe {
            continue;
        }
        let canonical = match key {
            "template" | "template_id" | "id" => {
                if seen_template {
                    continue;
                }
                seen_template = true;
                "template"
            }
            "mode" => "mode",
            _ => continue,
        };
        target.push('&');
        target.push_str(canonical);
        target.push('=');
        target.push_str(value);
    }
    target
}

/// #3376 — `GET /templates` (and the alternate `templates-app` spelling) is a
/// legacy entry point. Redirect before the desktop shell boots so old links do
/// not flash a retired app window.
pub async fn legacy_templates_redirect(
    axum::extract::RawQuery(query): axum::extract::RawQuery,
) -> Redirect {
    Redirect::temporary(&templates_redirect_target(query.as_deref()))
}

#[derive(Deserialize)]
pub struct SuiteQueryParams {
    pub bot_name: Option<String>,
}

/// Resolve a hostname to a bot name via the botserver domain API.
async fn resolve_bot_from_host(state: &AppState, host: &str) -> Option<String> {
    let resolve_url = format!(
        "{}/api/domains/resolve?host={}",
        state.client.base_url(),
        urlencoding(host)
    );
    let client = crate::ui_server::tls_policy::backend_http_client(state.client.base_url());
    match client.get(&resolve_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(data) = resp.json::<serde_json::Value>().await {
                let found = data.get("found").and_then(|v| v.as_bool()).unwrap_or(false);
                if found {
                    return data
                        .get("bot_name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                }
            }
            None
        }
        _ => None,
    }
}

fn urlencoding(s: &str) -> String {
    s.chars().fold(String::new(), |mut acc, c| {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => acc.push(c),
            _ => acc.push_str(&format!("%{:02X}", c as u32)),
        }
        acc
    })
}

/// Platform domain for SaaS subdomain mode (parameterized for self-hosting).
/// `{bot}.{platform}` serves the bot named `{bot}`; override with the
/// `GB_PLATFORM_DOMAIN` env var when self-hosting under a different domain.
fn platform_domain() -> String {
    std::env::var("GB_PLATFORM_DOMAIN")
        .unwrap_or_else(|_| "generalbots.org".to_string())
        .to_lowercase()
}

/// True when `host` is the platform apex or any subdomain of it.
fn is_platform_host(host: &str) -> bool {
    let d = platform_domain();
    host == d || host.ends_with(&format!(".{d}"))
}

/// Extract the bot name from a `{bot}.{platform}` host.
/// `None` for the apex and reserved service hosts (chat., www., …) —
/// those serve the default bot.
fn platform_subdomain_bot(host: &str) -> Option<String> {
    let d = platform_domain();
    let sub = host.strip_suffix(&format!(".{d}"))?.to_lowercase();
    const RESERVED: &[&str] = &[
        "chat", "www", "api", "app", "bot", "docs", "store", "cloud", "login", "admin", "mail",
        "smtp", "imap", "ns1", "ns2",
    ];
    if sub.is_empty() || RESERVED.contains(&sub.as_str()) {
        return None;
    }
    Some(sub)
}

pub async fn index(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
) -> Response {
    let path = uri.path();

    // Check Host header for domain-based bot resolution
    let domain_resolved_bot = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|host| {
            // Strip port if present (e.g., "chat.generalbots.org:3000" -> "chat.generalbots.org")
            let host_clean = host.split(':').next().unwrap_or(host);
            if host_clean.contains('.') && !host_clean.starts_with("localhost") {
                Some(host_clean.to_lowercase())
            } else {
                None
            }
        });

    let path_parts: Vec<&str> = path.split('/').collect();
    // #2244 — for `/suite/<app>/…` the app segment is authoritative. Deriving
    // the bot from the LAST dot-free segment made asset subdirectories bot
    // names: `/suite/docs/modules/99_init.js` resolved bot=`modules`, failed
    // the access check and 303-redirected the file to the login page, so the
    // app's JS was aborted by the browser (net::ERR_ABORTED) and Docs never
    // initialised. Apps whose ServeDir is not feature-mounted (docs, slides,
    // paper) were hit hardest because every deep asset goes through here.
    let suite_app = path_parts
        .get(1)
        .filter(|part| **part == "suite")
        .and_then(|_| path_parts.get(2))
        .copied()
        .filter(|part| !part.is_empty() && !part.contains('.'));
    const SUITE_APP_SEGMENTS: &[&str] = &[
        "drive",
        "chat",
        "tasks",
        "admin",
        "mail",
        "calendar",
        "migration",
        "translation",
        "meet",
        "docs",
        "sheet",
        "slides",
        "paper",
        "research",
        "learn",
        "analytics",
        "dashboards",
        "monitoring",
        "governance",
        "people",
        "xrm",
        "tickets",
        "billing",
        "products",
        "video",
        "player",
        "canvas",
        "social",
        "project",
        "goals",
        "workspace",
        "designer",
        "vibe",
        "integrations",
        "vault",
        "erp",
        "fraud",
        "attendant",
        "banking",
        "biometry",
        "brazil",
        "browser",
        "campaigns",
        "events",
        "approvals",
        "database",
        "desktop",
        "email",
        "handoff",
        "hr",
        "itsm",
        "kyc",
        "lists",
        "o365",
        "minutes",
        "plan",
        "plugins",
        "pos",
        "retail",
        "sales",
        "tax",
        "templates",
        "templates-app",
        "terminal",
        "timeclock",
        "tools",
        "vision",
        "sources",
        "settings",
        "about",
        "notepad",
        "notes",
        "assistant",
        "audit",
        "automations",
        "calculator",
        "clock",
        "editor",
        "jukebox",
        "memory",
        "photos",
        "recycle",
        "snapshot",
        "store",
        "timer",
        "weather",
        "widgets",
    ];
    // A `/suite/<app>/...` path is authoritative: when the segment is a known
    // suite app the bot must be resolved from the domain, never from a deeper
    // asset segment. The reverse-find fallback used to run even here, so
    // `/suite/docs/modules/99_init.js` resolved bot=`modules` (not an app),
    // failed the access check and 303-redirected the module to login — which
    // aborted the app's JS. Restrict the fallback to non-`/suite/<app>/` paths.
    let mut bot_name = if suite_app.is_some() {
        suite_app
            .filter(|s| !SUITE_APP_SEGMENTS.contains(s))
            .map(|s| s.to_string())
    } else {
        path_parts
            .iter()
            .rev()
            .find(|part| {
                !part.is_empty()
                    && **part != "chat"
                    && **part != "app"
                    && **part != "ws"
                    && **part != "ui"
                    && **part != "api"
                    && **part != "auth"
                    && **part != "suite"
                    && **part != "cloud"
                    && !SUITE_APP_SEGMENTS.contains(part)
                    // A static asset is never a bot name. `.html` matters most:
                    // `/suite/slides/slides.html` used to resolve bot=`slides.html`,
                    // which failed the suite-dir check and 303-redirected the whole
                    // app to the login page (#2151).
                    && !part.contains('.')
            })
            .map(|s| s.to_string())
    };

    // If no bot in URL path and we have a domain, resolve it. Platform
    // subdomains ({bot}.{GB_PLATFORM_DOMAIN}) resolve locally with no API
    // call; custom domains go through the botserver domain API.
    if bot_name.is_none() {
        if let Some(ref host) = domain_resolved_bot {
            if let Some(sub) = platform_subdomain_bot(host) {
                bot_name = Some(sub);
            } else if let Some(resolved) = resolve_bot_from_host(&state, host).await {
                bot_name = Some(resolved);
            }
        }
    }

    // Suite directories that can be accessed directly without bot auth
    let suite_dirs: &[&str] = &[
        "drive",
        "chat",
        "tasks",
        "admin",
        "mail",
        "calendar",
        "migration",
        "translation",
        "meet",
        "docs",
        "sheet",
        "slides",
        "paper",
        "notepad",
        "notes",
        "research",
        "learn",
        "analytics",
        "dashboards",
        "monitoring",
        "governance",
        "people",
        "xrm",
        "tickets",
        "billing",
        "products",
        "video",
        "player",
        "canvas",
        "social",
        "project",
        "goals",
        "workspace",
        "designer",
        "vibe",
        "integrations",
        "vault",
        "erp",
        "fraud",
        "settings",
        "about",
        "tools",
        "attendant",
        "banking",
        "biometry",
        "brazil",
        "browser",
        "campaigns",
        "events",
        "approvals",
        "database",
        "desktop",
        "email",
        "handoff",
        "hr",
        "itsm",
        "kyc",
        "lists",
        "o365",
        "minutes",
        "plan",
        "plugins",
        "pos",
        "retail",
        "sales",
        "tax",
        "templates",
        "templates-app",
        "terminal",
        "timeclock",
        "vision",
        "assistant",
        "audit",
        "automations",
        "calculator",
        "clock",
        "editor",
        "jukebox",
        "memory",
        "photos",
        "recycle",
        "snapshot",
        "store",
        "timer",
        "weather",
        "widgets",
    ];
    let known_dirs: &[&str] = &[
        "suite",
        "js",
        "css",
        "vendor",
        "assets",
        "public",
        "partials",
        "settings",
        "about",
        "drive",
        "chat",
        "tasks",
        "admin",
        "mail",
        "calendar",
        "migration",
        "translation",
        "meet",
        "docs",
        "sheet",
        "slides",
        "paper",
        "notepad",
        "notes",
        "research",
        "learn",
        "analytics",
        "dashboards",
        "monitoring",
        "governance",
        "people",
        "xrm",
        "tickets",
        "billing",
        "products",
        "video",
        "player",
        "canvas",
        "social",
        "project",
        "goals",
        "workspace",
        "designer",
        "vibe",
        "integrations",
        "vault",
        "erp",
        "fraud",
        "attendant",
        "banking",
        "biometry",
        "brazil",
        "browser",
        "campaigns",
        "events",
        "approvals",
        "database",
        "desktop",
        "email",
        "handoff",
        "hr",
        "itsm",
        "kyc",
        "lists",
        "o365",
        "minutes",
        "plan",
        "plugins",
        "pos",
        "retail",
        "sales",
        "tax",
        "templates",
        "templates-app",
        "terminal",
        "timeclock",
        "tools",
        "vision",
        "assistant",
        "audit",
        "automations",
        "calculator",
        "clock",
        "editor",
        "jukebox",
        "memory",
        "photos",
        "recycle",
        "snapshot",
        "store",
        "timer",
        "weather",
        "widgets",
    ];
    let is_suite_dir = bot_name
        .as_ref()
        .is_some_and(|b| suite_dirs.contains(&b.as_str()));

    // Suite dirs (vibe, project, database, …) are apps, not bots. Resolve the
    // real bot from the domain: platform subdomains ({bot}.{GB_PLATFORM_DOMAIN})
    // resolve locally (apex/reserved hosts serve "default"); custom domains go
    // through the domain API with a subdomain-parts fallback
    // (e.g. chat.pragmatismo.com.br -> pragmatismo when bot_domains is empty).
    if is_suite_dir {
        let mut resolved = None;
        if let Some(ref host) = domain_resolved_bot {
            if is_platform_host(host) {
                resolved =
                    Some(platform_subdomain_bot(host).unwrap_or_else(|| "default".to_string()));
            } else {
                resolved = resolve_bot_from_host(&state, host).await;
                if resolved.is_none() {
                    // Fallback: derive the bot from the chat subdomain, e.g.
                    // chat.pragmatismo.com.br -> pragmatismo (bot_domains may be empty).
                    let parts: Vec<&str> = host.split('.').collect();
                    if parts.len() >= 2 {
                        resolved = match parts[0] {
                            "chat" | "www" | "bot" | "app" => Some(parts[1].to_string()),
                            _ => Some(parts[0].to_string()),
                        };
                    }
                }
            }
        }
        bot_name = Some(resolved.unwrap_or_else(|| "default".to_string()));
    }

    // Desktop-local: the product config disables authentication. Honor it
    // before the per-bot access check; otherwise a private default bot sends a
    // freshly installed desktop to the login page instead of the desktop.
    let no_security = {
        let base = state.client.base_url();
        let client = crate::ui_server::tls_policy::backend_http_client(base);
        match client.get(format!("{base}/api/product")).send().await {
            Ok(resp) if resp.status().is_success() => resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|value| value.get("no_security").and_then(|flag| flag.as_bool()))
                .unwrap_or(false),
            _ => false,
        }
    };

    if let Some(ref bot) = bot_name {
        if !is_suite_dir && !no_security {
            // Check for token from query param (cloud dashboard link)
            let query_token = uri.query().and_then(|q| {
                q.split('&').find_map(|p| {
                    let mut parts = p.splitn(2, '=');
                    match (parts.next(), parts.next()) {
                        (Some("token"), Some(v)) => Some(v.to_string()),
                        _ => None,
                    }
                })
            });
            let query_token_present = query_token.is_some();
            let cookie_token = headers
                .get(axum::http::header::COOKIE)
                .and_then(|c| c.to_str().ok())
                .and_then(|c| {
                    c.split(';')
                        .filter_map(|part| part.trim().split_once('='))
                        .find(|(name, _)| *name == "gb-access-token")
                        .map(|(_, value)| value.to_string())
                })
                .filter(|value| !value.is_empty());
            let auth_header = query_token
                .map(|t| format!("Bearer {}", t))
                .or_else(|| {
                    headers
                        .get(axum::http::header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_string())
                })
                .or_else(|| cookie_token.map(|t| format!("Bearer {}", t)));

            let target_url = format!("{}/api/bots/{}/access", state.client.base_url(), bot);
            let client = crate::ui_server::tls_policy::backend_http_client(state.client.base_url());

            let mut req = client.get(&target_url);
            if let Some(ref auth) = auth_header {
                req = req.header(axum::http::header::AUTHORIZATION, auth);
            }
            for (k, v) in headers.iter() {
                if k != axum::http::header::HOST {
                    req = req.header(k, v);
                }
            }

            // Only redirect to login when a token was actually supplied but
            // rejected. Anonymous callers (or sessions stored client-side in
            // localStorage after the suite-sso hop) must be served the page —
            // their JS attaches the token to API calls. Redirecting them here
            // would loop: SSO hop -> clean URL -> access check sees no token ->
            // login -> ...
            let has_token = headers
                .get(axum::http::header::COOKIE)
                .and_then(|c| c.to_str().ok())
                .is_some_and(|s| s.contains("gb-access-token"))
                || query_token_present;

            match req.send().await {
                Ok(resp) => {
                    // #2155 UI-REG-01 — a bogus/non-existent bot route must produce
                    // an explicit bot-not-found state with a way back to /default,
                    // not a redirect loop or spinner.
                    if resp.status() == axum::http::StatusCode::NOT_FOUND {
                        let safe_bot = bot
                            .replace('&', "&amp;")
                            .replace('<', "&lt;")
                            .replace('>', "&gt;")
                            .replace('"', "&quot;")
                            .replace('\'', "&#39;");
                        return (
                            axum::http::StatusCode::NOT_FOUND,
                            [("content-type", "text/html; charset=utf-8")],
                            format!(
                                "<!doctype html><html><head><meta charset=\"utf-8\"><title>Bot not found</title></head><body style=\"margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;font:16px system-ui,sans-serif;background:#0b1220;color:#e5e7eb\"><main style=\"max-width:560px;padding:24px;text-align:center\"><h1 style=\"margin:0 0 12px;font-size:28px\">Bot not found</h1><p style=\"margin:0 0 20px;color:#94a3b8\">The bot \"{}\" does not exist or is unavailable.</p><a id=\"go-default\" href=\"/default\" style=\"display:inline-block;padding:10px 16px;border-radius:8px;background:#2563eb;color:#fff;text-decoration:none\">Go to /default</a></main><script>(function(){{try{{var t=localStorage.getItem('gb-access-token')||localStorage.getItem('gb_token')||localStorage.getItem('token')||sessionStorage.getItem('gb-access-token')||sessionStorage.getItem('gb_token')||sessionStorage.getItem('token')||'';if(!t){{var m=document.cookie.match(/(?:^|;\\s*)gb-access-token=([^;]+)/);if(m)t=decodeURIComponent(m[1]);}}if(t){{document.getElementById('go-default').href='/default?token='+encodeURIComponent(t);}}}}catch(e){{}}}})();</script></body></html>",
                                safe_bot
                            ),
                        )
                            .into_response();
                    }
                    // #1435 — a 401 with NO token means the bot is PRIVATE and
                    // the caller is anonymous: the desktop/chat shell must not
                    // be served at all (previously only token-holders were
                    // redirected, so anonymous visitors saw the anon-limited
                    // shell of a private bot). A 401 WITH a token is a stale
                    // credential — also redirect. 403 is a signed-in user the
                    // bot does not belong to: clean 403 page, not the shell.
                    if resp.status() == axum::http::StatusCode::UNAUTHORIZED
                        || resp.status() == axum::http::StatusCode::FORBIDDEN
                    {
                        if resp.status() == axum::http::StatusCode::FORBIDDEN && !has_token {
                            return (
                            axum::http::StatusCode::FORBIDDEN,
                            "<!doctype html><html><body style=\"font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\"><div style=\"text-align:center\"><h2>403 \u{2014} Access denied</h2><p>You do not have access to this bot.</p></div></body></html>",
                        )
                            .into_response();
                        }
                        info!(
                            "index: Access denied for bot {} (redirecting to login)",
                            bot
                        );
                        let login_url = std::env::var("LOGIN_URL")
                            .unwrap_or_else(|_| "http://localhost:5000".to_string());
                        // Return to this exact page after login: the login page
                        // resolves the absolute `redirect` param and lands back
                        // here with a fresh token. Strip any stale token/email/name
                        // params from the return URL to avoid a login loop.
                        let host = headers
                            .get(axum::http::header::HOST)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("");
                        let scheme = if host.contains("localhost") || host.contains("127.0.0.1") {
                            "http"
                        } else {
                            "https"
                        };
                        let clean_query = uri
                            .query()
                            .unwrap_or("")
                            .split('&')
                            .filter(|p| {
                                !p.starts_with("token=")
                                    && !p.starts_with("email=")
                                    && !p.starts_with("name=")
                            })
                            .collect::<Vec<_>>()
                            .join("&");
                        let return_url = if clean_query.is_empty() {
                            format!("{scheme}://{host}{}", uri.path())
                        } else {
                            format!("{scheme}://{host}{}?{clean_query}", uri.path())
                        };
                        // #1324 — never point the login redirect at an auth page.
                        // When the gated path is itself /login or /signup the
                        // redirect chain nests `?redirect=` on every hop until the
                        // URL explodes and the browser gives up ("can't be
                        // reached"). Auth pages return to the default destination
                        // instead of asking to return to themselves.
                        let path_is_auth = {
                            let p = uri.path().trim_end_matches('/').to_lowercase();
                            p.ends_with("/login")
                                || p.ends_with("/signup")
                                || p == "/login"
                                || p == "/signup"
                        };
                        if path_is_auth {
                            return Redirect::to(&login_url).into_response();
                        }
                        return Redirect::to(&format!(
                            "{}?redirect={}",
                            login_url,
                            urlencoding(&return_url)
                        ))
                        .into_response();
                    }
                }
                Err(e) => {
                    warn!("index: Access check failed for bot {}: {}", bot, e);
                }
            }
        }
    }

    let path_lower = path.to_lowercase();

    // Cloud pages are served exclusively on port 4000 — never on the suite port
    if path_lower.starts_with("/cloud/") || path_lower == "/cloud" {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Auth pages are served exclusively on port 5000 — never on the suite port
    if path_lower.starts_with("/auth/") || path_lower == "/auth" {
        return StatusCode::NOT_FOUND.into_response();
    }

    // Check if path contains static asset directories - serve them directly
    if path_lower.contains("/js/")
        || path_lower.contains("/css/")
        || path_lower.contains("/vendor/")
        || path_lower.contains("/assets/")
        || path_lower.contains("/public/")
        || path_lower.contains("/partials/")
        || path_lower.contains("/xrm/")
        || path_lower.contains("/crm/")
        || path_lower.contains("/tasks/")
        || path_lower.contains("/drive/")
        || path_lower.contains("/terminal/")
        || path_lower.contains("/browser/")
        || path_lower.contains("/editor/")
        || path_lower.ends_with(".js")
        || path_lower.ends_with(".css")
        || path_lower.ends_with(".html")
        || path_lower.ends_with(".png")
        || path_lower.ends_with(".jpg")
        || path_lower.ends_with(".jpeg")
        || path_lower.ends_with(".gif")
        || path_lower.ends_with(".svg")
        || path_lower.ends_with(".ico")
        || path_lower.ends_with(".woff")
        || path_lower.ends_with(".woff2")
        || path_lower.ends_with(".ttf")
        || path_lower.ends_with(".eot")
        || path_lower.ends_with(".mp4")
        || path_lower.ends_with(".webm")
        || path_lower.ends_with(".mp3")
        || path_lower.ends_with(".wav")
    {
        let path_parts: Vec<&str> = path.split('/').collect();
        let fs_path = if path_parts.len() > 1 {
            let mut start_idx = 1;

            if known_dirs.contains(&path_parts[1]) {
                if suite_dirs.contains(&path_parts[1]) {
                    format!("suite/{}", path_parts[1..].join("/"))
                } else {
                    path_parts[1..].join("/")
                }
            } else {
                if path_parts.len() > start_idx + 1
                    && known_dirs.contains(&path_parts[start_idx + 1])
                {
                    start_idx += 1;
                }

                path_parts[start_idx..].join("/")
            }
        } else {
            path.to_string()
        };

        // #2904 — reject traversal before any filesystem lookup. `fs_path` is
        // derived from the raw URI path and may carry `..`, absolute prefixes,
        // NUL bytes or percent-encoded traversal a proxy failed to normalize.
        if !crate::ui_server::safe_path::is_safe_relative_path(&fs_path) {
            warn!("index: Rejected unsafe static path: {}", path);
            return StatusCode::BAD_REQUEST.into_response();
        }
        let full_path = get_ui_root().join(&fs_path);

        info!(
            "index: Serving static file: {} -> {:?} (fs_path: {})",
            path, full_path, fs_path
        );

        #[cfg(feature = "embed-ui")]
        {
            let asset_path = fs_path.trim_start_matches('/');
            if let Some(content) = Assets::get(asset_path) {
                let mime = mime_guess::from_path(asset_path).first_or_octet_stream();
                let content_type = crate::ui_server::embedded_content_type(mime.as_ref());
                // #3312 — a suite page served straight from the embedded tree
                // still needs `window.GB_LOGIN_URL` for the session expiry.
                let data = crate::ui_server::html_login_url::inject_for_content_type(
                    mime.as_ref(),
                    content.data.into_owned(),
                );
                return ([(axum::http::header::CONTENT_TYPE, content_type)], data).into_response();
            }
        }

        #[cfg(not(feature = "embed-ui"))]
        {
            // #2904 — canonicalize and verify containment before serving.
            // `canonicalize` collapses `..` and resolves symlinks, so a link
            // inside the UI root that points outside is rejected here.
            let safe_full_path = match crate::ui_server::safe_path::resolve_static_path(
                &get_ui_root(),
                &full_path,
            ) {
                Some(path) => path,
                None => {
                    warn!(
                        "index: Static path outside UI root or missing: {} -> {:?}",
                        path, full_path
                    );
                    return StatusCode::NOT_FOUND.into_response();
                }
            };

            if let Ok(bytes) = tokio::fs::read(&safe_full_path).await {
                let mime = mime_guess::from_path(&safe_full_path).first_or_octet_stream();
                let content_type = if mime.as_ref() == "text/html" {
                    "text/html; charset=utf-8"
                } else {
                    mime.as_ref()
                };
                // #3312 — the login origin rides on every HTML page, never on
                // a script, stylesheet or image.
                let data =
                    crate::ui_server::html_login_url::inject_for_content_type(mime.as_ref(), bytes);
                return (StatusCode::OK, [("content-type", content_type)], data).into_response();
            }
            // Directory index: serve index.html for directories
            if safe_full_path.is_dir() {
                let index_path = safe_full_path.join("index.html");
                if let Ok(bytes) = tokio::fs::read(&index_path).await {
                    let data = crate::ui_server::html_login_url::inject_for_content_type(
                        "text/html; charset=utf-8",
                        bytes,
                    );
                    return (
                        StatusCode::OK,
                        [("content-type", "text/html; charset=utf-8")],
                        data,
                    )
                        .into_response();
                }
            }
        }

        warn!("index: Static file not found: {} -> {:?}", path, full_path);
        return StatusCode::NOT_FOUND.into_response();
    }

    if bot_name.is_none() {
        if let Some(ref host) = domain_resolved_bot {
            if let Some(sub) = platform_subdomain_bot(host) {
                bot_name = Some(sub);
            } else if let Some(resolved) = resolve_bot_from_host(&state, host).await {
                bot_name = Some(resolved);
            }
        }
    }

    info!(
        "index: Extracted bot_name: {:?} from path: {}",
        bot_name, path
    );
    serve_suite_impl(&state, bot_name, headers.clone()).await
}

#[cfg(test)]
mod templates_redirect_tests {
    use super::templates_redirect_target;

    #[test]
    fn a_saved_template_link_keeps_the_template_and_mode() {
        assert_eq!(
            templates_redirect_target(Some("template=tpl-4&mode=preview")),
            "/campaigns?tab=templates&template=tpl-4&mode=preview"
        );
        assert_eq!(
            templates_redirect_target(Some("template_id=abc")),
            "/campaigns?tab=templates&template=abc"
        );
    }

    #[test]
    fn the_redirect_drops_unrelated_and_unsafe_values() {
        assert_eq!(templates_redirect_target(None), "/campaigns?tab=templates");
        assert_eq!(
            templates_redirect_target(Some("utm=x&template=<script>")),
            "/campaigns?tab=templates"
        );
    }

    #[test]
    fn a_percent_encoded_id_survives_the_redirect() {
        assert_eq!(
            templates_redirect_target(Some("id=a%20b&template=later")),
            "/campaigns?tab=templates&template=a%20b"
        );
    }
}

mod serve_suite;
pub use serve_suite::*;
