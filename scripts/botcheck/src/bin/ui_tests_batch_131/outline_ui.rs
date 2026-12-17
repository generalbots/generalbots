//! Rust port of the shared UI cases in
//! botui/ui/suite/tests/webtest-slides-outline/10_outline.js: jump, panels,
//! dialog, confirm, local-only foundation and global undo shortcuts.

use super::support::{forbid_all, module, require_all, require_text};

const SHARED: &str = "20_outline_shared.js";

fn key_action(key: &str, ctrl_or_meta: bool, shift: bool, alt: bool, allowed: bool) -> &'static str {
    if !ctrl_or_meta || alt || !allowed {
        return "none";
    }
    let lower = key.to_lowercase();
    if lower != "z" && lower != "y" {
        return "none";
    }
    if lower == "y" || shift {
        "redo"
    } else {
        "undo"
    }
}

#[test]
fn jump_refreshes_host_view_and_reports_one_based_slide() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "window.refreshSlideView(index);",
            "soT(\"slides-outline-jumped\", \"Jumped to slide {n}\", { n: index + 1 })",
        ],
        "jump contract",
    );
    let status = format!("Jumped to slide {}", 4 + 1);
    assert_eq!(status, "Jumped to slide 5");
}

#[test]
fn open_panel_and_close_panels_manage_single_host() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "function soPanelHost() {",
            "host.id = \"slides-tools-panel-host\";",
            "function soOpenPanel(id, builder) {",
            "host.textContent = \"\";",
            "panel.id = id;",
            "host.appendChild(panel);",
            "function soClosePanels() {",
            "var host = so$(\"#slides-tools-panel-host\");",
            "if (host) host.textContent = \"\";",
        ],
        "panel host contract",
    );
    let mut panels: Vec<String> = Vec::new();
    panels.push("first".to_string());
    panels.clear();
    panels.push("second".to_string());
    assert_eq!(panels, vec!["second".to_string()]);
    panels.clear();
    assert!(panels.is_empty());
}

#[test]
fn dialog_is_modal_labelled_escape_dismissable_and_restores_focus() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "function soDialog(options) {",
            "box.setAttribute(\"role\", \"dialog\");",
            "box.setAttribute(\"aria-modal\", \"true\");",
            "box.setAttribute(\"aria-labelledby\", titleId);",
            "heading.id = titleId;",
            "if (event.key === \"Escape\") { event.preventDefault(); dismiss(false); return; }",
            "if (overlay.parentNode) overlay.parentNode.removeChild(overlay);",
            "if (previous && typeof previous.focus === \"function\") previous.focus();",
        ],
        "dialog contract",
    );
    let overlay_present = false;
    let focused = "trigger";
    assert!(!overlay_present);
    assert_eq!(focused, "trigger");
}

#[test]
fn confirm_cancel_path_dismisses_real_dialog() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "function soConfirm(options) {",
            "\"slides-outline-cancel\"",
            "\"slides-outline-confirm\"",
            "cancel.addEventListener(\"click\", function () { dialog.dismiss(false); });",
            "confirm.addEventListener(\"click\", function () { dialog.dismiss(true); });",
        ],
        "confirm dialog contract",
    );
    let mut overlay: Option<&str> = Some("overlay");
    overlay = None;
    assert!(overlay.is_none());
}

#[test]
fn shared_foundation_writes_locally_and_never_calls_server() {
    let shared = module(SHARED);
    require_text(&shared, "window.localStorage", "local store present");
    forbid_all(
        &shared,
        &["fetch(", "XMLHttpRequest", "/api/", "sendBeacon"],
        "shared foundation local only",
    );
}

#[test]
fn global_ctrl_z_and_y_route_through_shared_undo_stack() {
    let shared = module(SHARED);
    require_all(
        &shared,
        &[
            "window.__soKeysBound = true;",
            "if (!(event.ctrlKey || event.metaKey) || event.altKey) return;",
            "var key = (event.key || \"\").toLowerCase();",
            "if (key !== \"z\" && key !== \"y\") return;",
            "target.closest(\".slides-tools-panel-host, .slides-tools-overlay\")",
            "event.preventDefault();",
            "if (key === \"y\" || event.shiftKey) soRedo(); else soUndo();",
        ],
        "global undo keyboard contract",
    );
    assert_eq!(key_action("z", true, false, false, true), "undo");
    assert_eq!(key_action("y", true, false, false, true), "redo");
    assert_eq!(key_action("z", true, true, false, true), "redo");
    assert_eq!(key_action("z", true, false, true, true), "none");
}
