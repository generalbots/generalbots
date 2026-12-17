use super::*;

#[test]
fn slides_format_toggle_3877() {
    let toolbar = suite("slides/modules/08_toolbar.js");
    require_text(
        &toolbar,
        "key: \"font_weight\", on: \"bold\"",
        "Bold toggle spec",
    );
    require_text(
        &toolbar,
        "key: \"font_style\", on: \"italic\"",
        "Italic toggle spec",
    );
    require_text(
        &toolbar,
        "button._gbSlToggleBound = true;",
        "toggle buttons mark themselves as bound",
    );
    require_text(
        &toolbar,
        "if (button._gbSlToggleBound) return; // #3878 — one click, one entry",
        "generic style binding skips toggle buttons",
    );
    require_text(
        &toolbar,
        "window.GBSlidesToolbar = { sync: syncToolbar };",
        "toolbar sync is exported",
    );
    let canvas = suite("slides/modules/03_canvas.js");
    require_text(
        &canvas,
        "function slidesSyncFormatToolbar()",
        "selection sync helper exists",
    );
    require_text(
        &canvas,
        "slidesSyncFormatToolbar();",
        "selection changes sync the toolbar",
    );
    require_text(
        &canvas,
        "el.style.outline = \"none\";",
        "deselect clears element outlines",
    );

    let mut world = FormatWorld::new();

    // 1. Mouse on a selection: one click, one write, one undo entry, bold mark.
    world.select_element("el_1");
    assert!(!world.bold_pressed, "selection starts unpressed");
    assert_eq!(world.requests.len(), 0, "selecting an element writes nothing");
    world.click_bold();
    assert_eq!(world.requests.len(), 1, "Bold on sends exactly one request");
    assert_one_request(&world, "font_weight", "bold", "Bold on");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_weight.as_str()),
        Some("bold"),
        "Bold on marks the element"
    );
    require_match(
        &world.inline_style("el_1"),
        r"font-weight:\s*bold",
        "resulting markup carries font-weight:bold",
    );
    assert!(world.bold_pressed, "Bold on reports pressed");
    assert!(!world.italic_pressed, "Italic stays unpressed");
    assert_eq!(
        world.undo_entries.len(),
        1,
        "Bold on records one undo entry"
    );
    assert_eq!(
        world.undo_entries[0]
            .before
            .get("font_weight")
            .map(String::as_str),
        Some("normal")
    );
    assert_eq!(
        world.undo_entries[0]
            .after
            .get("font_weight")
            .map(String::as_str),
        Some("bold"),
        "undo entry holds the real before/after"
    );

    // 2. Keyboard off: one Ctrl+B, one write, weight returns to normal.
    assert!(world.keydown("b"), "Ctrl+B is handled");
    assert_eq!(world.requests.len(), 2, "Bold off sends exactly one request");
    assert_one_request(&world, "font_weight", "normal", "Bold off");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_weight.as_str()),
        Some("normal"),
        "Bold off restores normal weight"
    );
    require_match(
        &world.inline_style("el_1"),
        r"font-weight:\s*normal",
        "resulting markup carries font-weight:normal",
    );
    assert!(!world.bold_pressed, "Bold off reports unpressed");
    assert_eq!(
        world.undo_entries.len(),
        2,
        "Bold off records one undo entry"
    );
    assert_eq!(
        world.undo_entries[1]
            .before
            .get("font_weight")
            .map(String::as_str),
        Some("bold")
    );
    assert_eq!(
        world.undo_entries[1]
            .after
            .get("font_weight")
            .map(String::as_str),
        Some("normal"),
        "off entry goes bold -> normal"
    );
    assert!(
        world.activity_edit == 2 && world.activity_snapshot == 2,
        "one activity record per click"
    );

    // 3. Pressed state follows the element, not the last click.
    world.set_font_weight("el_2", "bold");
    world.select_element("el_2");
    assert!(world.bold_pressed, "a bold element selects as pressed");
    world.select_element("el_1");
    assert!(!world.bold_pressed, "a cleared element selects as unpressed");
    world.deselect_all();
    assert!(
        !world.bold_pressed && !world.italic_pressed,
        "deselecting clears both pressed states"
    );

    // 4. Collapsed caret inside the text box: one click, one write, per toggle.
    world.set_caret_owner("el_1");
    let before_caret = world.requests.len();
    world.click_italic();
    assert_eq!(
        world.requests.len(),
        before_caret + 1,
        "caret: Italic on sends one request"
    );
    assert_one_request(&world, "font_style", "italic", "caret Italic on");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_style.as_str()),
        Some("italic"),
        "caret: Italic marks the element owning the caret"
    );
    assert!(world.italic_pressed, "caret: Italic reports pressed");
    world.click_italic();
    assert_eq!(
        world.requests.len(),
        before_caret + 2,
        "caret: Italic off sends one request"
    );
    assert_one_request(&world, "font_style", "normal", "caret Italic off");
    assert_eq!(
        world.element("el_1").map(|el| el.style.font_style.as_str()),
        Some("normal"),
        "caret: Italic off restores normal style"
    );
    require_match(
        &world.inline_style("el_1"),
        r"font-style:\s*normal",
        "caret: resulting markup carries font-style:normal",
    );
    assert!(!world.italic_pressed, "caret: Italic off reports unpressed");
    assert_eq!(
        world.undo_entries.len(),
        4,
        "caret: one undo entry per activation"
    );
    assert!(!world.bold_pressed, "caret: Bold stays unpressed");
    assert_eq!(
        world.element("el_2").map(|el| el.style.font_weight.as_str()),
        Some("bold"),
        "caret: other elements are untouched"
    );

    // No update ever carried both the on and the off value.
    for (index, request) in world.requests.iter().enumerate() {
        assert_eq!(
            request.style.len(),
            1,
            "request {index} is a single coherent change"
        );
    }
}
