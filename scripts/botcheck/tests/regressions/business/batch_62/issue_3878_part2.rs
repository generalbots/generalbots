use super::*;

#[test]
fn slides_undo_one_step_3878() {
    let undo_source = suite("slides/modules/09_undo.js");
    require_text(
        &undo_source,
        "if (!window.__slidesUndoKeysBound) {",
        "undo keydown guard exists",
    );
    require_text(
        &undo_source,
        "document.addEventListener(\"keydown\", onKeyDown); // #3878 — document bubbles once",
        "undo binds keydown once on document",
    );
    require_absent(
        &undo_source,
        r#"window\.addEventListener\(\s*[\"']keydown[\"']"#,
        "undo no longer binds keydown on window",
    );
    let toolbar_source = suite("slides/modules/08_toolbar.js");
    require_text(
        &toolbar_source,
        "if (button._gbSlToggleBound) return; // #3878 — one click, one entry",
        "generic style binding skips toggle buttons",
    );

    // Bold and Italic each record exactly one entry (no double push).
    let mut bold_italic = UndoWorld::boot(None);
    bold_italic.click_bold();
    assert_eq!(bold_italic.depth().undo, 1, "Bold is one history step");
    assert_eq!(bold_italic.writes.len(), 1, "Bold writes the style once");
    bold_italic.click_italic();
    assert_eq!(bold_italic.depth().undo, 2, "Italic is a second history step");
    assert_eq!(bold_italic.writes.len(), 2, "Italic writes the style once");
    assert_eq!(bold_italic.style.font_weight, "bold", "Bold is applied");
    assert_eq!(bold_italic.style.font_style, "italic", "Italic is applied");

    // Toggling Bold off is one step, not two overlapping writes.
    let mut toggle_off = UndoWorld::boot(None);
    toggle_off.click_bold();
    toggle_off.click_bold();
    assert_eq!(
        toggle_off.style.font_weight, "normal",
        "the second click really turns Bold off"
    );
    assert_eq!(
        toggle_off.depth().undo,
        2,
        "on and off are two entries, not three"
    );
    assert_eq!(toggle_off.writes.len(), 2, "each click writes once");

    // Ctrl+Z once restores the state after the first formatting step.
    let mut keyboard = UndoWorld::boot(None);
    keyboard.click_bold();
    keyboard.click_italic();
    let writes = keyboard.writes.len();
    let event = keyboard.press("z", true, false, false, false);
    assert!(event.default_prevented, "the history handles the chord");
    let depth = keyboard.depth();
    assert!(
        depth.undo == 1 && depth.redo == 1,
        "exactly one entry moves to redo"
    );
    assert_eq!(keyboard.style.font_weight, "bold", "Bold survives");
    assert_eq!(keyboard.style.font_style, "normal", "Italic is undone");
    assert_eq!(
        keyboard.writes.len(),
        writes + 1,
        "one inverse write for keyboard undo"
    );
    let keyboard_state = keyboard.style_state();

    // One Undo button click restores the same step-1 state.
    let mut button = UndoWorld::boot(None);
    button.click_bold();
    button.click_italic();
    let writes = button.writes.len();
    button.do_undo();
    let depth = button.depth();
    assert!(
        depth.undo == 1 && depth.redo == 1,
        "exactly one entry moves to redo"
    );
    assert_eq!(button.style.font_weight, "bold", "Bold survives");
    assert_eq!(button.style.font_style, "normal", "Italic is undone");
    assert_eq!(button.writes.len(), writes + 1, "one inverse write");
    let button_state = button.style_state();
    assert_eq!(
        button_state, keyboard_state,
        "the shortcut and the button agree"
    );

    // A third independent action is still one entry per undo.
    let mut three = UndoWorld::boot(Some("24px"));
    three.click_bold();
    three.click_italic();
    three.click_size();
    assert_eq!(three.depth().undo, 3, "three actions are three entries");
    assert_eq!(
        three.style.font_size, "48px",
        "the size action applied"
    );
    three.press("z", true, false, false, false);
    assert_eq!(three.depth().undo, 2, "one Ctrl+Z leaves two entries");
    assert_eq!(
        three.style.font_size, "24px",
        "the size step is undone"
    );
    assert_eq!(
        three.style.font_style, "italic",
        "Italic is still applied"
    );
    three.do_undo();
    assert_eq!(
        three.depth().undo,
        1,
        "one button click leaves one entry"
    );
    assert_eq!(three.style.font_style, "normal", "Italic is undone");

    // Ctrl+Y and Ctrl+Shift+Z each redo exactly one step.
    let mut redo = UndoWorld::boot(None);
    redo.click_bold();
    redo.click_italic();
    redo.press("z", true, false, false, false);
    redo.press("z", true, false, false, false);
    assert!(
        redo.depth().undo == 0 && redo.depth().redo == 2,
        "two undos"
    );
    redo.press("y", true, false, false, false);
    assert!(
        redo.depth().undo == 1 && redo.depth().redo == 1,
        "Ctrl+Y redoes one"
    );
    assert_eq!(redo.style.font_weight, "bold", "the Bold step is back");
    assert_eq!(redo.style.font_style, "normal", "Italic is still undone");
    redo.press("z", true, false, true, false);
    assert!(
        redo.depth().undo == 2 && redo.depth().redo == 0,
        "Ctrl+Shift+Z redoes one"
    );
    assert_eq!(redo.style.font_style, "italic", "the Italic step is back");

    // Meta+Z is the same single step (platform equivalent).
    let mut meta = UndoWorld::boot(None);
    meta.click_bold();
    meta.click_italic();
    meta.press("z", false, true, false, false);
    assert!(
        meta.depth().undo == 1 && meta.depth().redo == 1,
        "one step on macOS"
    );
    assert_eq!(meta.style.font_weight, "bold", "Bold survives");
    assert_eq!(meta.style.font_style, "normal", "Italic is undone");

    // A text field keeps its native Undo.
    let mut field = UndoWorld::boot(None);
    field.click_bold();
    let depth = field.depth();
    let writes = field.writes.len();
    let event = field.press("z", true, false, false, true);
    assert!(
        !event.default_prevented,
        "the editor does not consume the chord"
    );
    assert!(
        field.depth().undo == depth.undo && field.depth().redo == depth.redo,
        "the slide history is untouched"
    );
    assert_eq!(field.writes.len(), writes, "nothing is written");
}
