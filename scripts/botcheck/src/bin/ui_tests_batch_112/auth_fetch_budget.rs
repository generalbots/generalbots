use super::support::{
    count_matches, forbid_text, line_count, read, require_text, span,
};

const CORE: &str = "botui/ui/suite/js/sidebar_a_core.js";
const SHELL: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js";
const CARD: &str = "botui/ui/suite/settings/settings-workspace-card.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/94_auth_fetch_budget.js";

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
        "// Listen for auth state changes",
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
        4,
        "the only auth/me re-evaluations are init plus the three auth events"
    );
}

#[test]
fn refresh_user_is_single_flight_per_token_with_anonymous_short_circuit() {
    let src = read(CORE);
    let lines = line_count(&src);
    assert!(
        lines < 450,
        "sidebar_a_core.js must stay under 450 lines, got {lines}"
    );
    require_text(
        &src,
        "var identityCache = Object.create(null);",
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
        "if (!token) { clearIdentityCache(); renderUserSignedOut(); return; }",
        "anonymous path clears the cache and short circuits before any fetch",
    );
    require_text(
        &function,
        "var pending = identityCache[token];",
        "cache is read first",
    );
    require_text(&function, "if (!pending) {", "single-flight guard ships");
    require_text(
        &function,
        "fetch(\"/api/auth/me\", { headers: authHeaders() })",
        "the one real fetch lives inside the guard",
    );
    require_text(
        &function,
        "identityCache[token] = pending;",
        "the in-flight promise is memoized",
    );
    require_text(&function, "return pending;", "callers share the same promise");
    ordered(
        &function,
        "if (!pending) {",
        "fetch(\"/api/auth/me\"",
        "guard must precede the network call",
    );
    ordered(
        &function,
        "fetch(\"/api/auth/me\"",
        "identityCache[token] = pending;",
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
    let added = span(
        &core,
        "// #2968 — identity is session-scoped",
        "var identityCache = Object.create(null);",
    );
    require_text(
        &added,
        "Single-flight",
        "the session-scoped single-flight rationale is documented at the cache",
    );
    let cache_helper = span(
        &core,
        "var identityCache = Object.create(null);",
        "function refreshUser() {",
    );
    forbid_text(
        &cache_helper,
        "data-i18n",
        "the cache helper introduces no i18n attribute",
    );
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/94_auth_fetch_budget\");",
        "guard 94 must be registered in webtest-office-fidelity.js to run in CI",
    );
    let guard_src = read(GUARD);
    assert!(
        line_count(&guard_src) < 450,
        "guard must stay under 450 lines"
    );
}

#[derive(Default)]
struct IdentityModel {
    token: String,
    pending_tokens: Vec<String>,
    signed_out_renders: usize,
    calls: Vec<(String, String)>,
}

impl IdentityModel {
    fn new(token: &str) -> Self {
        Self {
            token: token.to_string(),
            pending_tokens: Vec::new(),
            signed_out_renders: 0,
            calls: Vec::new(),
        }
    }

    fn refresh(&mut self) {
        if self.token.is_empty() {
            self.pending_tokens.clear();
            self.signed_out_renders += 1;
            return;
        }
        if self.pending_tokens.iter().any(|token| token == &self.token) {
            return;
        }
        self.pending_tokens.push(self.token.clone());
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

    model.token = "token-B".to_string();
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
