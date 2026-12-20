use super::support::{count_matches, line_count, read, require_text, span};

const HELPERS: &str = "botui/ui/suite/js/collab-comments/01_helpers.js";
const PANEL: &str = "botui/ui/suite/js/collab-comments/99_panel.js";
const DATA: &str = "botui/ui/suite/js/collab-comments/02_data.js";
const CONFLICT: &str = "botui/ui/suite/js/collab-conflict.js";
const CHAT_BROWSER: &str = "botui/ui/suite/chat/modules/60_computer_use.js";
const CHAT_TERMINAL: &str = "botui/ui/suite/chat/modules/61_terminal_use.js";
const INTERCEPTOR: &str = "botui/ui/suite/js/security-bootstrap/02_interceptors.js";
const CHAT_AUTOTASKS: &str = "botui/ui/suite/chat/modules/23_autotasks.js";
const TASKS_STATS_A: &str = "botui/ui/suite/tasks/tasks-scoped-filters.js";
const TASKS_STATS_B: &str = "botui/ui/suite/tasks/tasks-toasts_b.js";
const CHAT_HISTORY: &str = "botui/ui/suite/chat/modules/21_tabs_events.js";
const CHAT_MODELS: &str = "botui/ui/suite/chat/chat-model-picker.js";

#[test]
fn htmx_cookie_requests_stay_quiet_and_signed_out_requests_still_send() -> rquickjs::Result<()> {
    let runtime = rquickjs::Runtime::new()?;
    let context = rquickjs::Context::full(&runtime)?;
    context.with(|ctx| {
        ctx.eval::<(), _>(r#"
            var window = globalThis, htmx = {}, handlers = {};
            var warnings = 0, prompts = 0, cookie = true, bearer = "";
            var console = { warn() { warnings++; } }, gbLog = { debug() {}, warn: console.warn };
            var location = { href: "http://localhost/" };
            function CustomEvent(type) { this.type = type; }
            function dispatchEvent(e) { if (e.type === "gb:security:not-signed-in") prompts++; }
            var GBSession = { isAuthenticated: () => cookie };
            var GBSecurity = {
                getToken: () => bearer, getSessionId: () => null, getCsrfToken: () => "csrf",
                isSameOrigin: () => true, isPublicEndpoint: () => false
            };
            var document = {
                __gb_mod_security_bootstrap: { GBSecurity },
                addEventListener(type, fn) { handlers[type] = fn; }
            };
            function request() {
                const detail = { path: "/api/tasks", headers: {} };
                handlers["htmx:configRequest"]({ detail, preventDefault() { throw Error("cancelled"); } });
                return detail.headers;
            }
        "#)?;
        ctx.eval::<(), _>(read(INTERCEPTOR))?;
        ctx.eval::<(), _>("GBSecurity.initHTMXInterceptor()")?;
        assert!(ctx.eval::<bool, _>(r#"
            Array.from({length: 25}, request).every(h => !h.Authorization && h["X-CSRF-Token"] === "csrf")
                && warnings === 0 && prompts === 0
        "#)?);
        assert!(ctx.eval::<bool, _>(
            "cookie = false; request(); request(); prompts === 1 && warnings === 0"
        )?);
        assert!(ctx.eval::<bool, _>(
            "bearer = 'example'; request().Authorization === 'Bearer example' && prompts === 1"
        )?);
        Ok(())
    })
}

#[test]
fn client_never_fabricates_response_when_page_has_no_session_token() {
    let src = read(INTERCEPTOR);
    assert!(
        src.len() > 8000,
        "non-vacuity: 02_interceptors.js is the shipped central interceptor, not a stub"
    );
    assert_eq!(
        count_matches(&src, "window.fetch = function (input, init)"),
        1,
        "there must be exactly one central fetch interceptor"
    );
    require_text(
        &src,
        "function hasSession()",
        "the gate must use one shared session predicate",
    );
    require_text(
        &src,
        "typeof window.GBSecurity.getToken === \"function\"",
        "GBSecurity.getToken() is the single session authority for this gate too",
    );
    for forbidden in [
        "noSessionResponse",
        "return Promise.resolve(",
        "status: 401",
    ] {
        super::support::forbid_text(&src, forbidden, "forbidden fake response sentinel");
    }
    for needle in [
        "function signInState()",
        "getSignInState: signInState",
        "gb:security:not-signed-in",
        "reason: \"no-token\"",
    ] {
        require_text(&src, needle, "typed signed-out state ships");
    }

    let fetch_fn = span(
        &src,
        "window.fetch = function (input, init) {",
        "\n      };",
    );
    assert!(
        fetch_fn.len() > 1000,
        "non-vacuity: interceptor body must be substantial, got {}",
        fetch_fn.len()
    );
    require_text(
        &fetch_fn,
        "if (needsMissingSession(url, self)) {",
        "the interceptor must detect the missing session",
    );
    let at_announce = fetch_fn.find("announceNotSignedIn(url);");
    let at_fetch = fetch_fn.find("return originalFetch");
    assert!(
        matches!((at_announce, at_fetch), (Some(a), Some(f)) if f > a),
        "order must be announce -> network fetch"
    );
    assert_eq!(
        count_matches(&fetch_fn, "return originalFetch"),
        1,
        "the only return path is the real network call"
    );
    super::support::forbid_text(
        &fetch_fn,
        "GBToasts",
        "the interceptor must not emit a second toast",
    );
    super::support::forbid_text(
        &fetch_fn,
        "showPollHintOnce",
        "the single hint stays owned by GBCollabPollScheduler",
    );

    let gate = span(&src, "function needsMissingSession(url, self) {", "\n  }");
    for needle in [
        "isApiPath(url)",
        "self.isSameOrigin(url)",
        "!self.isPublicEndpoint(url)",
        "!isPublicNoSessionPath(url)",
        "!hasSession()",
    ] {
        require_text(&gate, needle, "missing-session gate predicate");
    }

    let htmx_fn = span(
        &src,
        "document.addEventListener(\"htmx:configRequest\", function (event) {",
        "\n      });",
    );
    require_text(
        &htmx_fn,
        "announceNotSignedIn(event.detail.path);",
        "htmx must report the signed-out state",
    );
    super::support::forbid_text(
        &htmx_fn,
        "event.preventDefault()",
        "htmx must not cancel the request: it would be invisible in the network panel",
    );
}

#[test]
fn follow_up_public_endpoints_stay_reachable_without_a_session() {
    let src = read(INTERCEPTOR);
    let list = span(&src, "var NO_SESSION_PUBLIC = [", "];");
    for p in ["/api/product", "/api/i18n/", "/api/auth", "/api/client-errors"] {
        require_text(
            &list,
            &format!("\"{p}\""),
            &format!("public allowlist must keep {p} unauthenticated"),
        );
    }
    require_text(
        &src,
        "var suffix = prefix.charAt(prefix.length - 1) === \"/\" ? \"\" : \"/\";",
        "a trailing-slash prefix (i18n) must not gain a second separator",
    );
    require_text(
        &src,
        "path.indexOf(prefix + suffix) === 0",
        "prefix matching must respect a path boundary (so /api/autotask is not /api/auth)",
    );
    require_text(
        &src,
        "pathname.indexOf(\"/api/\") === 0",
        "static /suite assets must never be reported as an API call",
    );
    require_text(
        &src,
        "init.headers = self.buildAuthHeaders(init.headers);",
        "authenticated header injection must be unchanged",
    );

    let gate = span(&src, "function needsMissingSession(url, self) {", "\n  }");
    let at_exempt = gate.find("!isPublicNoSessionPath(url)");
    let at_session = gate.find("!hasSession()");
    assert!(
        matches!((at_exempt, at_session), (Some(e), Some(s)) if s > e),
        "the public exemption must be evaluated before the session check"
    );
}

#[test]
fn follow_up_four_named_401_sources_still_go_through_central_gate() {
    let cases: &[(&str, &[&str])] = &[
        (
            CHAT_AUTOTASKS,
            &["fetch(\"/api/conversations/\" + encodeURIComponent(sessionId) + \"/autotasks\""],
        ),
        (
            TASKS_STATS_A,
            &[
                "window.GBTasksFilterState.buildUrl(\"/api/ui/tasks/stats\", false)",
                "fetch(statsUrl",
                "response.text()",
            ],
        ),
        (
            TASKS_STATS_B,
            &[
                "window.GBTasksFilterState.buildUrl(\"/api/ui/tasks/stats\", false)",
                "fetch(statsUrl",
                "response.text()",
            ],
        ),
        (
            CHAT_HISTORY,
            &[
                "return fetch(",
                "\"/api/chat/history/sessions?limit=8&bot_name=\"",
            ],
        ),
        (
            CHAT_MODELS,
            &[
                "var url = \"/api/chat/models\"",
                "fetch(url, { cache: \"no-store\", headers: authHeaders() })",
            ],
        ),
    ];
    for (rel, needles) in cases {
        let src = read(rel);
        assert!(
            src.len() > 500,
            "non-vacuity: {rel} must be a shipped module"
        );
        for needle in *needles {
            require_text(
                &src,
                needle,
                &format!("{rel} must keep calling the intercepted fetch for {needle}"),
            );
        }
        for forbidden in ["originalFetch", "new XMLHttpRequest"] {
            super::support::forbid_text(
                &src,
                forbidden,
                &format!("{rel} must not bypass the central interceptor"),
            );
        }
    }
}

#[test]
fn shipped_sources_stay_focused() {
    for rel in [
        HELPERS,
        PANEL,
        DATA,
        CONFLICT,
        CHAT_BROWSER,
        CHAT_TERMINAL,
        INTERCEPTOR,
        CHAT_AUTOTASKS,
        TASKS_STATS_A,
        TASKS_STATS_B,
        CHAT_HISTORY,
        CHAT_MODELS,
    ] {
        let src = read(rel);
        assert!(
            line_count(&src) < 450,
            "{rel} must stay under 450 lines"
        );
        assert!(
            src.len() > 500,
            "{rel} must remain a shipped module"
        );
    }
}
