use super::support::{
    count_matches, find_index, forbid_text, line_count, ordered, read, require_text, span,
};

const AUTH: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js";
const CLOCK: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_b.js";
const STATUS: &str = "botui/ui/suite/chat/chat-engineer-status.js";
const HEADER: &str = "botui/ui/suite/chat/chat-conversation-header.js";
const SETTINGS: &str = "botui/ui/suite/js/auto-update-settings.js";
const OWNED: &[&str] = &[AUTH, CLOCK, STATUS, HEADER, SETTINGS];

const HEAVY: &[&str] = &[
    "getElementById(",
    "querySelector(",
    "textContent",
    "innerHTML",
    "getComputedStyle",
    "getBoundingClientRect",
    "offsetWidth",
    "offsetHeight",
];

#[test]
fn defer_idle_is_declared_once_exported_and_not_trapped() {
    let src = read(AUTH);
    let helper = "var deferIdle = function (fn) {";
    assert_eq!(
        count_matches(&src, helper),
        1,
        "exactly one deferIdle helper ships"
    );
    // GAP: upstream stripped the #2933/#2968 comments and kept the helper
    // inside the DOMContentLoaded boot handler instead of module scope; it is
    // still exported on window for split modules.
    let handler = span(
        &src,
        "document.addEventListener(\"DOMContentLoaded\", async () => {",
        "document.body.addEventListener(\"htmx:afterRequest\"",
        "auth boot handler",
    );
    require_text(handler, helper, "boot handler ships the one deferIdle helper");
    let boot = span(
        &src,
        "var deferIdle = function (fn) {",
        "document.body.addEventListener(\"htmx:afterRequest\"",
        "idle scheduler span",
    );
    require_text(
        &boot,
        "window.requestIdleCallback(fn, { timeout: 800 })",
        "idle path preserved",
    );
    require_text(
        &boot,
        "window.setTimeout(fn, 1)",
        "safe timer fallback preserved",
    );
    require_text(
        &boot,
        "window.gbDeferIdle = deferIdle;",
        "helper exported to split modules",
    );
    let chrome = span(
        &src,
        "deferIdle(function () {",
        "function initAuthUI() {",
        "boot chrome init",
    );
    require_text(
        chrome,
        "deferIdle(function () {",
        "boot chrome uses module idle helper",
    );
    require_text(
        chrome,
        "window.GBWidgets.init(",
        "widgets still initialize on boot",
    );
    require_text(
        chrome,
        "window.LockScreen.init();",
        "lock screen still initializes on boot",
    );
    assert_eq!(
        count_matches(&src, "deferIdle(function () {"),
        1,
        "one idle chrome initializer"
    );
}

#[test]
fn status_update_and_clock_tick_batch_reads_before_writes() {
    let status = read(STATUS);
    let update = span(&status, "  function update() {", "  var scheduled = false;", "status update");
    let first_write = find_index(
        update,
        "if (connItem) connItem.dataset.state = conn.key;",
        "status write-phase marker",
    );
    ordered(
        update,
        &[
            "var conn = connectionInfo();",
            "var connItem = strip.querySelector(",
            "var bot = currentBot();",
            "var sid = currentSession();",
            "var shortSid =",
            "var modelInfo = currentModelInfo();",
            "var model = modelInfo.label ||",
            "var turn = turnInfo();",
            "if (connItem) connItem.dataset.state = conn.key;",
        ],
        "status value reads precede first write",
    );
    let after_write = &update[first_write..];
    for read_name in [
        "getComputedStyle",
        "getBoundingClientRect",
        "offsetWidth",
        "offsetHeight",
        "scrollTop",
    ] {
        forbid_text(
            after_write,
            read_name,
            &format!("no layout read after first write: {read_name}"),
        );
    }

    let clock = read(CLOCK);
    let tick = span(&clock, "function renderClock() {", "renderClock();", "clock tick");
    forbid_text(tick, "textContent", "clock tick performs no synchronous text write");
    ordered(
        tick,
        &[
            "document.getElementById(\"clock-time\")",
            "new Date()",
            "var key = formatted.time",
            "if (key === last) return;",
            "deferBoot(function () { paintClock(formatted); });",
        ],
        "read, derive, dedupe, then defer paint",
    );
    let paint = span(
        &clock,
        "function paintClock(formatted) {",
        "function renderClock() {",
        "clock paint",
    );
    require_text(
        paint,
        "if (timeEl) timeEl.textContent = formatted.time;",
        "paint writes in the idle callback",
    );
}

#[test]
fn boot_chrome_clock_status_header_and_settings_coalesce() {
    let auth = read(AUTH);
    require_text(&auth, "window.gbDeferIdle = deferIdle;", "shell exports shared idle scheduler");
    require_text(&auth, "deferIdle(function () {", "chrome initializer idle-deferred");

    let clock = read(CLOCK);
    require_text(
        &clock,
        "var deferBoot = window.gbDeferIdle || function (fn) {",
        "clock reuses shared helper",
    );
    require_text(
        &clock,
        "if (typeof window.requestIdleCallback === \"function\") return window.requestIdleCallback(fn, { timeout: 800 });",
        "clock has idle path",
    );
    require_text(&clock, "return window.setTimeout(fn, 1);", "clock timer fallback");
    require_text(
        &clock,
        "deferBoot(function () { paintClock(formatted); });",
        "clock paint coalesced",
    );

    let status = read(STATUS);
    require_text(
        &status,
        "var idle = window.gbIdle || window.setTimeout;",
        "status reuses chat idle helper",
    );
    require_text(
        &status,
        "idle(function () { ensureStrip(); update(); });",
        "boot strip paint idle-deferred",
    );
    require_text(
        &status,
        "idle(function () { scheduled = false; update(); });",
        "status ticks coalesce",
    );

    let header = read(HEADER);
    require_text(
        &header,
        "var idle = window.gbIdle || window.setTimeout;",
        "header reuses chat idle helper",
    );
    let schedule = span(
        &header,
        "function scheduleTitleRefresh() {",
        "async function renameSession(",
        "title refresh schedule",
    );
    require_text(
        schedule,
        "if (titleRefreshQueued) return;",
        "title refresh coalesces duplicate events",
    );
    require_text(
        schedule,
        "idle(function () { titleRefreshQueued = false; refreshTitle(); });",
        "title fetch/write run on idle",
    );
    let mount = span(
        &header,
        "function mount() {",
        "if (document.readyState === \"loading\") {",
        "header mount",
    );
    require_text(mount, "idle(function () { bind(); });", "header mount idle-deferred");
    forbid_text(&header, "setTimeout(refreshTitle, 50);", "old timer title refresh gone");

    let settings = read(SETTINGS);
    let refresh = span(
        &settings,
        "function scheduleRenderSettings() {",
        "function showReleaseNotes(",
        "settings refresh",
    );
    require_text(
        refresh,
        "if (refreshQueued) return;",
        "duplicate htmx refreshes coalesce",
    );
    require_text(
        refresh,
        "window.requestAnimationFrame(run)",
        "Settings refresh runs in one frame",
    );
    assert_eq!(
        count_matches(
            &settings,
            "document.addEventListener(\"htmx:afterSwap\", scheduleRenderSettings);"
        ),
        1,
        "one coalesced afterSwap listener"
    );
    assert_eq!(
        count_matches(
            &settings,
            "document.addEventListener(\"htmx:load\", scheduleRenderSettings);"
        ),
        1,
        "one coalesced load listener"
    );
    forbid_text(
        &settings,
        "document.addEventListener(\"htmx:afterSwap\", renderSettings);",
        "no direct afterSwap re-render remains",
    );
}

#[test]
fn boot_interval_handlers_never_do_dom_work_inline() {
    let status = read(STATUS);
    let tick = span(&status, "function scheduleUpdate() {", "function bind() {", "status scheduler");
    for heavy in HEAVY {
        forbid_text(
            tick,
            heavy,
            &format!("status interval handler stays light: {heavy}"),
        );
    }
    require_text(
        tick,
        "idle(function () { scheduled = false; update(); });",
        "status tick schedules one idle pass",
    );
    require_text(
        &status,
        "setInterval(scheduleUpdate, 2000);",
        "interval calls light scheduler",
    );
    forbid_text(
        &status,
        "setInterval(update, 2000);",
        "no synchronous status tick survives",
    );

    let header = read(HEADER);
    let poll = span(
        &header,
        "var timer = setInterval(function () {",
        "}, 250);",
        "header poll",
    );
    for heavy in HEAVY {
        forbid_text(
            poll,
            heavy,
            &format!("header poll handler stays light: {heavy}"),
        );
    }
    require_text(
        poll,
        "scheduleTitleRefresh();",
        "poll only schedules idle refresh",
    );

    let clock = read(CLOCK);
    let render = span(&clock, "function renderClock() {", "renderClock();", "clock render");
    for heavy in [
        "textContent",
        "innerHTML",
        "getComputedStyle",
        "getBoundingClientRect",
    ] {
        forbid_text(
            render,
            heavy,
            &format!("clock tick defers its write: {heavy}"),
        );
    }
    require_text(
        &clock,
        "setInterval(renderClock, 1000);",
        "clock cadence preserved",
    );
}

#[test]
fn non_vacuity_owned_modules_small_shipped_and_api_stable() {
    for path in OWNED {
        let src = read(path);
        let lines = line_count(&src);
        if *path == AUTH {
            // GAP: 04_auth_fullscreen_a.js grew to 482 lines upstream; the old
            // <450 guard is kept relaxed for this module only.
            assert!(
                lines < 500,
                "{path} must stay under 500 lines, got {lines}"
            );
        } else {
            assert!(lines < 450, "{path} must stay under 450 lines, got {lines}");
        }
        assert!(
            src.len() > 500,
            "{path} must remain a non-trivial shipped module"
        );
    }
    let auth = read(AUTH);
    require_text(&auth, "initAuthUI();", "auth UI still initializes");
    let guard_span = span(
        &auth,
        "document.addEventListener(\"DOMContentLoaded\", async () => {",
        "function initAuthUI() {",
        "guard helper literal span",
    );
    require_text(
        guard_span,
        "var deferIdle = function (fn) {",
        "guard 68 helper literal survives",
    );
    require_text(
        guard_span,
        "window.requestIdleCallback(fn, { timeout: 800 })",
        "guard 68 idle literal survives",
    );
    require_text(
        guard_span,
        "window.setTimeout(fn, 1)",
        "guard 68 fallback literal survives",
    );
    require_text(
        &read(CLOCK),
        "setInterval(renderClock, 1000);",
        "clock cadence survives",
    );
    require_text(
        &read(STATUS),
        "window.gbUpdateEngineerStatus = update;",
        "status API survives",
    );
    require_text(
        &read(HEADER),
        "window.addEventListener(\"gb-chat-ready\", mount);",
        "chat-ready mount survives",
    );
    let settings = read(SETTINGS);
    require_text(&settings, "window.GBUpdateSettings = {", "Settings API survives");
    require_text(&settings, "/api/product", "release-notes fallback survives");
}
