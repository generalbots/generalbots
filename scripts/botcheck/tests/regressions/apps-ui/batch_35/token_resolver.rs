use crate::batch_35::support::{read, root};
use regex::Regex;
use std::fs;
use std::path::Path;

const TOKEN_KEY: &str = concat!(
    "(?:gb-access-token|gb_access_token|access_token|gb-ws-token|management_token|",
    "gb-refresh-token|refresh_token|token|id_token|gb_token)"
);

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
        concat!(
            r#"(?:localStorage|sessionStorage|storage)\s*\.\s*(?:getItem|setItem)\s*\(\s*"#,
            r#"(?:["']{}["']|(?:AUTH(?:_STORAGE)?_KEYS|KEYS)\.(?:TOKEN|ACCESS_TOKEN|REFRESH(?:_TOKEN)?)\b)"#,
        ),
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

fn suite_sources(dir: &Path, prefix: &str) -> Vec<String> {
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
        if full.is_symlink() {
            continue;
        }
        if full.is_dir() {
            found.extend(suite_sources(&full, &relative));
        } else if name.ends_with(".js") || name.ends_with(".html") {
            found.push(relative);
        }
    }
    found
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
    let named = "storage.setItem(AUTH_STORAGE_KEYS.ACCESS_TOKEN, token)";
    check(token_reads(named).len() == 1, "detects named credential writes");
    let refresh = "sessionStorage.getItem(AUTH_KEYS.REFRESH_TOKEN)";
    check(token_reads(refresh).len() == 1, "detects named refresh reads");
    check(token_reads("localStorage.getItem(KEYS.TOKEN_EXPIRES)").is_empty(), "expiry is metadata");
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
fn session_fetch_checks_the_destination_before_attaching_credentials() -> Result<(), &'static str> {
    let text = read(RESOLVER);
    let (_, fetch) = text.split_once("fetch: function (input, init)").ok_or("GBSession.fetch")?;
    let (before_token, retry) = fetch.split_once("var token = this.token()").ok_or("token lookup")?;
    for guard in [
        "url.origin !== window.location.origin",
        "url.username || url.password",
        "input = url.href",
        r#"options.mode = "same-origin""#,
    ] {
        check(before_token.contains(guard), &format!("session request requires {guard}"));
    }
    check(retry.contains("input.bodyUsed"), "consumed requests are never replayed");
    let (guards, _) = retry.split_once("var retry = Object.assign").ok_or("retry")?;
    for guard in ["!userId", "auth?.user_id !== userId", "auth.bot_id !== botId",
                  "self._probeBot !== botName", "self.auth !== auth", "!self.isAuthenticated()"] {
        check(guards.contains(guard), &format!("reject stale 401 before replay: {guard}"));
    }
    check(retry.contains("freshCsrf = GBSecurity.getCsrfToken()"), "retry renews CSRF");
    check(retry.contains(r#"retryHeaders.delete("X-CSRF-Token")"#), "retry drops stale nonce");
    Ok(())
}

#[test]
fn bootstrap_keeps_new_credentials_in_memory() -> Result<(), &'static str> {
    for path in [RESOLVER, STORAGE] {
        let text = read(path);
        check(
            !regex_matches(r"\.setItem\s*\(\s*AUTH_KEYS\.", &text),
            &format!("{path} must not persist credentials"),
        );
    }
    let storage = read(STORAGE);
    let (_, clear) = storage.split_once("clearReadable: function").ok_or("clearReadable")?;
    for key in ["gb-ws-token", "management_token", "token", "id_token", "gb_token"] {
        check(clear.contains(&format!("\"{key}\"")), &format!("clear legacy {key}"));
    }
    Ok(())
}

#[test]
fn credentials_cannot_be_restored_by_stale_responses() -> Result<(), &'static str> {
    let text = read(RESOLVER);
    let (_, refresh) = text.split_once("refreshTokenFromStorage: async").ok_or("refresh")?;
    let (refresh, logout) = refresh.split_once("clearTokens: function").ok_or("logout")?;
    check(refresh.matches("version !== S._credentialVersion").count() == 2,
          "guard refresh after both fetch and parsing");
    check(logout.contains("S._credentialVersion++"), "logout invalidates pending requests");
    check(logout.contains("N.tokenStorage.clearReadable()"), "logout clears legacy aliases");
    check(read(STORAGE).matches("if (S._credentialVersion) return null").count() == 4,
          "old storage cannot override a new or cleared session");
    Ok(())
}

#[test]
fn session_expiry_cannot_redirect_a_replacement_login() {
    let bootstrap = read("botui/ui/suite/js/security-bootstrap/99_init.js");
    check(bootstrap.contains("pendingExpiry !== expiry"), "one expiry completion");
    check(bootstrap.contains("N.GBSession.credentialVersion() !== version"), "check expiry owner");
    check(bootstrap.contains("target.hash = \"\""), "omit private fragments");
    check(bootstrap.contains("target.searchParams.delete(key)"), "drop query credentials");
    check(!bootstrap.contains("encodeURIComponent(window.location.href)"), "never forward the raw URL");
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
fn htmx_auth_checks_both_request_and_response_origins() {
    let hook = read("botui/ui/suite/js/htmx-auth.js");
    let bootstrap = read("botui/ui/suite/js/security-bootstrap/02_interceptors.js");
    check(hook.contains("url.origin !== window.location.origin"), "ignore foreign HTMX paths");
    check(bootstrap.contains("!self.isSameOrigin(event.detail.path)"), "scope session headers");
    check(bootstrap.contains("self.isSameOrigin(xhr.responseURL)"), "scope 401 handling");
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
    let tab = read("botui/ui/suite/chat/modules/multichat/04_socket.js");
    let session = read("botserver/src/core/bot/ws/session.rs");
    check(session.contains(r#""account_id": account_id"#), "send the verified account separately");
    for source in [&text, &tab] {
        check(source.contains("account !== (data.account_id ?? null)"), "match verified OIDC subjects");
        check(!source.contains("__GB_SESSION__.user_id !== data.user_id"), "chat UUID may differ");
    }
    check(text.contains("ChatState.pendingSocket = new WebSocket(url)"), "hide unverified sockets");
    check(!text.contains("ChatState.ws = new WebSocket(url)"), "publish after welcome only");
    check(text.contains("ChatState.pendingSocket !== ws || !data.session_id"), "bind exactly once");
    check(text.contains("composer && !composer.value && q"), "preserve existing drafts");
    check(!text.contains("sendMessage(q)"), "URL prompts require review");
    for guard in ["flushQueued(data)", "payload.session_id !== welcome.session_id",
                  "payload.bot_id !== welcome.bot_id", "payload.user_id !== welcome.user_id",
                  "seq !== chatDialSeq || ChatState.ws !== ws", "queued.slice(index)"] {
        check(text.contains(guard), &format!("reconnect guard missing: {guard}"));
    }
    check(token_reads(&text).is_empty(), "no independent credential reads");
    check(!text.contains("token="), "no credential in the socket URL");
}

#[test]
fn voice_socket_keeps_credentials_out_of_urls() {
    let text = read("botui/ui/suite/chat/modules/76_voice_duplex_a.js");
    check(token_reads(&text).is_empty(), "no independent credential reads");
    check(!text.contains("token="), "no credential in the socket URL");
    check(text.contains("_I.websocketUrl = websocketUrl;"), "export the private URL helper");
    let client = read("botui/ui/suite/chat/modules/76_voice_duplex_b.js");
    check(client.contains("new WebSocket(_I.websocketUrl())"), "connect using the shared URL");
    check(client.contains("socket !== d.ws"), "ignore events from a previous socket");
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
    let files = suite_sources(&root().join("botui/ui/suite"), "botui/ui/suite");
    let pattern = storage_read_regex();
    for required in [STORAGE, "botui/ui/suite/partials/minibar.html", "botui/ui/suite/meet/modules/70_state.js"] {
        check(files.iter().any(|name| name == required), &format!("missing source {required}"));
    }
    for path in files {
        if path != STORAGE {
            check(!pattern.is_match(&read(&path)), &format!("#3670 independent credential lookup in {path}"));
        }
    }
}

#[test]
fn chat_modules_use_shared_credential_storage() {
    let files = suite_sources(&root().join("botui/ui/suite/chat"), "");
    check(files.iter().any(|name| name == "chat-state.js"), "chat tree was read");
    let pattern = storage_read_regex();
    for relative in files {
        let path = format!("botui/ui/suite/chat/{relative}");
        let text = read(&path);
        check(!pattern.is_match(&text), &format!("#3670 independent token read in {path}"));
        check(!text.contains("management_token="), &format!("direct cookie read in {path}"));
    }
}

#[test]
fn chat_memory_and_job_controls_do_not_outlive_their_owner() {
    let jobs = read("botui/ui/suite/chat/modules/23_autotasks.js");
    let chat = read("botui/ui/suite/chat/modules/50_memory.js");
    let settings = read("botui/ui/suite/settings/settings-memory.js");
    for source in [&chat, &settings, &jobs] {
        check(source.contains("gb:session:cleared"), "clear on session loss");
        check(source.contains("gb:auth:logout"), "clear on logout");
    }
    check(!jobs.contains(".innerHTML"), "job names and ids stay out of markup");
    check(jobs.contains("owner !== AT.state.bySession"), "ignore old polling results");
    check(chat.contains("request !== revision || active !== scope()"), "reject stale facts");
    check(chat.contains("entry.bot_id !== bot"), "filter facts by bot");
    for source in [&chat, &settings] {
        check(!source.contains("localStorage.setItem"), "no plaintext memory cache");
        check(source.contains("?scope="), "delete only the selected memory");
    }
    check(settings.contains("previous_scope:"), "scope changes update the original row");
    check(settings.contains("if (!ok || busy || active !== owner()"), "bind confirmation to login");
}

#[test]
fn chat_tabs_require_live_ownership_for_restores_and_sends() {
    let tabs = read("botui/ui/suite/chat/modules/20_tabs_render.js");
    let state = read("botui/ui/suite/chat/modules/multichat/01_state.js");
    let socket = read("botui/ui/suite/chat/modules/multichat/04_socket.js");
    let send = read("botui/ui/suite/chat/modules/multichat/05_send.js");
    for source in [&tabs, &state] {
        check(source.contains("gb:auth:logout"), "clear tab ownership at logout");
        check(source.contains("gb:session:cleared"), "clear tabs on session loss");
    }
    check(tabs.contains("if (active !== owner()) return;"), "ignore stale server restores");
    check(!state.contains("scrollback: t.scrollback"), "never persist message bodies");
    check(!state.contains("saved.scrollback"), "ignore older message caches");
    check(socket.contains("data.session_id !== sessionId"), "validate welcome conversation");
    check(socket.contains("t.wsGeneration !== generation || owner() !== active"), "reject stale history");
    check(send.contains("t.ws !== t.boundSocket"), "wait for the verified socket");
    check(send.contains("original.tab === t"), "do not retry into a replacement tab");
    check(send.contains("original.owner === MC.socketOwner()"), "bind attachment reads to the login");
}

#[test]
fn duplex_playback_deadline_includes_the_output_buffer() {
    let audio = read("botui/ui/suite/chat/modules/76_voice_duplex_audio.js");
    let duplex = read("botui/ui/suite/chat/modules/76_voice_duplex_b.js");
    check(duplex.contains("if (remaining > 0)"), "poll only until playback has drained");
    check(
        audio.contains("Math.max(0, (a.playAt - a.playCtx.currentTime) * 1000 + 80)"),
        "the deadline must reach zero to leave the speaking state",
    );
}
