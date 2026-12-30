use super::super::util::{read, LOCALES};
use super::*;
use super::diff_viewer_part2::*;

#[test]
fn issue_3495_diff_nav_and_editor_contract() {
    let info = stats("one\ntwo\nthree\nfour\nfive", "one\nTWO\nthree\nFOUR\nfive");
    assert_eq!(info.changed, vec![2, 4]);
    assert_eq!(info.added, 2);
    assert_eq!(info.removed, 2);

    let text = "one\ntwo\nthree";
    assert_eq!(line_offset(text, 1), 0);
    assert_eq!(line_offset(text, 2), 4);
    assert_eq!(line_offset(text, 3), 8);
    assert_eq!(line_end_offset(text, 2), 7);
    assert_eq!(line_at_offset(text, 4), 2);
    assert_eq!(line_at_offset(text, 7), 2);
    assert_eq!(line_at_offset(text, 8), 3);
    assert_eq!(clamp_line(text, 99), 3);
    assert_eq!(
        normalize_caret(text, Some((99, 3))),
        Caret { start: 13, end: 13 }
    );
    assert_eq!(next_change_line(&[2, 4], 1, 1), 2);
    assert_eq!(next_change_line(&[2, 4], 2, 1), 4);
    assert_eq!(next_change_line(&[2, 4], 4, 1), 2);
    assert_eq!(next_change_line(&[2, 4], 2, -1), 4);
    assert_eq!(next_change_line(&[2, 4], 3, -1), 2);
    assert_eq!(change_index(&[2, 4], 4), 2);
    assert_eq!(change_index(&[2, 4], 3), 0);

    let mut editor = EditorModel::boot();
    editor.open_vibe("a.txt", None);
    assert!(editor.buffers.contains_key("a.txt"));
    let offset2 = line_offset("one\ntwo\nthree\nfour\nfive", 2);
    editor.set_selection_range("a.txt", offset2, offset2);
    editor.set_scroll_top("a.txt", 40);
    editor.keyup("a.txt");
    assert_eq!(editor.buffers["a.txt"].caret.start, 4);

    editor.open_vibe("b.txt", None);
    assert_eq!(editor.active, "b.txt");
    assert!(editor.tabs.iter().any(|tab| tab == "a.txt"));
    editor.click_tab("a.txt");
    assert_eq!(editor.active, "a.txt");
    assert_eq!(editor.buffers["a.txt"].textarea.selection_start, 4);
    assert_eq!(editor.buffers["a.txt"].textarea.scroll_top, 40);

    let b_offset3 = line_offset("alpha\nbeta\ngamma\ndelta", 3);
    editor.set_selection_range("b.txt", b_offset3, b_offset3);
    editor.set_scroll_top("b.txt", 25);
    editor.keyup("b.txt");
    editor.click_tab("b.txt");
    assert_eq!(editor.active, "b.txt");
    assert_eq!(editor.buffers["b.txt"].textarea.selection_start, b_offset3);
    assert_eq!(editor.buffers["b.txt"].textarea.scroll_top, 25);

    let mut editor = EditorModel::boot();
    editor.open_vibe("a.txt", None);
    let edited = "one\nTWO\nthree\nFOUR\nfive";
    editor.set_value_and_input("a.txt", edited);
    assert_eq!(editor.changed_rows.len(), 1);
    editor.click_changed_row(0);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 2)
    );
    assert_eq!(editor.position_text, "Line 2 · change 1 of 2");
    editor.step_change(1);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );
    assert_eq!(editor.position_text, "Line 4 · change 2 of 2");
    editor.step_change(1);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 2)
    );
    editor.step_change(-1);
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );

    editor.toggle_compare();
    let overlay = editor.compare.as_ref();
    assert!(overlay.is_some());
    if let Some(overlay) = overlay {
        assert!(!overlay.hidden);
        assert!(overlay.rows.iter().any(|row| row.line == 4));
    }
    editor.compare_click_line(4);
    assert!(editor.compare.as_ref().map(|c| c.hidden).unwrap_or(false));
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );
    editor.focus_textarea("a.txt");
    assert!(editor.keydown(true, false, "ArrowDown"));
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 2)
    );
    assert!(editor.keydown(true, false, "ArrowUp"));
    assert_eq!(
        editor.buffers["a.txt"].textarea.selection_start,
        line_offset(edited, 4)
    );

    let mut editor = EditorModel::boot();
    editor.open_vibe("b.txt", Some(3));
    assert!(editor.buffers.contains_key("b.txt"));
    let b_value = editor.buffers["b.txt"].value.clone();
    assert_eq!(
        editor.buffers["b.txt"].textarea.selection_start,
        line_offset(&b_value, 3)
    );
    assert_eq!(editor.position_text, "Line 3 · No changes");
    editor.open_vibe("b.txt", Some(2));
    assert_eq!(
        editor.buffers["b.txt"].textarea.selection_start,
        line_offset(&b_value, 2)
    );

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-system.ftl"));
        for key in ["editor-change-line", "editor-change-index"] {
            assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
        }
    }
    let page = read("botui/ui/suite/editor.html");
    let mut previous: i64 = -1;
    for file in [
        "03b_editor_diff.js",
        "03c_editor_nav.js",
        "04_editor_changes.js",
        "04b_editor_navigation.js",
    ] {
        let at = page.find(file).map(|v| v as i64).unwrap_or(-1);
        assert!(at != -1, "{file} is loaded");
        assert!(at > previous, "{file} loads in order");
        previous = at;
    }
    let changes = read("botui/ui/suite/editor/modules/04_editor_changes.js");
    assert!(changes.contains("rememberPosition"));
    assert!(changes.contains("restorePosition"));
    assert!(changes.contains("closest(\".editor-diff-line\")"));
    assert!(changes.contains("openVibe(path, line)"));
    assert!(changes.contains("rememberCaret"));
    assert!(changes.contains("aria-keyshortcuts\", \"Alt+ArrowDown"));
    assert!(changes.contains("aria-keyshortcuts\", \"Alt+Shift+C"));
    let navigation = read("botui/ui/suite/editor/modules/04b_editor_navigation.js");
    assert!(navigation.contains("event.key !== \"ArrowDown\""));
    assert!(navigation.contains("event.shiftKey"));
    let ask = read("botui/ui/suite/editor/editor-ask.js");
    assert!(ask.contains(".editor-file-pane:not([hidden]) .editor-file-textarea"));
}
