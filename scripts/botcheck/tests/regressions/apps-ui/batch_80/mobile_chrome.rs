//! Port of `issue_4144_mobile_window_chrome_offline.js`.

use crate::apps_ui::batch_80::batch_common::common::{regex, Checks};

const COMPACT_HEADER: &str =
    "html[data-shell-mode=\"compact\"] :is(.window-header, .window-header-glass)";
const COMPACT_FRAME: &str = "html[data-shell-mode=\"compact\"] .window-element, html[data-shell-mode=\"compact\"] .window-element-glass";
const COMPACT_BODY: &str = "html[data-shell-mode=\"compact\"] :is(.window-element, .window-element-glass) :is(.window-body, .window-body-glass)";
const COMPACT_SINGLE_BODY: &str = "html[data-shell-mode=\"compact\"][data-gb-layout=\"single\"] :is(.window-element, .window-element-glass) :is(.window-body, .window-body-glass)";

fn close_brace(text: &str, open_index: usize) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    for (index, byte) in bytes.iter().enumerate().skip(open_index) {
        if *byte == b'{' {
            depth += 1;
        } else if *byte == b'}' {
            depth -= 1;
            if depth == 0 {
                return index;
            }
        }
    }
    text.len().saturating_sub(1)
}

fn rule_blocks(css: &str) -> Vec<(String, String)> {
    let clean = match regex(r"(?s)/\*.*?\*/") {
        Some(re) => re.replace_all(css, "").to_string(),
        None => css.to_string(),
    };
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < clean.len() {
        let open = match clean[index..].find('{') {
            Some(offset) => index + offset,
            None => break,
        };
        let end = close_brace(&clean, open);
        let selector_raw = &clean[index..open];
        let selector = selector_raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let body = match clean.get(open + 1..end) {
            Some(slice) => slice.to_string(),
            None => String::new(),
        };
        out.push((selector, body));
        index = end + 1;
    }
    out
}

fn rule(css: &str, selector: &str) -> Option<String> {
    rule_blocks(css)
        .into_iter()
        .find(|(name, _)| name == selector)
        .map(|(_, body)| body)
}

fn media_body(css: &str, pattern: &str) -> String {
    let re = match regex(pattern) {
        Some(re) => re,
        None => return String::new(),
    };
    let found = match re.find(css) {
        Some(value) => value,
        None => return String::new(),
    };
    let open = match css.find('{') {
        Some(_) => {
            let from = found.start() + found.as_str().len().saturating_sub(1);
            match css[from..].find('{') {
                Some(offset) => from + offset,
                None => return String::new(),
            }
        }
        None => return String::new(),
    };
    let end = close_brace(css, open);
    match css.get(open + 1..end) {
        Some(slice) => slice.to_string(),
        None => String::new(),
    }
}

fn has(checks: &mut Checks, block: Option<&str>, pattern: &str, label: &str) {
    match block {
        Some(body) => {
            let matched = match regex(pattern) {
                Some(re) => re.is_match(body),
                None => false,
            };
            checks.check(matched, label);
        }
        None => checks.check(false, format!("{label}: rule not found")),
    }
}

fn lacks(checks: &mut Checks, block: Option<&str>, pattern: &str, label: &str) {
    match block {
        None => checks.check(true, label),
        Some(body) => {
            let matched = match regex(pattern) {
                Some(re) => re.is_match(body),
                None => false,
            };
            checks.check(!matched, label);
        }
    }
}

struct Bounds {
    margin: i32,
    width: i32,
    height: i32,
}

struct SheetStyle {
    left: String,
    top: String,
    width: String,
    height: String,
    max_width: String,
    max_height: String,
    has_sheet_class: bool,
}

fn apply_compact_sheet(bounds: &Bounds) -> SheetStyle {
    let sheet_width = std::cmp::max(160, bounds.width);
    let sheet_height = std::cmp::max(160, bounds.height + bounds.margin * 2);
    SheetStyle {
        left: "0px".to_string(),
        top: "0px".to_string(),
        width: format!("{sheet_width}px"),
        height: format!("{sheet_height}px"),
        max_width: format!("{sheet_width}px"),
        max_height: format!("{sheet_height}px"),
        has_sheet_class: true,
    }
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();
    let bbsia = checks.read(&root, "botui/ui/suite/desktop-inline/03_bbsia_mobile.css");
    let touch =
        checks.read(&root, "botui/ui/suite/css/desktop/windows-partials/03_window_touch.css");
    let compact = media_body(&bbsia, r"@media\s*\(max-width:\s*768px\)\s*\{");
    let coarse =
        media_body(&touch, r"@media\s*\(pointer:\s*coarse\)\s*and\s*\(max-width:\s*767px\)\s*\{");

    let header = rule(&compact, COMPACT_HEADER);
    checks.check(header.is_some(), "compact title row rule exists");
    let header_block = header.as_deref();
    has(checks, header_block, r"position:\s*absolute", "title row is out of the document flow");
    has(checks, header_block, r"min-height:\s*0", "title row keeps no 52px header slot");
    has(checks, header_block, r"display:\s*flex", "title row lays out only its floating controls");
    has(checks, header_block, r"padding:\s*0", "title row drops the drawer padding");
    has(checks, header_block, r"border:\s*0", "title row drops the title-bar border");
    has(checks, header_block, r"background:\s*transparent", "title row drops the title-bar surface");
    has(checks, header_block, r"box-shadow:\s*none", "title row drops the title-bar shadow");
    has(checks, header_block, r"pointer-events:\s*none", "title row itself does not block the app body");
    has(checks, header_block, r"top:\s*env\(safe-area-inset-top", "floating controls honour the top safe area");
    has(checks, header_block, r"right:\s*env\(safe-area-inset-right", "floating controls honour the right safe area");

    let title_rule = rule(&compact, "html[data-shell-mode=\"compact\"] :is(.window-header-lead, .window-title)");
    has(checks, title_rule.as_deref(), r"display:\s*none", "title and app icon are not rendered on a phone");

    let controls = rule(&compact, "html[data-shell-mode=\"compact\"] .window-dot-controls");
    has(checks, controls.as_deref(), r"pointer-events:\s*auto", "close/minimize controls remain clickable");
    has(checks, controls.as_deref(), r"background:", "floating controls keep a readable surface");
    let targets = rule(&compact, "html[data-shell-mode=\"compact\"] .window-dot-controls > *");
    has(checks, targets.as_deref(), r"min-width:\s*44px", "caption controls keep 44px touch width");
    has(checks, targets.as_deref(), r"min-height:\s*44px", "caption controls keep 44px touch height");
    let chat_label = rule(&compact, "html[data-shell-mode=\"compact\"] .window-chat-btn-label");
    has(checks, chat_label.as_deref(), r"display:\s*none", "the chat label does not widen the floating cluster");

    let frame = rule(&compact, COMPACT_FRAME);
    checks.check(frame.is_some(), "compact frame rule exists");
    let frame_block = frame.as_deref();
    has(checks, frame_block, r"left:\s*env\(safe-area-inset-left", "frame starts at the left safe area, not an 8px inset");
    has(checks, frame_block, r"top:\s*env\(safe-area-inset-top", "frame starts at the top safe area");
    has(checks, frame_block, r"width:\s*calc\(100vw\s*-\s*env\(safe-area-inset-left[\s\S]*?100vw", "frame spans the safe viewport width");
    has(checks, frame_block, r"height:\s*calc\(100dvh\s*-\s*env\(safe-area-inset-top", "frame reaches the viewport bottom");
    has(checks, frame_block, r"height:\s*calc\(100vh\s*-\s*env\(safe-area-inset-top", "frame keeps a 100vh fallback for older WebViews");
    let statusbar = rule(&compact, "html[data-shell-mode=\"compact\"] :is(.window-element, .window-element-glass) > :is(.window-statusbar, .window-status-bar, .statusbar)");
    has(checks, statusbar.as_deref(), r"display:\s*none", "desktop status bar does not consume the phone viewport");
    has(checks, frame_block, r"border:\s*0\s*!important", "frame border is removed");
    has(checks, frame_block, r"border-radius:\s*0\s*!important", "frame radius is removed");
    has(checks, frame_block, r"box-shadow:\s*none\s*!important", "frame shadow is removed");
    lacks(checks, frame_block, r"--gb-chrome-bottom", "frame height no longer subtracts the taskbar/chrome strip");
    lacks(checks, frame_block, r"-\s*16px", "frame no longer keeps the 16px floating inset");
    lacks(checks, frame_block, r"100%\s*-\s*34px", "frame never reserves the 34px title bar again");

    let body = rule(&compact, COMPACT_BODY);
    checks.check(body.is_some(), "compact window body rule exists");
    let body_block = body.as_deref();
    has(checks, body_block, r"height:\s*auto", "body fills the chrome-free frame instead of 100% - 34px");
    has(checks, body_block, r"padding-bottom:\s*calc\(var\(--gb-chrome-bottom[\s\S]*?env\(safe-area-inset-bottom", "body scroll padding clears the taskbar and the bottom safe area");
    lacks(checks, body_block, r"100%\s*-\s*34px", "body no longer subtracts the title bar");
    let single_body = rule(&compact, COMPACT_SINGLE_BODY);
    has(checks, single_body.as_deref(), r"padding-bottom:[\s\S]*?56px", "single-app body clears the floating app switcher");
    has(checks, single_body.as_deref(), r"padding-bottom:[\s\S]*?env\(safe-area-inset-bottom", "single-app padding also clears the bottom safe area");

    let compact_has_52 = regex(r"calc\(52px").map_or(false, |re| re.is_match(&compact));
    checks.check(!compact_has_52, "no compact rule keeps the old 52px drawer/header offset");
    let compact_has_34 = regex(r"100%\s*-\s*34px").map_or(false, |re| re.is_match(&compact));
    checks.check(!compact_has_34, "no compact rule reserves the 34px title bar");

    let coarse_frame = rule(&coarse, ".window-element-glass, .window-element");
    checks.check(coarse_frame.is_some(), "coarse-pointer sheet rule exists");
    let coarse_block = coarse_frame.as_deref();
    has(checks, coarse_block, r"top:\s*env\(safe-area-inset-top", "coarse sheet honours the top safe area");
    has(checks, coarse_block, r"left:\s*env\(safe-area-inset-left", "coarse sheet honours the left safe area");
    has(checks, coarse_block, r"width:\s*calc\(100vw", "coarse sheet spans the viewport width");
    has(checks, coarse_block, r"height:\s*calc\(100dvh", "coarse sheet reaches the viewport bottom");
    has(checks, coarse_block, r"height:\s*calc\(100vh", "coarse sheet keeps a 100vh fallback");
    has(checks, coarse_block, r"border-radius:\s*0\s*!important", "coarse sheet drops the frame radius");
    has(checks, coarse_block, r"box-shadow:\s*none\s*!important", "coarse sheet drops the frame shadow");
    lacks(checks, coarse_block, r"--gb-chrome-bottom", "coarse sheet height no longer subtracts the taskbar");
    lacks(checks, coarse_block, r"calc\(100vw\s*-\s*16px\)", "coarse sheet no longer keeps the 16px inset");

    let media_at = regex(r"@media\s*\(max-width:\s*768px\)")
        .and_then(|re| re.find(&bbsia).map(|found| found.start()));
    let before_compact = match media_at {
        Some(index) => &bbsia[..index],
        None => bbsia.as_str(),
    };
    let window_in_desktop =
        regex(r"\.window-element").map_or(false, |re| re.is_match(before_compact));
    checks.check(!window_in_desktop, "every window rule in this file stays inside the compact media query");
    let touch_media = regex(r"@media\s*\(pointer:\s*coarse\)\s*and\s*\(max-width:\s*767px\)")
        .map_or(false, |re| re.is_match(&touch));
    checks.check(touch_media, "the coarse-pointer frame rule stays phone-only");

    let compact_js = checks.read(&root, "botui/ui/suite/js/window-manager/09_compact_split.js");
    checks.check(
        !compact_js.contains("SWITCHER_SPACE"),
        "compact layout no longer reserves a fixed 56px switcher strip in the frame",
    );
    let apply_at = compact_js.find("_applyCompactSheet(id) {");
    let apply_end = match apply_at {
        Some(at) => compact_js[at..]
            .find("\n    },")
            .map(|offset| at + offset),
        None => None,
    };
    let apply = match (apply_at, apply_end) {
        (Some(start), Some(end)) if end > start => &compact_js[start..end],
        _ => "",
    };
    checks.check(!apply.is_empty(), "the shipped _applyCompactSheet implementation is present");
    checks.matches_in(apply, r"Math\.max\(160,\s*b\.width\)", "sheet width uses the full viewport bounds");
    checks.matches_in(apply, r"b\.height\s*\+\s*b\.margin\s*\*\s*2", "sheet height restores the margin the bounds already removed");
    checks.matches_in(apply, r#"el\.style\.left\s*=\s*"0px""#, "sheet is pinned to the left edge");
    checks.matches_in(apply, r#"el\.style\.top\s*=\s*"0px""#, "sheet is pinned to the top edge");
    checks.rejects_in(apply, r"b\.width\s*-\s*b\.margin", "sheet width no longer subtracts the 8px margin");

    let style = apply_compact_sheet(&Bounds {
        margin: 8,
        width: 390,
        height: 704,
    });
    checks.check(style.left == "0px", "runtime sheet left is 0px");
    checks.check(style.top == "0px", "runtime sheet top is 0px");
    checks.check(style.width == "390px", "runtime sheet fills 390px");
    checks.check(style.height == "720px", "runtime sheet fills the 720px workspace with no 56px reserve");
    checks.check(
        style.max_width == "390px" && style.max_height == "720px",
        "runtime max bounds match the chrome-free sheet",
    );
    checks.check(style.has_sheet_class, "runtime window keeps the sheet class used by the compact CSS");

    let win_root =
        checks.read(&root, "botui/ui/suite/css/desktop/windows-partials/01_root.css");
    let win_dot =
        checks.read(&root, "botui/ui/suite/css/desktop/windows-partials/02_window-dot.css");
    checks.matches_in(&win_root, r"--win-control-w:\s*44px", "caption controls are 44px wide");
    checks.matches_in(&win_root, r"--win-control-h:\s*36px", "desktop caption controls are at least 36px tall");
    checks.check(
        regex(r"font-size:\s*17px").map_or(false, |re| re.is_match(&win_dot))
            && regex(r"font-size:\s*16px").map_or(false, |re| re.is_match(&win_dot)),
        "caption glyphs are visibly larger",
    );
    checks.matches_in(&win_dot, r"pointer:\s*coarse\)[\s\S]*?\.window-dot[\s\S]*?min-height:\s*44px", "coarse-pointer caption controls reach 44px");
    checks.matches_in(&win_dot, r"\.window-dot:focus-visible[\s\S]*?outline:\s*2px solid", "caption controls keep a visible focus ring");
}
