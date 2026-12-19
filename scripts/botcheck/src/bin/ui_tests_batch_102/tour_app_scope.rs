//! Port of webtest-office-fidelity/100_tour_app_scope.js (#3185, #3187).

use super::support::{code_only, forbid_text, line_containing, read, require_text};

const TOUR: &str = "botui/ui/suite/js/tour.js";
const OVERLAY: &str = "botui/ui/suite/js/tour/02_overlay.js";
const DRIVE_HTML: &str = "botui/ui/suite/drive/drive.html";
const DRIVE_EVENTS: &str = "botui/ui/suite/drive/modules/07_events.js";
const DRIVE_INIT: &str = "botui/ui/suite/drive/modules/99_init.js";

use super::tour_model::TourModel;

#[test]
fn tour_scopes_targets_and_waits_for_foreground() {
    let tour = code_only(&read(TOUR));
    let overlay = code_only(&read(OVERLAY));

    require_text(
        &tour,
        "document.getElementById(\"window-body-\" + appId)",
        "appRoot must scope by the app's own window body",
    );
    require_text(&tour, "function appRoot(appId)", "appRoot is missing");
    require_text(&tour, "function foregroundApp()", "foregroundApp is missing");
    require_text(&tour, "T.appRoot = appRoot;", "appRoot must be exported to overlay");
    require_text(
        &overlay,
        "var root = options.root || T.appRoot(appId);",
        "start() must resolve root through appRoot(appId)",
    );

    forbid_text(
        &tour,
        "document.querySelector(step.target)",
        "resolveTarget has no document-wide fallback",
    );
    require_text(
        &tour,
        "if (!step || !root) return null;",
        "resolveTarget must require an app root",
    );
    require_text(
        &tour,
        "if (!root.contains(target)) return null;",
        "target outside app root must be rejected",
    );
    require_text(
        &tour,
        "if (T.runtime.state) {\n      scheduleWaiter(waiter);",
        "waiter blocked by running tour must be rescheduled",
    );
    require_text(
        &tour,
        "function replaceStalePrompt(appId)",
        "stale prompt replacement helper is missing",
    );
    require_text(
        &tour,
        "document.addEventListener(\"gb-window-focus\", onWindowFocus);",
        "engine must follow foreground app changes",
    );
}

#[test]
fn drive_open_selected_button_is_bound_without_inline_handler() {
    let html = read(DRIVE_HTML);
    forbid_text(
        &html,
        "DriveModule.selectedFiles||[]);if(sel.length)",
        "broken inline handler is gone",
    );
    forbid_text(
        &html,
        r"data-path=\\'",
        "doubled backslash escape does not survive",
    );
    let line = match line_containing(&html, "drive-open-selected-btn") {
        Some(line) => line,
        None => "",
    };
    assert!(!line.is_empty(), "open-selected button must carry an id");
    forbid_text(line, "onclick=", "button must not use inline onclick");

    let events = code_only(&read(DRIVE_EVENTS));
    require_text(&events, "function openSelectedFile()", "openSelectedFile is missing");
    require_text(
        &events,
        "openSelectedBtn.addEventListener(\"click\", openSelectedFile)",
        "button is bound with addEventListener",
    );
    let init = code_only(&read(DRIVE_INIT));
    require_text(&init, "bindOpenSelectedButton();", "init binds the button");
    require_text(
        &init,
        "openSelectedFile: openSelectedFile,",
        "action exported on DriveModule",
    );
}

#[test]
fn tour_prompt_only_for_app_in_front() {
    let mut model = TourModel::new();
    model.define_all();
    model.auto_start("chat", false);
    assert_eq!(model.prompt_calls.join(","), "chat");
    assert_eq!(model.prompt_state.as_deref(), Some("chat"));
}

#[test]
fn tour_opening_drive_replaces_stale_chat_prompt() {
    let mut model = TourModel::new();
    model.define_all();
    model.auto_start("chat", false);
    model.active_window_id = Some("drive".to_string());
    model.run_clock(40);
    model.auto_start("drive", false);
    model.run_clock(40);
    assert_eq!(model.prompt_state.as_deref(), Some("drive"));
    assert_eq!(model.prompt_calls.last().map(String::as_str), Some("drive"));
}

#[test]
fn tour_blocked_waiter_is_rescheduled_not_dropped() {
    let mut model = TourModel::new();
    model.define_all();
    model.auto_start("chat", false);
    model.active_window_id = Some("drive".to_string());
    model.auto_start("drive", false);
    model.run_clock(40);
    let before = model.prompt_calls.len();
    model.auto_start("chat", false);
    match model.waiters.get("chat") {
        Some(waiter) => {
            assert!(waiter.timer.is_some(), "blocked waiter needs a retry timer");
        }
        None => assert!(false, "chat waiter must stay pending"),
    }
    model.run_clock(40);
    assert_eq!(model.prompt_calls.len(), before);
}

#[test]
fn tour_missing_target_is_not_borrowed_from_another_app() {
    let mut model = TourModel::new();
    model.define_all();
    let chat_root = match model.app_root("chat") {
        Some(root) => root,
        None => {
            assert!(false, "chat root must exist");
            0
        }
    };
    let chat_body = model.dom.find_id("window-body-chat");
    let chat_app = model.dom.find_id("chat-app");
    assert!(Some(chat_root) == chat_body || Some(chat_root) == chat_app);
    let drive_nav = match model.dom.find_attr("data-tour", "drive.nav") {
        Some(node) => node,
        None => {
            assert!(false, "drive nav node must exist");
            0
        }
    };
    assert!(!model.dom.contains(chat_root, drive_nav));
    assert_eq!(
        model.resolve_target("[data-tour=\"drive.tabs\"]", chat_root),
        None
    );
    let drive_root = match model.app_root("drive") {
        Some(root) => root,
        None => {
            assert!(false, "drive root must exist");
            0
        }
    };
    assert!(model
        .resolve_target("[data-tour=\"drive.nav\"]", drive_root)
        .is_some());
    assert_eq!(model.app_root("integrations"), None);
}

#[test]
fn tour_deferred_waiter_runs_when_app_returns_to_front() {
    let mut model = TourModel::new();
    model.define_all();
    model.auto_start("chat", false);
    model.active_window_id = Some("drive".to_string());
    model.auto_start("drive", false);
    model.run_clock(4);
    assert_eq!(model.prompt_state.as_deref(), Some("drive"));
    model.auto_start("chat", false);
    model.active_window_id = Some("chat".to_string());
    model.run_clock(4);
    assert_eq!(model.prompt_state.as_deref(), Some("chat"));
}
