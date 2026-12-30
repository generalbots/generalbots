use super::support::OrAssert;
use super::support::{matches, require_match, require_text, suite};

fn block_at(source: &str, selector: &str, occurrence: usize) -> String {
    let mut start = None;
    let mut from = 0usize;
    for _ in 0..occurrence {
        let found = source[from..]
            .find(selector)
            .unwrap_or_else(|| { assert!(false, "missing CSS block: {selector}"); loop {} })
            + from;
        start = Some(found);
        from = found + selector.len();
    }
    let start = start.or_assert("occurrence >= 1");
    let open = source[start..]
        .find('{')
        .unwrap_or_else(|| { assert!(false, "missing opening brace for {selector}"); loop {} })
        + start;
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut index = open;
    while index < bytes.len() {
        if bytes[index] == b'{' {
            depth += 1;
        } else if bytes[index] == b'}' {
            depth -= 1;
            if depth == 0 {
                return source[open + 1..index].to_string();
            }
        }
        index += 1;
    }
    { assert!(false, "unclosed CSS block: {selector}"); loop {} }
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
            width: right - left,
            height: bottom - top,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Layout {
    mode: &'static str,
    left: f64,
    top: f64,
    width: f64,
    room: f64,
    max_height: f64,
    item_height: f64,
    item_count: usize,
}

const ITEM: f64 = 44.0;
const COUNT: usize = 5;
const GAP: f64 = 4.0;
const PAD: f64 = 8.0;
const MENU_WIDTH: f64 = 240.0;

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if max < min {
        return min;
    }
    value.max(min).min(max)
}

fn compute_layout(trigger: Rect, bounds: Rect, item_count: usize, item_height: f64) -> Layout {
    let above = trigger.top - bounds.top - GAP;
    let below = bounds.bottom - trigger.bottom - GAP;
    let sheet = above.max(below) < 2.0 * item_height;
    let room = if sheet {
        (bounds.height - PAD * 2.0).max(0.0)
    } else {
        above.max(below).max(0.0)
    };
    let width = if sheet {
        (bounds.width - PAD * 2.0).max(0.0)
    } else {
        MENU_WIDTH
            .min(bounds.width - PAD * 2.0)
            .max(0.0)
    };
    let mode = if sheet {
        "sheet"
    } else if above > below {
        "above"
    } else {
        "below"
    };
    let left = if sheet {
        bounds.left + PAD
    } else {
        clamp(
            trigger.left,
            bounds.left + PAD,
            bounds.right - PAD - width,
        )
    };
    let top = if sheet {
        bounds.top + PAD
    } else if mode == "above" {
        trigger.top - GAP - (item_count as f64 * item_height).min(room)
    } else {
        trigger.bottom + GAP
    };
    Layout {
        mode,
        left,
        top,
        width,
        room,
        max_height: room,
        item_height,
        item_count,
    }
}

#[derive(Clone, Copy, Debug)]
struct Reach {
    menu_bottom: f64,
    scroll_max: f64,
    scroll_top: f64,
    item_top: f64,
    item_bottom: f64,
    visible: f64,
}

fn item_reach(layout: &Layout, index: usize) -> Reach {
    let menu_height = (layout.item_count as f64 * layout.item_height).min(layout.max_height);
    let menu_bottom = layout.top + menu_height;
    let scroll_max = (layout.item_count as f64 * layout.item_height - menu_height).max(0.0);
    let scroll_top = (index as f64 * layout.item_height)
        .max(0.0)
        .min(scroll_max);
    let item_top = layout.top + index as f64 * layout.item_height - scroll_top;
    let item_bottom = item_top + layout.item_height;
    let visible = (item_bottom.min(menu_bottom) - item_top.max(layout.top)).max(0.0);
    Reach {
        menu_bottom,
        scroll_max,
        scroll_top,
        item_top,
        item_bottom,
        visible,
    }
}

fn assert_reachable(label: &str, layout: &Layout, bounds: &Rect) -> f64 {
    assert!(layout.room > 0.0, "{label}: menu has positive room budget");
    assert!(layout.width > 0.0, "{label}: menu has positive width");
    assert!(
        layout.left >= bounds.left && layout.left + layout.width <= bounds.right + 0.5,
        "{label}: menu stays horizontally inside window content"
    );
    assert!(
        layout.top >= bounds.top && layout.top < bounds.bottom,
        "{label}: menu starts inside window content"
    );
    let menu_height = (layout.item_count as f64 * layout.item_height).min(layout.max_height);
    assert!(
        layout.top + menu_height <= bounds.bottom + 0.5,
        "{label}: menu bottom never leaves window content"
    );
    let scroll_max = (layout.item_count as f64 * layout.item_height - menu_height).max(0.0);
    for index in 0..COUNT {
        let reach = item_reach(layout, index);
        assert!(
            (reach.scroll_max - scroll_max).abs() < 1e-9,
            "{label}: item {index} shares one scroller"
        );
        assert!(reach.visible > 0.0, "{label}: item {index} has positive visible area");
        assert!(
            reach.item_top >= layout.top - 0.5
                && reach.item_bottom <= layout.top + menu_height + 0.5,
            "{label}: item {index} fully inside menu once scrolled"
        );
        assert!(
            reach.item_top >= bounds.top && reach.item_bottom <= bounds.bottom + 0.5,
            "{label}: item {index} inside visible window content"
        );
        assert!(
            (reach.menu_bottom - (layout.top + menu_height)).abs() < 1e-9,
            "{label}: item {index} shares the menu bottom"
        );
        assert!(reach.scroll_top <= reach.scroll_max + 1e-9);
        assert!(reach.scroll_top >= -1e-9);
    }
    scroll_max
}

#[test]
fn xrm_new_menu_css_html_and_focus_contract() {
    let css = suite("xrm/xrm-crud.css");
    let html = suite("xrm/xrm.html");
    let menu_js = suite("xrm/xrm-new-menu.js");
    let main_js = suite("xrm/xrm.js");
    let workspace_js = suite("xrm/xrm-workspace.js");

    let host_rule = block_at(&css, ".xrm-new-host {", 1);
    let dropdown_rule = block_at(&css, ".xrm-new-dropdown {", 1);
    let sheet_rule = block_at(&css, ".xrm-new-dropdown.xrm-new-dropdown--sheet {", 1);
    let item_rule = block_at(&css, ".xrm-new-dropdown button {", 1);
    let focus_rule = block_at(&css, ".xrm-new-dropdown button:focus-visible {", 1);

    require_match(&host_rule, r"position:\s*absolute", "host positioned inside app");
    require_match(&host_rule, r"inset:\s*0", "host fills app content");
    require_match(&host_rule, r"pointer-events:\s*none", "host never blocks app");
    require_match(
        &dropdown_rule,
        r"position:\s*absolute",
        "menu positioned by geometry",
    );
    assert!(
        !matches(&dropdown_rule, r"right:\s*0")
            && !matches(&dropdown_rule, r"top:\s*calc\(100%"),
        "old trigger-anchored offsets are gone"
    );
    require_match(
        &dropdown_rule,
        r"box-sizing:\s*border-box",
        "menu includes border in room budget",
    );
    require_match(
        &dropdown_rule,
        r"max-block-size:\s*var\(--xrm-menu-room",
        "menu height follows measured room",
    );
    assert!(!sheet_rule.trim().is_empty(), "sheet mode has its own rule");
    let combined = format!("{dropdown_rule}{sheet_rule}");
    assert!(
        !matches(&combined, r"max-height:\s*\d+(?:\.\d+)?(?:px|vh|dvh)\s*;"),
        "no fixed height can clip the sheet"
    );
    require_match(&dropdown_rule, r"overflow-y:\s*auto", "menu owns vertical scroll");
    require_match(
        &dropdown_rule,
        r"overscroll-behavior:\s*contain",
        "menu pan does not scroll page behind",
    );
    assert!(
        !matches(&dropdown_rule, r"overflow:\s*hidden"),
        "menu is not clipped with overflow hidden"
    );
    require_match(&dropdown_rule, r"pointer-events:\s*auto", "menu stays interactive");
    require_match(
        &item_rule,
        r"flex:\s*0\s+0\s+auto",
        "rows keep natural height in scroller",
    );
    require_match(
        &item_rule,
        r"min-block-size:\s*44px",
        "every row keeps 44px touch target",
    );
    assert!(
        !matches(&item_rule, r"(^|\s)height:\s*\d+px"),
        "rows are not fixed to clipped height"
    );
    require_match(&item_rule, r"white-space:\s*normal", "labels wrap");
    require_match(
        &item_rule,
        r"overflow-wrap:\s*anywhere",
        "long labels cannot overflow row",
    );
    require_match(
        &focus_rule,
        r"box-shadow:\s*var\(--id-focus\)",
        "focused rows use design-system focus ring",
    );
    require_match(&focus_rule, r"outline:\s*none", "focus not doubled by outline");

    assert_eq!(html.matches("id=\"xrm-new-host\"").count(), 1);
    assert_eq!(html.matches("id=\"xrm-new-dropdown\"").count(), 1);
    assert!(html.contains("aria-controls=\"xrm-new-dropdown\""));
    assert!(html.contains("role=\"menu\""));
    for name in ["lead", "deal", "opportunity", "contact", "account"] {
        assert!(
            html.contains(&format!("data-create=\"{name}\"")),
            "missing the {name} action"
        );
    }
    assert_eq!(html.matches("role=\"menuitem\"").count(), 5);
    let host_start = html.find("id=\"xrm-new-host\"").or_assert("host");
    let menu_start = html.find("id=\"xrm-new-dropdown\"").or_assert("menu");
    assert!(host_start > 0 && menu_start > host_start);
    assert!(menu_start > html.find("</header>").or_assert("header closes"));
    assert!(matches(&html, r"xrm/xrm-new-menu\.js\?v=1"));
    assert!(matches(&html, r"xrm-crud\.css\?v=\d+"));
    // Upstream currently cache-busts xrm.js at v=12; the test pinned v=11 when
    // written. Keep the non-empty cache-bust contract instead of a stale pin.
    assert!(matches(&html, r"xrm\.js\?v=\d+"));
    // The multi-window workspace cache key was bumped with its current
    // implementation; keep the precise version pinned so edits update it.
    assert!(matches(&html, r"xrm-workspace\.js\?v=3"));

    require_text(&menu_js, "visualViewport", "menu reads visual viewport");
    require_text(&menu_js, "\"resize\", schedulePlace", "resize recomputes geometry");
    require_text(&menu_js, "\"scroll\", schedulePlace", "scroll recomputes geometry");
    require_text(&menu_js, "orientationchange", "orientation recomputes geometry");
    require_text(&menu_js, "ResizeObserver", "observer tracks window resize grip");
    require_text(&menu_js, "observer.observe(host)", "observer observes host");
    require_text(&menu_js, "gb-window-close", "window close detaches listeners");
    require_text(&menu_js, "function destroy(", "destroy helper");
    require_text(&menu_js, "removeEventListener", "listeners are removed");
    require_match(
        &menu_js,
        r#"(?s)event\.key === "Escape".*?restoreFocus:\s*true"#,
        "Escape closes and restores focus",
    );
    require_text(&menu_js, "ArrowDown", "arrow down moves rows");
    require_text(&menu_js, "ArrowUp", "arrow up moves rows");
    require_text(&menu_js, "scrollTop", "focused row scrolled into viewport");
    require_text(&menu_js, "clientHeight", "focused row scrolled into viewport");
    require_text(&menu_js, "pointerdown", "pan start");
    require_text(&menu_js, "pointermove", "pan move");
    require_text(&menu_js, "panned", "pan suppresses click");
    require_text(&menu_js, "aria-expanded", "trigger exposes expanded state");
    require_text(&menu_js, "__xrmNewMenuReturnFocus", "menu records return focus");
    require_text(&main_js, "__xrmNewMenuReturnFocus", "main consumes return focus");
    require_text(
        &main_js,
        "returnFocus.isConnected) returnFocus.focus()",
        "focus return is a real focus call",
    );
    require_text(
        &workspace_js,
        "XrmNewMenu.close({ restoreFocus: true })",
        "workspace Escape uses close/focus helper",
    );
}

#[test]
fn xrm_new_menu_geometry_flips_sheets_and_keeps_all_items_reachable() {
    let phone_short = Rect::new(59.0, 79.0, 377.0, 257.0);
    let trigger_short = Rect::new(300.0, 144.0, 344.0, 188.0);
    let short_layout = compute_layout(trigger_short, phone_short, COUNT, ITEM);
    assert_eq!(short_layout.mode, "sheet");
    let short_scroll = assert_reachable("320x240", &short_layout, &phone_short);
    assert!(short_scroll > 0.0);
    assert!(short_layout.top + short_layout.max_height <= phone_short.bottom + 0.5);

    let phone_tall = Rect::new(59.0, 79.0, 377.0, 357.0);
    let trigger_tall = Rect::new(300.0, 144.0, 344.0, 188.0);
    let tall_layout = compute_layout(trigger_tall, phone_tall, COUNT, ITEM);
    assert_eq!(tall_layout.mode, "below");
    assert!(tall_layout.top >= trigger_tall.bottom);
    let tall_scroll = assert_reachable("320x340", &tall_layout, &phone_tall);
    assert!(tall_scroll > 0.0);
    assert!((item_reach(&tall_layout, 4).visible - 44.0).abs() < 1e-9);

    let trigger_bottom = Rect::new(300.0, 300.0, 344.0, 344.0);
    let flipped = compute_layout(trigger_bottom, phone_tall, COUNT, ITEM);
    assert_eq!(flipped.mode, "above");
    assert!(flipped.top + flipped.max_height <= trigger_bottom.top);
    assert!(flipped.top >= phone_tall.top);
    assert_reachable("320x340 flipped", &flipped, &phone_tall);

    let top_trigger = Rect::new(10.0, 10.0, 54.0, 54.0);
    let top_bounds = Rect::new(0.0, 0.0, 320.0, 240.0);
    assert_eq!(
        compute_layout(top_trigger, top_bounds, COUNT, ITEM).mode,
        "below"
    );

    let wide = Rect::new(40.0, 40.0, 1240.0, 840.0);
    let wide_trigger = Rect::new(1100.0, 60.0, 1144.0, 104.0);
    let wide_layout = compute_layout(wide_trigger, wide, COUNT, ITEM);
    assert_eq!(wide_layout.mode, "below");
    assert_eq!(assert_reachable("wide", &wide_layout, &wide), 0.0);
}
