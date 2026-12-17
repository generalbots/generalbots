use super::support::{
    count_matches, forbid_text, line_count, no_layout, ordered, read, require_text, span, suite,
};

const SCROLL: &str = "botui/ui/suite/chat/messages/10_scroll.js";
const THEME: &str = "botui/ui/suite/identity/theme.js";
const OWNED: &[&str] = &[SCROLL, THEME];

#[test]
fn boot_marker_idle_callback_only_flips_an_arming_flag() {
    let src = read(SCROLL);
    let sched = span(
        &src,
        "function scheduleScrollbarMarkers() {",
        "function initScrollbarMarkers() {",
        "marker scheduler",
    );
    require_text(
        sched,
        "if (gbMarkersBootPending) {",
        "boot branch gated by pending flag",
    );
    // GAP: the #2933 anchor comment was stripped upstream; the boot branch is
    // bounded by the non-boot idle rebuild that follows it.
    let boot = span(
        sched,
        "if (gbMarkersBootPending) {",
        "window.gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
        "boot idle callback",
    );
    require_text(
        boot,
        "window.gbIdle(function () {",
        "boot work stays on shared idle scheduler",
    );
    require_text(
        boot,
        "gbMarkersRefreshQueued = false;",
        "coalescing flag released on idle",
    );
    require_text(
        boot,
        "box.dataset.gbMarkersArmed = \"1\";",
        "boot only flips a data flag",
    );
    require_text(
        boot,
        "gbMarkersBootPending = false;",
        "boot consumes one-shot pending flag",
    );
    require_text(boot, "return;", "cheap branch never falls through to rebuild");
    no_layout(boot, "the boot idle callback");
    require_text(
        sched,
        "window.gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
        "full rebuild stays pinned on non-boot branch",
    );
}

#[test]
fn marker_geometry_reads_move_to_single_raf_scroll_pass() {
    let src = read(SCROLL);
    let sync = span(
        &src,
        "function gbSyncMarkerOverlay() {",
        "function scheduleMarkerSync() {",
        "marker overlay sync",
    );
    require_text(sync, "if (!overlay) {", "missing overlay arms geometry pass");
    require_text(
        sync,
        "if (!gbMarkersBootPending) gbRefreshScrollbarMarkers();",
        "rebuild runs on scroll rAF pass off boot path",
    );
    require_text(
        sync,
        "var top = messages.scrollTop;",
        "scroll geometry read in rAF pass",
    );
    require_text(
        sync,
        "var height = messages.clientHeight;",
        "client height read in rAF pass",
    );
    // GAP: #2933 idle scheduler comment removed; span ends at gbIdle assignment.
    let frame = span(
        &src,
        "function scheduleMarkerSync() {",
        "window.gbIdle = function (fn) {",
        "marker sync scheduler",
    );
    require_text(
        frame,
        "requestAnimationFrame(function () { gbMarkerSyncQueued = false; gbSyncMarkerOverlay(); });",
        "one coalesced rAF pass per scroll burst",
    );
    let init = span(
        &src,
        "function initScrollbarMarkers() {",
        "if (document.readyState === \"loading\") {",
        "scroll marker init",
    );
    require_text(
        init,
        "messages.addEventListener(\"scroll\", scheduleMarkerSync, { passive: true });",
        "scroll uses coalesced rAF sync",
    );
    require_text(
        init,
        "if (changed) scheduleScrollbarMarkers();",
        "mutation triggers coalesced rebuild",
    );
}

#[test]
fn first_paint_applies_shared_appearance_before_app_and_frame_work() {
    let owner = read(THEME);
    let boot = span(&owner, "function boot() {", "function preview(", "theme boot");
    ordered(
        boot,
        &[
            "if (booted) return;",
            "booted = true;",
            "applyAttributes(document, active);",
            "if (hasSheet(active.accent))",
            "document.write(",
            "watchFrames(document);",
            "document.addEventListener(\"DOMContentLoaded\"",
        ],
        "resolve first paint synchronously and scan open frames after DOM exists",
    );
    require_text(
        boot,
        "<link rel=\"stylesheet\" id=\"theme-css\"",
        "parser blocks paint on chosen accent",
    );
    let apply = span(
        &owner,
        "function applyAttributes(",
        "function stylesheet(",
        "theme apply attributes",
    );
    for source in [boot, apply] {
        no_layout(source, "theme boot");
        forbid_text(source, "getPropertyValue(", "theme boot does not read CSS tokens");
        forbid_text(source, "setTimeout", "theme boot is synchronous");
    }
    for file in ["desktop.html", "assistant/assistant.html"] {
        let page = suite(file);
        let head = span(&page, "<head>", "</head>", file);
        ordered(
            head,
            &[
                "/suite/public/themes/default.css",
                "/suite/identity/theme.js",
                "window.GBThemeState.boot()",
            ],
            &format!("{file} loads base tokens and shared resolver before paint"),
        );
        forbid_text(
            head,
            "/suite/js/theme-scheme.js",
            "shell cannot boot old layout-reading bridge",
        );
    }
}

#[test]
fn non_vacuity_small_modules_apis_and_pinned_literals_survive() {
    for path in OWNED {
        let src = read(path);
        let lines = line_count(&src);
        assert!(
            lines < 450,
            "{path} must stay under 450 lines, got {lines}"
        );
        assert!(
            src.len() > 500,
            "{path} must remain a non-trivial shipped module"
        );
    }
    let scroll = read(SCROLL);
    assert_eq!(
        count_matches(&scroll, "gbT("),
        2,
        "no new i18n key added in scroll module"
    );
    require_text(&scroll, "function scrollToBottom(animate) {", "scroll API preserved");
    require_text(
        &scroll,
        "window.gbIdle = function (fn) {",
        "guard 68 idle helper preserved",
    );
    require_text(
        &scroll,
        "gbIdle(function () { gbMarkersRefreshQueued = false; gbRefreshScrollbarMarkers(); });",
        "guard 68/75 rebuild callback literal survives",
    );
    let resolver = read(THEME);
    forbid_text(&resolver, "gbT(", "resolver owns state with no user-facing copy");
    require_text(
        &resolver,
        "window.GBThemeState = window.GBTheme = api;",
        "shared theme API preserved",
    );
}
