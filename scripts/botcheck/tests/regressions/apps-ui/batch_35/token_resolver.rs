use crate::batch_35::support::{read, root};
use regex::Regex;
use std::fs;
use std::path::Path;

const TOKEN_KEY: &str = "(?:gb-access-token|gb-ws-token|management_token|gb-refresh-token|token|id_token|gb_token)";

const DELEGATING: &[&str] = &[
    "botui/ui/suite/js/api-client.js",
    "botui/ui/suite/js/gb-app-kit.js",
    "botui/ui/suite/js/htmx-auth.js",
];

const STORAGE: &str = "botui/ui/suite/js/security-bootstrap/01a_token_storage.js";
const RESOLVER: &str = "botui/ui/suite/js/security-bootstrap/01_tokens.js";
const SHARED_ONLY: &[&str] = &[
    "botui/ui/suite/js/security-bootstrap/01_tokens.js",
    "botui/ui/suite/js/security-bootstrap/02_interceptors.js",
    "botui/ui/suite/js/security-bootstrap/99_init.js",
];

fn storage_read_regex() -> Regex {
    let pattern = format!(
        r#"(?:local|session)Storage\s*\.\s*getItem\s*\(\s*["']{}["']"#,
        TOKEN_KEY
    );
    match Regex::new(&pattern) {
        Ok(regex) => regex,
        Err(error) => {
            assert!(false, "token read regex: {error}");
            loop {}
        }
    }
}

fn token_reads(text: &str) -> Vec<String> {
    storage_read_regex()
        .find_iter(text)
        .map(|found| found.as_str().to_string())
        .collect()
}

fn regex_matches(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(regex) => regex.is_match(text),
        Err(error) => {
            assert!(false, "regex {pattern}: {error}");
            false
        }
    }
}

fn relative_js_files(dir: &Path, prefix: &str) -> Vec<String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", dir.display());
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                assert!(false, "dir entry: {error}");
                continue;
            }
        };
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "vendor" || name == "tests" {
            continue;
        }
        let relative = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        let full = entry.path();
        if full.is_dir() {
            found.extend(relative_js_files(&full, &relative));
        } else if name.ends_with(".js") {
            found.push(relative);
        }
    }
    found
}

fn suite_js_relative_path(relative: &str) -> String {
    format!("botui/ui/suite/js/{relative}")
}

fn check(condition: bool, label: &str) {
    assert!(condition, "{label}");
}

#[test]
fn detector_recognises_new_credential_lookups() {
    let local = r#"var t = localStorage.getItem("gb-access-token");"#;
    check(token_reads(local).len() == 1, "detects localStorage lookup");
    let session = r#"window.sessionStorage.getItem("gb-ws-token")"#;
    check(token_reads(session).len() == 1, "detects sessionStorage lookup");
}

#[test]
fn delegating_modules_ask_shared_resolver_and_never_read_storage() {
    for rel in DELEGATING {
        let text = read(rel);
        let hits = token_reads(&text);
        check(hits.is_empty(), &format!("#3670 {rel} delegates instead of reading token storage (found {})", hits.join(", ")));
        check(regex_matches(r"\.getToken\s*\(", &text), &format!("#3670 {rel} asks shared resolver"));
    }
}

#[test]
fn shared_bootstrap_modules_delegate_to_the_one_resolver() {
    for rel in SHARED_ONLY {
        let hits = token_reads(&read(rel));
        check(hits.is_empty(), &format!("#3670 {rel} has no independent credential lookup (found {})", hits.join(", ")));
    }
    check(read(RESOLVER).contains("tokenStorage"), "#3670 resolver delegates storage access");
    for rel in SHARED_ONLY.iter().filter(|rel| **rel != RESOLVER) {
        let text = read(rel);
        check(
            regex_matches(r"GBSecurity\.getToken|\.getToken\s*\(", &text),
            &format!("#3670 {rel} routes through GBSecurity.getToken"),
        );
    }
}

#[test]
fn error_reporting_keeps_credentials_and_raw_browser_context_out_of_telemetry() {
    let text = read("botui/ui/suite/js/error-reporter.js");
    check(token_reads(&text).is_empty(), "error reporting uses cookies");
    for forbidden in [
        "headers.Authorization",
        "window.location.href",
        "error.message",
        "error.stack",
        "navigator.userAgent",
        "event.reason",
        "event.filename",
        "event.message",
    ] {
        check(!text.contains(forbidden), &format!("reporter must omit {forbidden}"));
    }
    for required in ["credentials: 'same-origin'", "referrerPolicy: 'no-referrer'", "redirect: 'error'"] {
        check(text.contains(required), &format!("reporter requires {required}"));
    }
}

#[test]
fn session_fetch_checks_the_destination_before_attaching_credentials() {
    let text = read(RESOLVER);
    let (_, fetch) = text.split_once("fetch: function (input, init)").expect("GBSession.fetch");
    let (before_token, retry) = fetch.split_once("var token = this.token()").expect("token lookup");
    for guard in [
        "url.origin !== window.location.origin",
        "url.username || url.password",
        "input = url.href",
        r#"options.mode = "same-origin""#,
    ] {
        check(before_token.contains(guard), &format!("session request requires {guard}"));
    }
    check(retry.contains("input.bodyUsed"), "consumed requests are never replayed");
    let (guards, _) = retry.split_once("var retry = Object.assign").expect("retry");
    for guard in ["!userId", "auth?.user_id !== userId", "auth.bot_id !== botId",
                  "self._probeBot !== botName", "self.auth !== auth", "!self.isAuthenticated()"] {
        check(guards.contains(guard), &format!("reject stale 401 before replay: {guard}"));
    }
    check(retry.contains("freshCsrf = GBSecurity.getCsrfToken()"), "retry renews CSRF");
    check(retry.contains(r#"retryHeaders.delete("X-CSRF-Token")"#), "retry drops stale nonce");
}

#[test]
fn bootstrap_keeps_new_credentials_in_memory() {
    for path in [RESOLVER, STORAGE] {
        let text = read(path);
        check(
            !regex_matches(r"\.setItem\s*\(\s*AUTH_KEYS\.", &text),
            &format!("{path} must not persist credentials"),
        );
    }
    let storage = read(STORAGE);
    let (_, clear) = storage.split_once("clearReadable: function").expect("clearReadable");
    for key in ["gb-ws-token", "management_token", "token", "id_token", "gb_token"] {
        check(clear.contains(&format!("\"{key}\"")), &format!("clear legacy {key}"));
    }
}

#[test]
fn credentials_cannot_be_restored_by_stale_responses() {
    let text = read(RESOLVER);
    let (_, refresh) = text.split_once("refreshTokenFromStorage: async").expect("refresh");
    let (refresh, logout) = refresh.split_once("clearTokens: function").expect("logout");
    check(refresh.matches("version !== S._credentialVersion").count() == 2,
          "guard refresh after both fetch and parsing");
    check(logout.contains("S._credentialVersion++"), "logout invalidates pending requests");
    check(logout.contains("N.tokenStorage.clearReadable()"), "logout clears legacy aliases");
    check(read(STORAGE).matches("if (S._credentialVersion) return null").count() == 4,
          "old storage cannot override a new or cleared session");
}

#[test]
fn fetch_interceptor_normalizes_credentials_and_limits_unauthorized_events() {
    let text = read("botui/ui/suite/js/security-bootstrap/02_interceptors.js");
    for required in [
        "init.headers = new Headers(",
        r#"init.headers.delete("Authorization")"#,
        r#"init.headers.delete("X-Session-ID")"#,
        r#"init.headers.delete("X-CSRF-Token")"#,
        r#"init.mode = "same-origin""#,
        "sameOrigin && response.status === 401",
    ] {
        check(text.contains(required), &format!("fetch interceptor requires {required}"));
    }
    check(!text.contains("fetch intercepted:"), "no raw fetch URL logging");
}

#[test]
fn xhr_reuse_resets_headers_and_uses_shared_csrf() {
    let text = read("botui/ui/suite/js/security-bootstrap/99_init.js");
    for required in [
        "this._gbHeaders = Object.create(null)",
        "self.buildAuthHeaders({})",
        "!headers[name.toLowerCase()]",
        "!this._gbSkipAuth && self.isSameOrigin(this._gbUrl)",
    ] {
        check(text.contains(required), &format!("XHR requires {required}"));
    }
    check(!text.contains("toLowerCase()] = value"), "only track header presence");
}

#[test]
fn browser_interactions_render_text_only() {
    let text = read("botui/ui/suite/js/browser.js");
    check(text.contains("details.textContent = action.selector"), "recorded action text");
    check(!text.contains(".innerHTML"), "browser actions and session labels stay plain text");
}

#[test]
fn sidebar_profile_fields_are_rendered_as_text() {
    let text = read("botui/ui/suite/js/sidebar_a_core.js");
    check(text.contains("address.textContent = email"), "email is a text node");
    check(text.contains("header.append(displayName,"), "display name is a text node");
    check(text.contains("avatar.textContent = initial"), "initial is a text node");
    check(!text.contains("atob("), "the server supplies the displayed identity");
}

#[test]
fn conversation_history_drops_late_pages_on_identity_change() {
    let history = read("botui/ui/suite/js/sidebar-convos.js");
    let events = read("botui/ui/suite/js/sidebar_b_events.js");
    check(history.contains("mod.historyVersion++"), "history invalidation");
    check(history.matches("version !== mod.historyVersion").count() >= 3, "late history pages");
    check(events.contains("gb:session:cleared"), "clear history on logout");
    check(events.contains("gb-bot-changed"), "clear history on bot change");
}

#[test]
fn conversation_grants_stay_in_memory_and_out_of_history_urls() {
    for path in [
        "botui/ui/suite/chat/chat-session.js",
        "botui/ui/suite/chat/modules/multichat/04_socket.js",
        "botui/ui/suite/js/sidebar-convos-lock.js",
    ] {
        let text = read(path);
        check(!text.contains("unlock_token="), "keep grants out of URLs");
        check(!text.contains("gb-unlock:"), "keep grants out of storage");
        check(text.contains("readMessages"), "use shared history request");
    }
    let lock = read("botui/ui/suite/js/sidebar-convos-lock.js");
    check(lock.contains("X-GB-Conversation-Grant"), "use the grant header");
    check(lock.contains("gb:session:cleared"), "revoke grants on logout");
}

#[test]
fn chat_boot_does_not_import_or_persist_url_credentials() {
    let text = read("botui/ui/suite/chat/chat-init_a.js");
    check(token_reads(&text).is_empty(), "chat boot uses the shared token resolver");
    check(text.contains("cleanUrl.searchParams.delete(key)"), "drop credential parameters");
    check(!text.contains("setTokens("), "no sign-in through chat URLs");
    check(!text.contains("encodeURIComponent(window.location.href)"), "clean return URL");
    check(!text.contains(r#"setItem("gb-access-token""#), "no token persistence");
}

#[test]
fn chat_socket_keeps_credentials_out_of_urls() {
    let text = read("botui/ui/suite/chat/chat-websocket_b.js");
    check(token_reads(&text).is_empty(), "no independent credential reads");
    check(!text.contains("token="), "no credential in the socket URL");
}

#[test]
fn voice_socket_keeps_credentials_out_of_urls() {
    let text = read("botui/ui/suite/chat/modules/76_voice_duplex_a.js");
    check(token_reads(&text).is_empty(), "no independent credential reads");
    check(!text.contains("token="), "no credential in the socket URL");
}

#[test]
fn shared_storage_keeps_legacy_fallbacks_and_is_the_only_sanctioned_reader() {
    let storage_text = read(STORAGE);
    let storage_keys = token_reads(&storage_text);
    for key in [
        "gb-access-token", "gb-ws-token", "management_token", "token", "id_token", "gb_token",
    ] {
        let needle = format!("\"{key}\"");
        check(
            storage_keys.iter().any(|hit| hit.contains(needle.as_str())),
            &format!("#3670 shared resolver keeps legacy fallback {key}"),
        );
    }
    let suite_js = root().join("botui/ui/suite/js");
    let readers: Vec<(String, Vec<String>)> = relative_js_files(&suite_js, "")
        .into_iter()
        .map(|rel| {
            let path = suite_js_relative_path(&rel);
            let hits = token_reads(&read(&path));
            (rel, hits)
        })
        .filter(|entry| !entry.1.is_empty())
        .collect();
    let unsanctioned: Vec<String> = readers
        .iter()
        .filter(|entry| entry.0.as_str() != "security-bootstrap/01a_token_storage.js")
        .map(|entry| entry.0.clone())
        .collect();
    check(
        unsanctioned.is_empty(),
        &format!("#3670 no new independent credential lookup: {}", unsanctioned.join(", ")),
    );
    let canonical = readers
        .iter()
        .filter(|entry| entry.0.as_str() == "security-bootstrap/01a_token_storage.js")
        .count();
    check(canonical == 1, "#3670 shared storage module is the one sanctioned token-key reader");
}
