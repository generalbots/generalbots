//! Offline regressions for Canvas keyboard isolation (#4481).
//!
//! These checks deliberately inspect the shipped handler rather than launching
//! a browser. The browser gate must still exercise the real title input.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn state_source() -> String {
    fs::read_to_string(root().join("botui/ui/suite/canvas/modules/01_canvas_state_events.js"))
        .expect("canvas keyboard handler source")
}

fn handler(source: &str) -> &str {
    source
        .split_once("C.handleKeyDown = function handleKeyDown(e) {")
        .expect("canvas key handler")
        .1
        .split_once("\n    };\n})();")
        .expect("canvas key handler terminator")
        .0
}

#[test]
fn destructive_and_clipboard_keys_exit_for_text_and_modal_focus() {
    let source = state_source();
    let handler = handler(&source);
    let text_guard = "if (isTextControl(target) || isTextControl(focused)) return;";
    let composed_guard = "if (typeof e.composedPath === \"function\")";
    let modal_guard = "if (isOpenModal(target) || isOpenModal(focused) || !boardIsActive(target)) return;";
    let text_at = handler.find(text_guard).expect("text focus guard");
    let composed_at = handler.find(composed_guard).expect("composed-path focus guard");
    let modal_at = handler.find(modal_guard).expect("modal/board focus guard");
    let delete_at = handler.find("if (key === \"Delete\"").expect("delete dispatch");
    let shortcuts_at = handler.find("if (!mod || e.altKey) return;").expect("shortcut dispatch");
    assert!(text_at < delete_at, "text focus must be guarded before Delete");
    assert!(composed_at < delete_at, "retargeted text focus must be guarded before Delete");
    assert!(text_at < shortcuts_at, "text focus must be guarded before clipboard/history actions");
    assert!(modal_at < delete_at, "modal focus must be guarded before Delete");
    assert!(modal_at < shortcuts_at, "modal focus must be guarded before clipboard/history actions");
}

#[test]
fn board_mount_and_keyboard_cleanup_are_window_scoped() {
    let source = state_source();
    let owners = include_str!("../../../../../botui/ui/suite/canvas/modules/00_board_owner.js");
    let shell = include_str!("../../../../../botui/ui/suite/canvas/canvas.html");
    let order = shell.find("/modules/00_board_owner.js").zip(shell.find("/modules/01_canvas_state_events.js"));
    assert!(matches!(order, Some((owner, state)) if owner < state));
    assert!(source.contains("window.GBCanvasBoards.mount()"));
    assert!(source.contains("var el = C.byId(\"main-canvas\")"));
    assert!(source.contains("if (typeof C.redraw !== \"function\") return false;"));
    assert!(owners.contains("host.querySelector(\"#\" + name)"));
    assert!(owners.contains("window.GBAppLifecycle.onDispose(id, dispose)"));
    assert!(owners.contains("board.releaseKeyboard()"));
    assert!(owners.contains("controller.abort()"));
    assert!(owners.contains("boards.delete(host.id)"));
}

#[test]
fn delete_dispatch_is_single_and_requires_a_selection() {
    let source = state_source();
    let handler = handler(&source);
    let delete_branch = handler
        .split_once("if (key === \"Delete\"")
        .expect("delete branch")
        .1
        .split_once("if (!mod || e.altKey) return;")
        .expect("delete branch end")
        .0;
    assert!(delete_branch.contains("C.selectedElements && C.selectedElements.size"));
    assert!(delete_branch.contains("C.deleteSelected();"));
    assert_eq!(delete_branch.matches("C.deleteSelected();").count(), 1);
    assert!(delete_branch.contains("return;") || delete_branch.contains("}") );
}
