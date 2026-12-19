use super::support::{require_match, require_text, suite};
use super::swipe_model::SwipeApp;

const SOURCE: &str = "mail/modules/09c_mail_swipe.js";

#[test]
fn swipe_source_delegates_and_captures_identity() {
    let source = suite(SOURCE);
    require_text(&source, "var THRESHOLD = 60;", "swipe threshold");
    require_text(&source, "var VERTICAL_LIMIT = 40;", "vertical limit");
    require_match(
        &source,
        r##"document\.querySelectorAll\("#mail-list \.mail-item"\)"##,
        "rows are delegated from #mail-list",
    );
    require_text(
        &source,
        "list.addEventListener(\"pointerdown\", onPointerDown);",
        "list pointerdown delegation",
    );
    require_text(
        &source,
        "list.addEventListener(\"pointermove\", onPointerMove);",
        "list pointermove delegation",
    );
    require_text(
        &source,
        "list.addEventListener(\"pointerup\", onPointerUp);",
        "list pointerup delegation",
    );
    require_text(
        &source,
        "list.addEventListener(\"pointercancel\", onPointerCancel);",
        "pointercancel listener",
    );
    require_text(
        &source,
        "list.addEventListener(\"lostpointercapture\", onLostCapture);",
        "lost capture listener",
    );
    require_match(&source, r"threadId:\s*rowId\(row\)", "conversation captured on pointerdown");
    require_match(
        &source,
        r"rowId\(row\) === target\.threadId",
        "morph rewrite cancels the gesture",
    );
    require_match(
        &source,
        r"api\.archiveIds\(\[threadId\], scope\)",
        "captured thread dispatched once",
    );
    require_match(
        &source,
        r##"document\.addEventListener\("htmx:afterSwap""##,
        "HTMX swap resets gestures",
    );
    require_text(&source, "if (pointerCount() > 1)", "multitouch branch");
    require_text(&source, "suppressed = true;", "second finger suppresses the gesture");
    require_text(&source, "if (dx >= -THRESHOLD)", "direction reversal branch");
    require_text(&source, "-dx <= 1.5 * dy", "diagonal swipe cancellation");
    require_text(&source, "if (dy > VERTICAL_LIMIT)", "vertical travel cancellation");
    require_text(
        &source,
        "var threadId = completed && api ? target.threadId : \"\";",
        "dispatch uses captured thread id",
    );
}

#[test]
fn swipe_cancellations_archive_nothing() {
    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(0), "left move arms Archive");
    app.pointer_move(1, 239.0, 103.0);
    assert!(!app.armed(0), "direction reversal clears the reveal");
    app.pointer_up(1, 239.0, 103.0, None);
    assert!(app.archives.is_empty(), "reversed swipe archives nothing");

    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(0));
    app.pointer_move(1, 237.0, 195.0);
    assert!(!app.armed(0), "vertical scroll clears the armed state");
    app.pointer_up(1, 237.0, 195.0, None);
    assert!(app.archives.is_empty(), "releasing after a scroll archives nothing");

    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(0));
    app.pointer_down(2, 200.0, 120.0, None);
    assert!(!app.armed(0), "second pointer cancels the reveal");
    app.pointer_up(2, 200.0, 120.0, None);
    assert!(app.archives.is_empty(), "second finger release does not confirm");
    app.pointer_up(1, 140.0, 101.0, None);
    assert!(app.archives.is_empty(), "cancelled first finger dispatches nothing");

    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    app.pointer_cancel(1);
    assert!(!app.armed(0), "pointercancel clears the reveal");
    app.pointer_up(1, 140.0, 101.0, None);
    assert!(app.archives.is_empty(), "cancelled pointer cannot archive");
}

#[test]
fn completed_swipe_archives_once_and_recovers_after_lost_capture() {
    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(0));
    app.pointer_up(1, 140.0, 101.0, None);
    assert_eq!(app.archives.len(), 1, "one completed swipe dispatches once");
    assert_eq!(app.archives[0].ids, vec!["thread-1".to_string()]);
    assert_eq!(app.archives[0].scope, "thread");
    assert!(!app.armed(0), "reveal cleared after dispatch");
    app.pointer_up(1, 140.0, 101.0, None);
    assert_eq!(app.archives.len(), 1, "repeated pointerup does not replay");

    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    app.lost_capture(1);
    assert!(!app.armed(0));
    assert!(app.archives.is_empty());
    app.pointer_down(3, 240.0, 100.0, None);
    app.pointer_move(3, 140.0, 101.0);
    assert!(app.armed(0), "fresh swipe still arms after abandoned pointer");
    app.pointer_up(3, 140.0, 101.0, None);
    assert_eq!(app.archives.len(), 1);
    app.pointer_up(1, 140.0, 101.0, None);
    assert_eq!(app.archives.len(), 1, "late abandoned pointer up does not replay");
}

#[test]
fn list_swap_and_replacement_cancel_and_rebind() {
    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    app.htmx_after_swap_all();
    assert!(!app.armed(0), "list swap clears the stale reveal");
    app.pointer_up(1, 140.0, 101.0, None);
    assert!(app.archives.is_empty(), "row from swapped list cannot archive");

    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    let old_node = app.list[0];
    app.replace_list("thread-7");
    app.htmx_after_swap_all();
    assert!(!app.nodes[old_node].armed, "parent swap clears detached row reveal");
    app.pointer_down(2, 240.0, 100.0, None);
    app.pointer_move(2, 140.0, 101.0);
    assert!(app.armed(0), "replacement list is bound and its row arms");
    app.pointer_up(2, 140.0, 101.0, None);
    assert_eq!(app.archives.len(), 1);
    assert_eq!(app.archives[0].ids, vec!["thread-7".to_string()]);
}

#[test]
fn removed_or_rewritten_row_cannot_archive_replacement() {
    let mut app = SwipeApp::boot(&["thread-1", "thread-2"]);
    app.pointer_down(1, 240.0, 100.0, Some(app.list[0]));
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(0));
    let replacement = app.swap(0, "thread-3");
    app.pointer_up(1, 140.0, 101.0, Some(replacement));
    assert!(app.archives.is_empty(), "removed row cannot archive its replacement");
    assert!(!app.armed(0), "replacement row is not left armed");
    app.pointer_down(4, 240.0, 100.0, Some(app.list[1]));
    app.pointer_move(4, 140.0, 101.0);
    assert!(app.armed(1));
    app.pointer_up(4, 140.0, 101.0, Some(app.list[1]));
    assert_eq!(app.archives.len(), 1);
    assert_eq!(app.archives[0].ids, vec!["thread-2".to_string()]);

    let mut app = SwipeApp::boot(&["thread-1"]);
    app.pointer_down(1, 240.0, 100.0, None);
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(0));
    app.rewrite_thread(0, "thread-9");
    app.pointer_up(1, 140.0, 101.0, None);
    assert!(app.archives.is_empty(), "rewritten row archives neither thread");
    assert!(!app.armed(0), "rewritten reveal is cleared");
}

#[test]
fn second_finger_on_other_row_and_cancelled_list_snapshot_unchanged() {
    let mut app = SwipeApp::boot(&["thread-1", "thread-2", "thread-3"]);
    let before = app.snapshot();
    app.pointer_down(1, 240.0, 100.0, Some(app.list[1]));
    app.pointer_move(1, 140.0, 101.0);
    assert!(app.armed(1));
    app.pointer_down(2, 220.0, 140.0, Some(app.list[0]));
    assert!(!app.armed(1) && !app.armed(0));
    assert!(app.archives.is_empty());
    app.pointer_up(2, 220.0, 140.0, Some(app.list[0]));
    app.pointer_up(1, 140.0, 101.0, Some(app.list[1]));
    assert!(app.archives.is_empty());
    assert_eq!(app.snapshot(), before, "cancelled two-finger gesture changes nothing");
    app.pointer_down(5, 240.0, 100.0, Some(app.list[1]));
    app.pointer_move(5, 140.0, 101.0);
    app.pointer_up(5, 140.0, 101.0, Some(app.list[1]));
    assert_eq!(app.archives.len(), 1);
    assert_eq!(app.archives[0].ids, vec!["thread-2".to_string()]);
    app.pointer_cancel(1);

    let mut app = SwipeApp::boot(&["thread-1", "thread-2", "thread-3"]);
    let before = app.snapshot();
    app.pointer_down(1, 240.0, 100.0, Some(app.list[1]));
    app.pointer_move(1, 140.0, 101.0);
    app.pointer_cancel(1);
    assert!(app.archives.is_empty());
    assert_eq!(app.list.len(), 3, "cancel neither adds nor removes rows");
    assert_eq!(app.snapshot(), before, "cancel restores exact list order and state");
    app.pointer_up(1, 140.0, 101.0, Some(app.list[1]));
    assert_eq!(app.snapshot(), before, "late up leaves the list untouched");
}
