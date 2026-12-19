use super::support::{
    count_matches, forbid_text, line_count, ordered, ordered_all, read, require_text, span,
};

const OWNER: &str = "botui/ui/suite/identity/theme.js";
const MANAGER: &str = "botui/ui/suite/js/theme-manager.js";
const ACCENT: &str = "botui/ui/suite/identity/accent.js";
const SIDEBAR: &str = "botui/ui/suite/js/sidebar_b_events.js";
const VIEWPORT: &str = "botui/ui/suite/js/mobile-viewport.js";
const LOCK: &str = "botui/ui/suite/js/lock-screen.js";
const OWNED: [&str; 6] = [OWNER, MANAGER, ACCENT, SIDEBAR, VIEWPORT, LOCK];
const LAYOUT_READS: [&str; 7] = [
    "getComputedStyle",
    "getBoundingClientRect",
    "offsetWidth",
    "offsetHeight",
    "scrollTop",
    "clientWidth",
    "clientHeight",
];

#[test]
fn theme_swap_completes_in_stylesheet_load_callback() {
    let owner = read(OWNER);
    let paint = span(&owner, "function paint(", "function syncFrame(", "paint");
    let onload = span(paint, "link.onload = () => {", "link.onerror =", "onload");
    let onerror = span(paint, "link.onerror = () => {", "doc.head.appendChild(link);", "onerror");
    let stale = "if (sheets.get(doc)?.link !== link) return;";
    ordered_all(
        paint,
        &[
            "const old = doc.getElementById(\"theme-css\");",
            "link.media = \"not all\";",
            "sheets.set(doc, { link, done });",
            "doc.head.appendChild(link);",
        ],
        "old sheet captured before staging new sheet",
    );
    ordered_all(
        onload,
        &[
            stale,
            "sheets.delete(doc);",
            "old?.remove();",
            "link.media = \"all\";",
            "link.id = \"theme-css\";",
            "applyAttributes(",
            "done(true);",
        ],
        "activate current sheet and publish state in same callback",
    );
    ordered_all(
        onerror,
        &[stale, "sheets.delete(doc);", "link.remove();", "done(false);"],
        "discard only failed pending sheet",
    );
    forbid_text(onerror, "applyAttributes(", "failure never applies rejected theme");
    forbid_text(onerror, "old?.remove();", "failure keeps active sheet");

    let update = span(&owner, "function update(", "function boot(", "update");
    require_text(
        &owner,
        "window.dispatchEvent(new CustomEvent(\"gb:themechange\"",
        "shared event dispatch ships",
    );
    ordered_all(
        update,
        &[
            "paint(document, next",
            "if (ok)",
            "active = resolved;",
            "announce(detail);",
        ],
        "resolved state announced only after paint succeeds",
    );
    require_text(
        &read(MANAGER),
        "window.addEventListener(\"gb:themechange\", updateDropdown);",
        "desktop selector consumes published state",
    );
}

#[test]
fn shipped_theme_path_resolves_and_paints_without_layout_reads() {
    for path in [OWNER, MANAGER, ACCENT] {
        let src = read(path);
        for token in LAYOUT_READS
            .iter()
            .copied()
            .chain([
                "getPropertyValue(",
                "setTimeout",
                "requestAnimationFrame",
                "requestIdleCallback",
                "GBThemeScheme",
            ])
        {
            forbid_text(&src, token, &format!("{path} cannot measure or defer theme swap"));
        }
    }
    let owner = read(OWNER);
    let apply = span(&owner, "function applyAttributes(", "function stylesheet(", "apply");
    require_text(
        apply,
        "root.setAttribute(\"data-theme\", state.accent);",
        "one accent writer",
    );
    require_text(
        apply,
        "root.setAttribute(\"data-color-scheme\", state.resolvedScheme);",
        "resolved scheme written",
    );
    require_text(
        apply,
        "window.GBIdentity?.applyChoice(root, state.custom, state.resolvedScheme);",
        "custom accents share layout-free path",
    );
    let resolve_fn = span(&owner, "function resolve(", "function hasSheet(", "resolve");
    require_text(
        resolve_fn,
        "osDark = !!media?.matches",
        "OS polarity comes from media query",
    );
}

#[test]
fn sidebar_and_viewport_keep_idle_deferral_with_timer_fallback() {
    let sidebar = read(SIDEBAR);
    let init = span(
        &sidebar,
        "function init() {",
        "if (document.readyState === \"loading\") {",
        "sidebar init",
    );
    require_text(&sidebar, "function deferIdle(fn) {", "sidebar defer helper");
    require_text(&sidebar, "window.requestIdleCallback(fn, { timeout: 800 })", "sidebar idle");
    require_text(&sidebar, "window.setTimeout(fn, 1)", "sidebar timer fallback");
    require_text(
        init,
        "deferIdle(fns.renderApps || window.renderApps || function () {});",
        "rail render stays on idle",
    );
    ordered(
        init,
        "deferIdle(fns.renderApps",
        "loadHistory();",
        "idle scheduling precedes history",
    );
    forbid_text(
        init,
        "\n    (fns.renderApps || window.renderApps)();",
        "no synchronous rail render restored",
    );

    let viewport = read(VIEWPORT);
    require_text(&viewport, "function queueKeyboard(root, open) {", "keyboard flag coalesced");
    require_text(&viewport, "window.requestIdleCallback(fn, { timeout: 800 })", "viewport idle");
    require_text(&viewport, "window.setTimeout(fn, 1)", "viewport timer fallback");
    require_text(
        &viewport,
        "deferIdle(function () { keyIdle = 0; root.classList.toggle(\"gb-keyboard-open\", keyState); });",
        "keyboard class toggles on idle",
    );
    require_text(&viewport, "vv.addEventListener(\"resize\", schedule)", "resize coalesced");
    require_text(&viewport, "vv.addEventListener(\"scroll\", schedule)", "scroll coalesced");
    forbid_text(&viewport, "vv.addEventListener(\"resize\", apply)", "no direct resize apply");
    let schedule = span(&viewport, "function schedule() {", "function start() {", "schedule");
    require_text(schedule, "window.requestAnimationFrame", "one apply per frame");
}

#[test]
fn lock_visibility_handler_never_constructs_overlay() {
    let src = read(LOCK);
    let vis = span(
        &src,
        "function onVisibilityChange() {",
        "function listenTauri() {",
        "visibility handler",
    );
    require_text(vis, "var hidden = document.hidden;", "cheap flag inline");
    require_text(vis, "deferIdle(function () {", "work runs on idle");
    for call in [
        "buildOverlay(",
        "ensureOverlay(",
        "innerHTML",
        "appendChild(",
        "setInterval(",
        "focus(",
    ] {
        forbid_text(vis, call, "visibility path avoids overlay work");
    }
    for read_call in LAYOUT_READS {
        forbid_text(vis, read_call, "visibility path never reads layout");
    }
    require_text(
        vis,
        "if (getState() === \"locked\") { if (!isLocked()) lock(\"restore\"); }",
        "restore still happens off event path",
    );

    assert_eq!(
        count_matches(&src, "buildOverlay("),
        2,
        "dialog constructed in exactly one place"
    );
    let ensure = span(
        &src,
        "function ensureOverlay() {",
        "function setReason(reason) {",
        "ensureOverlay",
    );
    require_text(
        ensure,
        "if (overlayEl && overlayEl.isConnected) return overlayEl;",
        "building once-only",
    );
    require_text(ensure, "overlay.hidden = true;", "cached node starts hidden");
    let set_locked = span(
        &src,
        "function setLocked(on, reason) {",
        "function unlock() {",
        "setLocked",
    );
    require_text(set_locked, "overlay.hidden = false;", "lock reveals cached node");
    require_text(set_locked, "overlay.hidden = true;", "unlock hides cached node");
    forbid_text(set_locked, "innerHTML", "lock/unlock never reparses markup");
    let tick = span(&src, "function tick() {", "function setStatus(", "tick");
    for read_call in LAYOUT_READS {
        forbid_text(tick, read_call, "clock tick never reads layout");
    }
}

#[test]
fn non_vacuity_owned_modules_stay_small_shipped_and_api_stable() {
    for path in OWNED {
        let src = read(path);
        let lines = line_count(&src);
        assert!(lines < 450, "{path} must stay under 450 lines, got {lines}");
        assert!(src.len() > 500, "{path} must remain a non-trivial shipped module");
    }
    for path in [SIDEBAR, VIEWPORT] {
        let src = read(path);
        forbid_text(&src, "gbT(", &format!("{path} must not introduce user-facing literal"));
        forbid_text(&src, "data-i18n", &format!("{path} must not introduce raw i18n key"));
    }
    require_text(
        &read(MANAGER),
        "window.ThemeManager = api;",
        "theme selector API preserved",
    );
    require_text(
        &read(OWNER),
        "window.GBThemeState = window.GBTheme = api;",
        "shared and legacy APIs preserved",
    );
    require_text(&read(SIDEBAR), "window.GBSidebar = {", "sidebar API preserved");
    require_text(
        &read(VIEWPORT),
        "window.MobileViewport = MobileViewport;",
        "viewport API preserved",
    );
    require_text(
        &read(LOCK),
        "window.LockScreen = { init: init, lock: lock,",
        "lock API preserved",
    );
}
