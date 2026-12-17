use super::support::{count_matches, forbid_text, line_count, read, require_text, span};

const APP_MODULE: &str = "botui/ui/suite/browser/vm-tabs.js";
const DESKTOP_MODULE: &str = "botui/ui/suite/desktop/vm-tabs.js";

#[test]
fn browser_app_poller_rechecks_owning_app_on_every_fetch() {
    let src = read(APP_MODULE);
    assert!(
        src.len() > 8000,
        "non-vacuity: vm-tabs.js is the shipped module, not a stub"
    );
    require_text(
        &src,
        "function browserAppActive()",
        "the owning-app predicate must exist",
    );
    let active = span(&src, "function browserAppActive() {", "\n    }");
    require_text(
        &active,
        ".gb-app[data-gb-app=\"browser\"]",
        "the predicate must resolve the Browser app root",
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
    let load = span(&src, "function loadTabs() {", "\n    }");
    require_text(
        &load,
        "if (!vmEnabled || !browserAppActive()) return Promise.resolve(null);",
        "the tab fetch must short-circuit outside the owning app / without a VM",
    );
    require_text(
        &load,
        "api(tabPath())",
        "the VM tabs endpoint must stay behind the gate",
    );
}

#[test]
fn no_vm_and_no_session_mean_no_timer_and_no_flood() {
    let src = read(APP_MODULE);
    let resolve = span(&src, "function resolveVm() {", "\n    }");
    require_text(
        &resolve,
        "vmEnabled = true;",
        "the VM-on flag may only be set when a VM was actually resolved",
    );
    require_text(
        &resolve,
        "data && data.has_vm && data.vm_name",
        "the Agent VM status must gate the tab surface",
    );
    forbid_text(
        &resolve,
        "return DEFAULT_VM;",
        "the old unconditional 'default' fallback must be gone",
    );
    require_text(
        &resolve,
        "if (!hasSession()) return Promise.resolve(null);",
        "an unauthenticated tab must not even call the VM status endpoint",
    );
    let wire = span(&src, "resolveVm().then(function (name) {", "\n        });");
    require_text(
        &wire,
        "if (!name) {",
        "a missing VM must abort arming the poller",
    );
    require_text(&wire, "strip.style.display = \"none\"", "no VM means no tab strip");
    assert_eq!(
        count_matches(&src, "setInterval(loadTabs, POLL_MS)"),
        0,
        "the leaked raw timer must be gone"
    );
    require_text(
        &src,
        "window.GBAppLifecycle.interval(\"browser\", poll, POLL_MS)",
        "the poll must be a lifecycle-owned timer so window close clears it",
    );
    require_text(
        &src,
        "window.GBAppLifecycle.begin(\"browser\")",
        "the app must announce its lifecycle bucket on init",
    );
    let close = span(
        &src,
        "document.addEventListener(\"gb-window-close\", function (event) {",
        "\n    });",
    );
    require_text(&close, "stopPolling();", "window close must tear the timer down");
    require_text(
        &close,
        "id.indexOf(\"browser-\") === 0",
        "forced-new Browser instances must also stop",
    );
}

#[test]
fn canonical_token_is_only_credential_for_vm_tabs() {
    let src = read(APP_MODULE);
    require_text(
        &src,
        "function sessionToken()",
        "one token resolver must exist",
    );
    require_text(
        &src,
        "typeof window.GBSecurity.getToken === \"function\"",
        "GBSecurity.getToken() is the single session authority",
    );
    require_text(
        &src,
        "return window.GBSecurity.getToken() || \"\";",
        "the token resolves through the shared security storage module",
    );
    require_text(
        &src,
        "window.GBSession && typeof window.GBSession.token === \"function\"",
        "the shared GBSession token is the fallback",
    );
    require_text(
        &src,
        "window.__GB_COOKIE_SESSION__",
        "cookie-only sessions are accepted without a readable token",
    );
    let headers = span(&src, "function authHeaders() {", "\n    }");
    require_text(
        &headers,
        "if (!hasSession()) return {};",
        "auth headers are only built for a live session",
    );
    require_text(
        &headers,
        "security.buildAuthHeaders({})",
        "the Bearer token comes from the shared security resolver",
    );
    forbid_text(&src, "localStorage", "no stale localStorage token may be pre-attached");
    forbid_text(&src, "sessionStorage", "no stale sessionStorage token may be pre-attached");
    let api = span(&src, "function api(path, method, body) {", "\n    }");
    require_text(
        &api,
        "if (!hasSession()) return Promise.resolve(null);",
        "the request must be dropped before fetch when the canonical token is absent",
    );
    forbid_text(
        &src,
        "originalFetch",
        "the central interceptor must not be bypassed",
    );
}

#[test]
fn desktop_headless_vm_tabs_module_shares_the_same_gates() {
    let src = read(DESKTOP_MODULE);
    assert!(
        src.len() > 3000,
        "non-vacuity: desktop/vm-tabs.js is a shipped module"
    );
    require_text(
        &src,
        "function vmAppActive()",
        "the owning-surface predicate must exist",
    );
    require_text(&src, "strip.isConnected", "a detached strip must block the poll");
    require_text(&src, "!document.hidden", "a backgrounded page must not poll");
    let refresh = span(&src, "function refresh() {", "\n    }");
    require_text(
        &refresh,
        "if (!vmEnabled || !vmAppActive() || !hasSession()) return Promise.resolve(null);",
        "every refresh must be gated on VM-on, owning surface and session",
    );
    require_text(
        &refresh,
        "fetch(path(), { headers: authHeaders() })",
        "the VM tabs endpoint must stay behind the gate",
    );
    let headers = span(&src, "function authHeaders() {", "\n    }");
    require_text(
        &headers,
        "const token = sessionToken();",
        "auth headers use the shared session token resolver",
    );
    require_text(
        &headers,
        "token ? { 'Authorization': 'Bearer ' + token } : {}",
        "the Bearer header is emitted only for a readable token",
    );
    require_text(
        &src,
        "window.GBSession && typeof window.GBSession.token === 'function'",
        "the shared GBSession token is consulted first",
    );
    require_text(
        &src,
        "window.getGBAccessToken()",
        "the legacy accessor remains a cookie/session fallback",
    );
    forbid_text(&headers, "localStorage", "no stale storage token");
    forbid_text(&headers, "sessionStorage", "no stale session token");
    assert_eq!(
        count_matches(&src, "setInterval(refresh, POLL_MS)"),
        0,
        "the leaked raw timer must be gone"
    );
    require_text(
        &src,
        "window.GBAppLifecycle.interval('browser', poll, POLL_MS)",
        "the poll must be lifecycle-owned",
    );
}

#[test]
fn shipped_sources_stay_focused() {
    for rel in [APP_MODULE, DESKTOP_MODULE] {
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
