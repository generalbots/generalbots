use super::support::{forbid_text, line_count, read, require_text, span};

const THEME: &str = "botui/ui/suite/identity/theme.js";
const SIDEBAR: &str = "botui/ui/suite/js/sidebar_b_events.js";
const VIEWPORT: &str = "botui/ui/suite/js/mobile-viewport.js";
const WCHROME: &str = "botui/ui/suite/js/window-manager/03_window_chrome.js";
const AUTH: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_a.js";
const LOCK: &str = "botui/ui/suite/js/lock-screen.js";
const CHAT_INIT: &str = "botui/ui/suite/chat/chat-init_b.js";
const SCROLL: &str = "botui/ui/suite/chat/messages/10_scroll.js";
const I18N: &str = "botui/ui/suite/js/i18n.js";
const CLOCK: &str = "botui/ui/suite/desktop-inline/04_auth_fullscreen_b.js";
const COMPUTER: &str = "botui/ui/suite/chat/modules/60_computer_use.js";
const TERMINAL: &str = "botui/ui/suite/chat/modules/61_terminal_use.js";
const AUTOTASKS: &str = "botui/ui/suite/chat/modules/23_autotasks.js";
const EDITED: [&str; 13] = [
    THEME,
    SIDEBAR,
    VIEWPORT,
    WCHROME,
    AUTH,
    LOCK,
    CHAT_INIT,
    SCROLL,
    I18N,
    CLOCK,
    COMPUTER,
    TERMINAL,
    AUTOTASKS,
];

#[test]
fn periodic_ticks_are_bounded_gated_and_skip_hidden_tabs() {
    for (label, file, function, poll_ms) in [
        ("BCOMP", COMPUTER, "pollPendingBrowser", "10000"),
        ("BTERM", TERMINAL, "pollPendingTerminal", "10000"),
    ] {
        let src = read(file);
        let start = format!("function {function}() {{");
        let poll = span(&src, &start, "window.GBCollabPollScheduler.schedule(", "poll loop");
        require_text(poll, "document.hidden || polling", "hidden/in-flight skip");
        require_text(poll, "polling = true;", "in-flight flag set");
        require_text(poll, "polling = false;", "in-flight flag cleared");
        require_text(
            &src,
            &format!("var POLL_MS = {poll_ms}, polling = false;"),
            "poll cadence raised",
        );
        require_text(
            &src,
            &format!("window.GBCollabPollScheduler.schedule({function}, POLL_MS);"),
            "interval armed through session gate",
        );
        for read_call in [
            "getBoundingClientRect",
            "getComputedStyle",
            "offsetWidth",
            "offsetHeight",
        ] {
            forbid_text(poll, read_call, &format!("{label} poll never reads layout"));
        }
    }

    let at = read(AUTOTASKS);
    require_text(&at, "var POLL_MS = 60000;", "autotask cadence 60 seconds");
    let poll_at = span(&at, "function poll() {", "function start() {", "autotask poll");
    require_text(poll_at, "document.hidden || AT.state.refreshing", "hidden/in-flight skip");
    require_text(poll_at, "AT.state.refreshing = true;", "refresh flag set");
    require_text(poll_at, "AT.state.refreshing = false;", "refresh flag cleared");

    let clock = read(CLOCK);
    let render = span(&clock, "function renderClock() {", "renderClock();", "renderClock");
    require_text(render, "if (document.hidden) return;", "hidden tab skips clock tick");
    require_text(render, "if (key === last) return;", "unchanged clock text not rewritten");
    for read_call in [
        "getBoundingClientRect",
        "getComputedStyle",
        "offsetWidth",
        "offsetHeight",
    ] {
        forbid_text(render, read_call, "clock tick never reads layout");
    }
    require_text(&clock, "if (timeEl) timeEl.textContent = formatted.time;", "clock paints");
    require_text(&clock, "setInterval(renderClock, 1000);", "minute cadence preserved");
}

#[test]
fn non_vacuity_no_new_strings_small_modules_and_preserved_behavior() {
    for path in EDITED {
        let src = read(path);
        let lines = line_count(&src);
        let cap = if path == WCHROME || path == AUTH { 500 } else { 450 };
        assert!(lines < cap, "{path} must stay under {cap} lines, got {lines}");
        assert!(src.len() > 500, "{path} must remain a non-trivial shipped module");
        if path == THEME || path == SIDEBAR || path == VIEWPORT {
            forbid_text(&src, "gbT(", "must not introduce user-facing literal");
            forbid_text(&src, "data-i18n", "must not introduce raw i18n key");
        }
    }
    require_text(
        &read(THEME),
        "window.GBThemeState = window.GBTheme = api;",
        "shared theme API preserved",
    );
    require_text(&read(SIDEBAR), "window.GBSidebar = {", "sidebar global preserved");
    require_text(
        &read(VIEWPORT),
        "window.MobileViewport = MobileViewport;",
        "viewport global preserved",
    );
    require_text(&read(SCROLL), "function scrollToBottom(animate) {", "scroll API preserved");
    require_text(&read(CHAT_INIT), "function setupEventHandlers() {", "chat init API preserved");
    require_text(&read(AUTH), "initAuthUI();", "auth UI still initializes");
    require_text(&read(WCHROME), "_clampWindowIntoView(id) {", "clamp API preserved");
}
