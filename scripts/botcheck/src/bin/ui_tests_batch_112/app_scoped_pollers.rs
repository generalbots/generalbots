use super::support::{count_matches, forbid_text, line_count, read, require_text, span};

const AUTO_RENDER: &str = "botui/ui/suite/automations/automations-render.js";
const CHAT_BROWSER: &str = "botui/ui/suite/chat/modules/60_computer_use.js";
const CHAT_TERMINAL: &str = "botui/ui/suite/chat/modules/61_terminal_use.js";
const RBAC_ROUTES: &str =
    "botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/92_app_scoped_pollers.js";

#[test]
fn automations_timers_are_owned_by_gb_app_lifecycle() {
    let src = read(AUTO_RENDER);
    assert!(
        src.len() > 8000,
        "non-vacuity: automations-render.js is the shipped module, not a stub"
    );
    require_text(
        &src,
        "if (window.GBAppLifecycle) window.GBAppLifecycle.begin(\"automations\");",
        "the app must announce its lifecycle bucket on init",
    );
    require_text(
        &src,
        "AutoState.pollTimer = window.GBAppLifecycle.interval(\"automations\", poll, 15000);",
        "the 15s schedules poll must be a lifecycle-owned timer",
    );
    require_text(
        &src,
        "window.GBAppLifecycle.interval(\"automations\", tickElapsedTimers, 1000);",
        "the 1s elapsed ticker must also be lifecycle-owned",
    );
    require_text(
        &src,
        "if (window.GBAppLifecycle) window.GBAppLifecycle.end(\"automations\");",
        "re-arming must tear the previous bucket down",
    );
    forbid_text(
        &src,
        "setInterval(loadSchedulesAndRender, 15000)",
        "the leaked global timer is gone",
    );
    require_text(
        &src,
        "} else {\n        AutoState.pollTimer = setInterval(poll, 15000);",
        "any raw fallback timer must still route through the owning-app gate",
    );
    assert_eq!(
        count_matches(&src, "GBAppLifecycle.interval(\"automations\""),
        2,
        "exactly two timers may be registered for the automations app"
    );
}

#[test]
fn no_automations_request_can_fire_outside_owning_app() {
    let src = read(AUTO_RENDER);
    require_text(
        &src,
        "function autoAppActive()",
        "the owning-app predicate must exist",
    );
    let active = span(&src, "function autoAppActive() {", "\n}");
    require_text(
        &active,
        "document.getElementById(\"automations-app\")",
        "the predicate must resolve the automations app root",
    );
    require_text(
        &active,
        "root.isConnected",
        "a closed window's detached root must block the poll",
    );
    require_text(
        &active,
        "!document.hidden",
        "a backgrounded tab must not poll either",
    );
    require_text(
        &src,
        "const poll = function () { if (autoAppActive()) loadSchedulesAndRender(); };",
        "the poll wrapper must gate every fetch on the owning app",
    );
    let load = span(&src, "async function loadSchedulesAndRender() {", "\n}");
    require_text(
        &load,
        "autoApi(\"/api/automations/schedules\")",
        "the schedules endpoint stays in the gated loader",
    );
    require_text(
        &load,
        "await loadConversationJobs();",
        "the autotasks loader stays behind the same gate",
    );
    let jobs = span(&src, "async function loadConversationJobs() {", "\n}");
    require_text(
        &jobs,
        "autoApi(\"/api/conversation-autotasks\")",
        "the autotasks endpoint stays in the gated loader",
    );
}

#[test]
fn rbac_catalogue_admits_authenticated_reads_of_both_endpoints() {
    let src = read(RBAC_ROUTES);
    for needle in [
        "RoutePermission::new(\"/api/conversation-autotasks/**\", \"GET\", \"\")",
        "RoutePermission::new(\"/api/automations/**\", \"GET\", \"\")",
        "RoutePermission::new(\"/api/automations/**\", \"POST\", \"\")",
        "RoutePermission::new(\"/api/automations/**\", \"PUT\", \"\")",
        "RoutePermission::new(\"/api/automations/**\", \"DELETE\", \"\")",
    ] {
        assert_eq!(
            count_matches(&src, needle),
            1,
            "the authenticated catalogue must carry exactly one {needle}"
        );
    }
    let lines: Vec<&str> = src
        .split('\n')
        .filter(|line| {
            line.contains("/api/automations/**") || line.contains("/api/conversation-autotasks/**")
        })
        .collect();
    assert_eq!(
        lines.len(),
        6,
        "non-vacuity: all six catalogue entries must be present"
    );
    for line in lines {
        assert!(
            !line.contains("with_anonymous(true)"),
            "these per-user routes must never be anonymous: {}",
            line.trim()
        );
    }
}

#[test]
fn actions_pending_pollers_use_canonical_admin_token() {
    let cases = [
        (
            CHAT_BROWSER,
            "function pollPendingBrowser()",
            "fetch(\"/api/computer/actions/pending?kind=browser&session_id=\" + encodeURIComponent(sid), {",
        ),
        (
            CHAT_TERMINAL,
            "function pollPendingTerminal()",
            "fetch(\"/api/computer/actions/pending?kind=terminal&session_id=\" + encodeURIComponent(sid), {",
        ),
    ];
    for (rel, function, endpoint) in cases {
        let src = read(rel);
        assert!(
            src.len() > 500,
            "non-vacuity: {rel} must be a shipped module"
        );
        let body = span(&src, function, "\n  }");
        require_text(
            &body,
            "window.getGBAccessToken()",
            &format!("{rel} must attach the canonical admin token"),
        );
        forbid_text(
            &body,
            "getChatAccessToken()",
            &format!("{rel} must not pre-attach the stale chat-only token"),
        );
        require_text(&body, endpoint, "the pending endpoint must stay unchanged");
        forbid_text(
            &body,
            "originalFetch",
            &format!("{rel} must not bypass the central interceptor"),
        );
    }
}

#[test]
fn guard_92_is_registered_and_mutation_probeable() {
    for rel in [AUTO_RENDER, CHAT_BROWSER, CHAT_TERMINAL, RBAC_ROUTES] {
        let src = read(rel);
        assert!(
            line_count(&src) < 450,
            "{rel} must stay under 450 lines"
        );
        assert!(
            src.len() > 500,
            "{rel} must remain a shipped source"
        );
    }
    let guard_src = read(GUARD);
    assert!(
        line_count(&guard_src) < 450,
        "guard must stay under 450 lines"
    );
    require_text(
        &read(RUNNER),
        "require(\"./webtest-office-fidelity/92_app_scoped_pollers\");",
        "guard 92 must be registered in webtest-office-fidelity.js to run in CI",
    );
    let rx = match regex::Regex::new(r"=\s*process\.env\.GB_APP_SCOPE_PROBE_ROOT\b") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad probe hook regex: {error}");
            return;
        }
    };
    assert_eq!(
        rx.find_iter(&guard_src).count(),
        1,
        "the guard exposes exactly one GB_APP_SCOPE_PROBE_ROOT hook for mutation testing"
    );
}
