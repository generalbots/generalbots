//! Window-manager contract tests for `style_matrix_resolves_every_selected_app_sheet.rs`.

use super::{LinkState, MiniBody, MiniWindow};
use crate::batch_33::common::{read_repo, read_suite};

#[test]
fn cold_launch_reports_loading_then_ready_before_revealing_content() {
    let mut body = MiniBody::new();
    body.inject_body_content("clock", r#"<div class="gb-clock" data-gb-app="clock">ready</div>"#);
    assert_eq!(body.app_id, "clock", "cold launch scopes the body");
    assert_eq!(body.style, "loading", "cold launch starts in loading state");
    assert!(
        body.inner_html.contains("gb-window-loading"),
        "cold launch shows the loading gate"
    );
    body.flush();
    assert!(body.ready, "cold launch reveals once styles are ready");
    assert_eq!(body.style, "ready", "cold launch records ready state");
}

#[test]
fn a_failed_or_stalled_stylesheet_stays_diagnosable() {
    let mut body = MiniBody::new();
    body.links = vec![LinkState::Loading];
    body.reveal_when_ready();
    body.fail_link(0);
    body.flush();
    assert_eq!(body.style, "failed", "missing CSS is reported as failed");

    let mut stalled = MiniBody::new();
    stalled.links = vec![LinkState::Loading];
    stalled.reveal_when_ready();
    stalled.timeout();
    stalled.flush();
    assert_eq!(stalled.style, "timed-out", "a stalled CSS load is reported");
    assert!(stalled.ready, "the window still reveals readable text");
}

#[test]
fn restoring_a_window_rescopes_and_rechecks_its_styles() {
    let mut body = MiniBody::new();
    body.inject_body_content("weather", r#"<div data-gb-app="weather">weather</div>"#);
    body.flush();
    assert!(body.ready, "restore starts from a ready window");
    body.ready = false;
    body.ensure_window_styles();
    body.flush();
    assert!(body.ready, "restore re-runs the style gate");
    body.inject_body_content("weather", r#"<div data-gb-app="weather">weather again</div>"#);
    assert_eq!(body.app_id, "weather", "re-injection keeps the owning app");
    assert_eq!(body.style, "loading", "re-injection clears the stale ready state");
    body.flush();
    assert_eq!(body.style, "ready", "the reused surface finishes ready");
    assert_eq!(
        MiniBody::window_app_id("designer-42"),
        "designer",
        "dynamic window ids resolve to the base app"
    );
}

#[test]
fn narrow_windows_get_a_width_contract_independent_of_the_viewport() {
    let mut window = MiniWindow::new(390.0);
    window.sync_width_state();
    assert!(window.narrow, "390px window is narrow");
    assert_eq!(window.width_state, "narrow", "narrow state is exposed");
    window.width = 1200.0;
    window.sync_width_state();
    assert!(!window.narrow, "1200px window drops the narrow contract");
    assert_eq!(window.width_state, "wide", "wide state is exposed");

    let partial = read_suite("css/desktop/windows-partials/07_window_surface.css");
    for token in [
        "gb-window-narrow",
        "data-gb-window-style",
        "data-gb-window-app",
        "isolation",
    ] {
        assert!(
            partial.contains(token),
            "window surface contract covers {token}"
        );
    }
    assert!(
        read_suite("css/desktop/windows.css").contains("07_window_surface.css"),
        "windows.css ships the surface contract"
    );
    assert!(
        read_repo("botui/ui/suite/desktop.html").contains("windows.css?v=16"),
        "desktop shell requests the new window styles"
    );

    let chrome = read_suite("js/window-manager/03_window_chrome.js");
    for symbol in [
        "_windowAppId",
        "_injectBodyContent",
        "_revealWhenReady",
        "_ensureWindowStyles",
        "_syncWindowWidthState",
        "data-gb-window-style",
        "timed-out",
        "gb-window-narrow",
    ] {
        assert!(
            chrome.contains(symbol),
            "shipped window manager keeps {symbol}"
        );
    }
}
