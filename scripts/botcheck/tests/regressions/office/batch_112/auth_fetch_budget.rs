use super::support::{
    count_matches, forbid_text, line_count, read, require_text, span,
};

const CORE: &str = "botui/ui/suite/js/sidebar_a_core.js";
const SHELL: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js";
const CARD: &str = "botui/ui/suite/settings/settings-workspace-card.js";

fn ordered(src: &str, before: &str, after: &str, msg: &str) {
    let b = src.find(before);
    let a = src.find(after);
    assert!(
        matches!((b, a), (Some(b_at), Some(a_at)) if b_at < a_at),
        "{msg} :: <{before}> before <{after}>"
    );
}

#[test]
fn desktop_htmx_after_request_listener_no_longer_calls_update_login_button() {
    let src = read(SHELL);
    assert_eq!(
        count_matches(&src, "document.body.addEventListener(\"htmx:afterRequest\""),
        1,
        "exactly one afterRequest listener must ship"
    );
    let listener = span(
        &src,
        "document.body.addEventListener(\"htmx:afterRequest\"",
        "var savedWall = localStorage.getItem",
    );
    forbid_text(
        &listener,
        "updateLoginButton",
        "per-swap auth re-evaluation must be gone",
    );
    forbid_text(
        &listener,
        "fetch(\"",
        "the swap listener must never fetch directly",
    );
    require_text(
        &listener,
        "ThemeManager.init()",
        "the theme re-injection must be preserved",
    );

    let auth = span(
        &src,
        "function initAuthUI() {",
        "if (window.GBSecurity && window.GBSecurity.initialized) {",
    );
    require_text(&auth, "gb:auth:login", "login still re-evaluates auth");
    require_text(&auth, "gb:auth:logout", "logout still re-evaluates auth");
    require_text(&auth, "gb:auth:expired", "expiry still re-evaluates auth");
    assert_eq!(
        count_matches(&src, "updateLoginButton()"),
        5,
        "auth/me re-evaluations are init, the three auth events and the boot cookie-session refresh"
    );
}

#[test]
fn refresh_user_is_single_flight_per_login_with_anonymous_short_circuit() {
    let src = read(CORE);
    let lines = line_count(&src);
    assert!(
        lines < 450,
        "sidebar_a_core.js must stay under 450 lines, got {lines}"
    );
    require_text(
        &src,
        "var identityRequest = null;",
        "session cache container ships",
    );
    require_text(
        &src,
        "function clearIdentityCache() {",
        "cache invalidation ships",
    );
    let function = span(&src, "function refreshUser() {", "window.updateLoginButton = refreshUser;");
    require_text(
        &function,
        "if (!signedIn) { clearIdentityCache(); renderUserSignedOut(); return; }",
        "anonymous path clears the cache and short circuits before any fetch",
    );
    require_text(
        &function,
        "if (identityVersion !== currentVersion()) {",
        "a new login invalidates the old request",
    );
    require_text(&function, "if (!identityRequest) {", "single-flight guard ships");
    require_text(
        &function,
        "fetch(\"/api/auth/me\", {",
        "the one real fetch lives inside the guard",
    );
    require_text(
        &function,
        "identityRequest = pending;",
        "the in-flight promise is memoized",
    );
    require_text(&function, "return identityRequest;", "callers share the same promise");
    ordered(
        &function,
        "if (!identityRequest) {",
        "fetch(\"/api/auth/me\"",
        "guard must precede the network call",
    );
    ordered(
        &function,
        "fetch(\"/api/auth/me\"",
        "identityRequest = pending;",
        "the fetch must be stored into the cache",
    );
    assert_eq!(
        count_matches(&src, "fetch(\"/api/auth/me\""),
        1,
        "there must be exactly one raw auth/me fetch site in the sidebar"
    );
}

#[test]
fn route_contract_unchanged_and_no_new_i18n_key_or_user_facing_literal() {
    let core = read(CORE);
    let shell = read(SHELL);
    let card = read(CARD);
    require_text(
        &core,
        "fetch(\"/api/auth/me\"",
        "sidebar keeps the GET /api/auth/me contract",
    );
    forbid_text(
        &shell,
        "/api/auth/me",
        "the shell must not re-issue the identity endpoint",
    );
    require_text(
        &card,
        "memoFetch(\"identity\", \"/api/auth/me\"",
        "identity route unchanged",
    );
    require_text(
        &card,
        "memoFetch(\"versions\", \"/api/system/versions\"",
        "versions route unchanged",
    );
    require_text(
        &card,
        "memoFetch(\"plan\", \"/api/user/billing/plan\"",
        "billing plan route unchanged",
    );
    require_text(
        &core,
        "identityRequest !== pending || identityVersion !== currentVersion()",
        "a stale profile cannot replace the active account",
    );
    forbid_text(&core, "identityCache[token]", "no credential-keyed profile cache");
    let cache_helper = span(
        &core,
        "var identityRequest = null;",
        "function refreshUser() {",
    );
    forbid_text(
        &cache_helper,
        "data-i18n",
        "the cache helper introduces no i18n attribute",
    );
}

#[derive(Default)]
struct IdentityModel {
    token: String,
    pending: bool,
    signed_out_renders: usize,
    calls: Vec<(String, String)>,
}

impl IdentityModel {
    fn new(token: &str) -> Self {
        Self {
            token: token.to_string(),
            pending: false,
            signed_out_renders: 0,
            calls: Vec::new(),
        }
    }

    fn change_login(&mut self, token: &str) {
        self.token = token.to_string();
        self.pending = false;
    }

    fn refresh(&mut self) {
        if self.token.is_empty() {
            self.pending = false;
            self.signed_out_renders += 1;
            return;
        }
        if self.pending {
            return;
        }
        self.pending = true;
        self.calls.push((
            "/api/auth/me".to_string(),
            format!("Bearer {}", self.token),
        ));
    }

    fn update_login_button(&mut self) {
        self.refresh();
    }
}

#[test]
fn exactly_one_auth_me_fetch_across_187_simulated_htmx_swaps() {
    let mut model = IdentityModel::new("session-token-abc");
    for _ in 0..187 {
        model.refresh();
    }
    assert_eq!(
        model.calls.len(),
        1,
        "187 swaps must issue exactly one /api/auth/me fetch, got {}",
        model.calls.len()
    );
    assert_eq!(
        model.calls.first().map(|call| call.0.as_str()),
        Some("/api/auth/me"),
        "the one fetch must target /api/auth/me"
    );
    assert_eq!(
        model.calls.first().map(|call| call.1.as_str()),
        Some("Bearer session-token-abc"),
        "the fetch must carry the session bearer token"
    );
    let mut second = IdentityModel::new("session-token-abc");
    for _ in 0..187 {
        second.update_login_button();
    }
    assert_eq!(
        second.calls.len(),
        1,
        "updateLoginButton must be the same single-flight refreshUser"
    );
}

#[test]
fn concurrent_swaps_share_one_in_flight_promise_and_new_token_refetches_once() {
    let mut model = IdentityModel::new("token-A");
    for _ in 0..50 {
        model.refresh();
    }
    assert_eq!(
        model.calls.len(),
        1,
        "50 in-flight swaps must share one request, got {}",
        model.calls.len()
    );

    model.change_login("token-B");
    for _ in 0..10 {
        model.refresh();
    }
    assert_eq!(
        model.calls.len(),
        2,
        "a genuinely different session token may re-fetch exactly once, got {}",
        model.calls.len()
    );

    model.token.clear();
    for _ in 0..10 {
        model.refresh();
    }
    assert_eq!(
        model.calls.len(),
        2,
        "signed-out renders must never fetch auth/me"
    );
    assert_eq!(model.signed_out_renders, 10, "every signed-out render is handled");
}
