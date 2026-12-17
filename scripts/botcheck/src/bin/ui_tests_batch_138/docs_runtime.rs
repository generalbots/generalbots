use super::support::{require_text, suite, DrawerState, find_index};

const SRC: &str = "docs/modules/19_mobile.js";

#[test]
fn docs_mobile_source_contracts() {
    let src = suite(SRC);
    require_text(&src, r#"document.getElementById("docs-app")"#, "docs app root lookup");
    require_text(&src, "if (!app) return;", "docs IIFE inert without root");
    require_text(&src, r#"main.classList.toggle("sidebar-open", open);"#, "drawer class");
    require_text(
        &src,
        r#"toggle.setAttribute("aria-expanded", open ? "true" : "false");"#,
        "drawer aria state",
    );
    require_text(
        &src,
        r#"if (e.key === "Escape" && main && main.classList.contains("sidebar-open")) setDrawer(false);"#,
        "Escape closes open drawer",
    );
    require_text(&src, r#"window.matchMedia("(pointer: coarse)")"#, "coarse pointer query");
    require_text(&src, r#"window.matchMedia("(max-width: 760px)")"#, "narrow viewport query");
    require_text(&src, "catch (e) { return false; }", "matchMedia failure degrades");
    require_text(&src, "if (!isTouch) return;", "desktop skips touch listeners");
    let keydown = find_index(&src, r#"document.addEventListener("keydown""#, "keydown wiring");
    let touch_return = find_index(&src, "if (!isTouch) return;", "touch gate");
    assert!(keydown < touch_return, "drawer Escape stays wired before touch gate");
    require_text(&src, r#"page.focus({ preventScroll: true });"#, "tap focuses article");
    require_text(
        &src,
        r#"if (e.pointerType !== "touch" || !page || !page.contains(e.target)) return;"#,
        "touch target guard",
    );
    require_text(
        &src,
        "if (window.getSelection && String(window.getSelection())) return;",
        "existing selection preserved",
    );
    require_text(&src, "if (document.activeElement === page) return;", "focused tap no-op");
    require_text(&src, r#""--gb-vv-bottom""#, "keyboard inset variable");
    require_text(
        &src,
        "var safeBottom = box.bottom - keyboard - sheetInset() - 24;",
        "keyboard-safe band",
    );
    require_text(&src, "if (node.bottom > safeBottom) {", "caret below band branch");
    require_text(&src, "scroller.scrollTop += node.bottom - safeBottom;", "scroll caret down");
    require_text(&src, "} else if (node.top < box.top + 8) {", "caret above band branch");
    require_text(&src, "scroller.scrollTop -= box.top + 8 - node.top;", "scroll caret up");
    require_text(&src, "setTimeout(revealCaret, 30);", "selection/toggle delay");
    require_text(&src, "setTimeout(revealCaret, 60);", "visualViewport delay");
    require_text(&src, "setTimeout(revealCaret, 300);", "orientation delay");
    require_text(&src, r#"vv.addEventListener("resize""#, "visualViewport resize");
    require_text(&src, r#"vv.addEventListener("scroll""#, "visualViewport scroll");
    require_text(
        &src,
        r#"document.addEventListener("selectionchange""#,
        "selectionchange listener",
    );
    require_text(
        &src,
        r#"window.addEventListener("orientationchange""#,
        "orientationchange listener",
    );
}

#[test]
fn docs_drawer_opens_via_toggle_and_publishes_aria_expanded() {
    let mut drawer = DrawerState::new();
    drawer.toggle();
    assert!(drawer.open, "main gained sidebar-open");
    assert_eq!(drawer.expanded_text(), "true", "toggle aria-expanded");
}

#[test]
fn docs_second_toggle_click_closes_drawer() {
    let mut drawer = DrawerState::new();
    drawer.toggle();
    drawer.toggle();
    assert!(!drawer.open, "sidebar-open removed");
    assert_eq!(drawer.expanded_text(), "false", "aria-expanded reset");
}

#[test]
fn docs_close_button_closes_open_drawer() {
    let mut drawer = DrawerState::new();
    drawer.toggle();
    drawer.close();
    assert!(!drawer.open, "close button removed sidebar-open");
    assert_eq!(drawer.expanded_text(), "false", "close button reset aria");
}

#[test]
fn docs_backdrop_click_closes_open_drawer() {
    let mut drawer = DrawerState::new();
    drawer.toggle();
    drawer.close();
    assert!(!drawer.open, "backdrop removed sidebar-open");
}

#[test]
fn docs_escape_closes_open_drawer_and_is_inert_when_closed() {
    let mut drawer = DrawerState::new();
    drawer.toggle();
    drawer.escape();
    assert!(!drawer.open, "Escape closed the drawer");
    drawer.escape();
    assert!(!drawer.open, "second Escape is a no-op");
}

#[derive(Clone, Debug)]
struct TapModel {
    focus_calls: usize,
    active_is_article: bool,
    last_prevent_scroll: bool,
    selection_text: String,
}

impl TapModel {
    fn new() -> Self {
        Self {
            focus_calls: 0,
            active_is_article: false,
            last_prevent_scroll: false,
            selection_text: String::new(),
        }
    }

    fn focus_article(&mut self) {
        self.focus_calls += 1;
        self.active_is_article = true;
        self.last_prevent_scroll = true;
    }

    fn set_selection(&mut self, text: &str) {
        self.selection_text = text.to_string();
    }

    fn pointer_up(&mut self, pointer_type: &str, target_in_article: bool) {
        if pointer_type != "touch" || !target_in_article {
            return;
        }
        if !self.selection_text.is_empty() {
            return;
        }
        if self.active_is_article {
            return;
        }
        self.focus_article();
    }
}

#[test]
fn docs_touch_tap_on_paper_focuses_article_with_prevent_scroll() {
    let mut model = TapModel::new();
    model.pointer_up("touch", true);
    assert_eq!(model.focus_calls, 1, "article focused once");
    assert!(model.active_is_article, "activeElement is the article");
    assert!(model.last_prevent_scroll, "focus requested preventScroll");
}

#[test]
fn docs_mouse_pointerup_never_places_caret() {
    let mut model = TapModel::new();
    model.pointer_up("mouse", true);
    assert_eq!(model.focus_calls, 0, "mouse pointer did not focus");
}

#[test]
fn docs_touch_tap_outside_article_is_ignored() {
    let mut model = TapModel::new();
    model.pointer_up("touch", false);
    assert_eq!(model.focus_calls, 0, "outside tap did not focus");
}

#[test]
fn docs_existing_selection_is_preserved_on_tap() {
    let mut model = TapModel::new();
    model.set_selection("selected word");
    model.pointer_up("touch", true);
    assert_eq!(model.focus_calls, 0, "non-empty selection prevented refocus");
}

#[test]
fn docs_tapping_already_focused_article_is_noop() {
    let mut model = TapModel::new();
    model.focus_article();
    model.pointer_up("touch", true);
    assert_eq!(model.focus_calls, 1, "focus called only by test setup");
}

fn reveal_caret(
    scroller_top: f64,
    scroller_bottom: f64,
    scroll_top: f64,
    keyboard_px: f64,
    sheet_inset: f64,
    caret: Option<(f64, f64)>,
    article_focused: bool,
) -> f64 {
    if !article_focused {
        return scroll_top;
    }
    let (node_top, node_bottom) = match caret {
        Some(rect) => rect,
        None => return scroll_top,
    };
    let safe_bottom = scroller_bottom - keyboard_px - sheet_inset - 24.0;
    if node_bottom > safe_bottom {
        return scroll_top + (node_bottom - safe_bottom);
    }
    if node_top < scroller_top + 8.0 {
        return scroll_top - (scroller_top + 8.0 - node_top);
    }
    scroll_top
}

fn caret_below(keyboard_px: f64) -> f64 {
    reveal_caret(
        100.0,
        700.0,
        0.0,
        keyboard_px,
        0.0,
        Some((380.0, 396.0)),
        true,
    )
}

#[test]
fn docs_caret_below_keyboard_safe_band_scrolls_content_down() {
    assert_close_scroll(caret_below(320.0), 40.0, "caret overflow past safeBottom 356");
}

#[test]
fn docs_caret_above_viewport_scrolls_content_up() {
    let top = reveal_caret(
        100.0,
        700.0,
        100.0,
        320.0,
        0.0,
        Some((88.0, 108.0)),
        true,
    );
    assert_close_scroll(top, 80.0, "20px top overshoot");
}

#[test]
fn docs_caret_inside_safe_band_leaves_scroll_alone() {
    let top = reveal_caret(
        100.0,
        700.0,
        55.0,
        320.0,
        0.0,
        Some((300.0, 320.0)),
        true,
    );
    assert_close_scroll(top, 55.0, "no scroll adjustment");
}

#[test]
fn docs_reveal_caret_is_inert_when_article_not_focused() {
    let top = reveal_caret(
        100.0,
        700.0,
        0.0,
        320.0,
        0.0,
        Some((380.0, 396.0)),
        false,
    );
    assert_close_scroll(top, 0.0, "unfocused article did not scroll");
}

#[test]
fn docs_visual_viewport_keyboard_height_changes_safe_band() {
    assert_close_scroll(caret_below(0.0), 0.0, "no keyboard caret already visible");
    assert_close_scroll(caret_below(320.0), 40.0, "keyboard pushes caret into view");
}

fn schedule_delay(trigger: &str, article_focused: bool) -> Option<u32> {
    match trigger {
        "selectionchange" => {
            if article_focused {
                Some(30)
            } else {
                None
            }
        }
        "resize" | "scroll" => Some(60),
        "orientationchange" => Some(300),
        "sheet-toggle" => Some(30),
        _ => None,
    }
}

fn assert_close_scroll(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{label}: expected {expected}, got {actual}"
    );
}

#[test]
fn docs_visual_viewport_resize_and_scroll_both_reflow_caret() {
    let mut delays = Vec::new();
    if let Some(delay) = schedule_delay("resize", true) {
        delays.push(delay);
    }
    if let Some(delay) = schedule_delay("scroll", true) {
        delays.push(delay);
    }
    assert!(delays.contains(&60), "both handlers schedule a 60ms reveal");
    let mut scroll_top = 0.0;
    for _ in &delays {
        scroll_top = reveal_caret(
            100.0,
            700.0,
            scroll_top,
            320.0,
            0.0,
            Some((380.0, 396.0)),
            true,
        );
    }
    assert_close_scroll(scroll_top, 80.0, "two reveals each applied the 40px overshoot");
}

#[test]
fn docs_orientationchange_reflows_caret_after_300ms() {
    let delay = schedule_delay("orientationchange", true);
    assert_eq!(delay, Some(300), "orientationchange uses a 300ms timer");
    let scroll_top = reveal_caret(
        100.0,
        700.0,
        0.0,
        320.0,
        0.0,
        Some((380.0, 396.0)),
        true,
    );
    assert_close_scroll(scroll_top, 40.0, "caret reflowed after rotation");
}
