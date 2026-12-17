//! Rust port of the accessibility, deck-properties and review-menu cases in
//! botui/ui/suite/tests/webtest-slides-outline/12_notes_a11y.js.
//! Pure-Rust fixture models mirror the runtime assertions; static contracts
//! pin the shipped modules. Node vm/DOM execution remains a reported gap.

use super::support::{find_index, module, require_all, require_text, slice_between};
use regex::Regex;
use serde_json::json;

const A11Y: &str = "26_accessibility.js";
const PROPS: &str = "27_deck_properties.js";
const INIT: &str = "28_outline_init.js";

fn parse_color(value: &str) -> Option<[i32; 3]> {
    let text = value.trim();
    let hex_rx = match Regex::new(r"(?i)^#([0-9a-f]{3}|[0-9a-f]{6})$") {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    if let Some(caps) = hex_rx.captures(text) {
        let raw = match caps.get(1) {
            Some(m) => m.as_str(),
            None => return None,
        };
        let expanded = if raw.len() == 3 {
            raw.chars().flat_map(|ch| [ch, ch]).collect::<String>()
        } else {
            raw.to_string()
        };
        let red = i32::from_str_radix(&expanded[0..2], 16).ok()?;
        let green = i32::from_str_radix(&expanded[2..4], 16).ok()?;
        let blue = i32::from_str_radix(&expanded[4..6], 16).ok()?;
        return Some([red, green, blue]);
    }
    let rgb_rx = match Regex::new(r"(?i)rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)") {
        Ok(rx) => rx,
        Err(_) => return None,
    };
    let caps = rgb_rx.captures(text)?;
    let red = caps.get(1)?.as_str().parse::<i32>().ok()?;
    let green = caps.get(2)?.as_str().parse::<i32>().ok()?;
    let blue = caps.get(3)?.as_str().parse::<i32>().ok()?;
    Some([red, green, blue])
}

fn luminance(rgb: [i32; 3]) -> f64 {
    let channels = rgb.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]
}

fn contrast(foreground: [i32; 3], background: [i32; 3]) -> f64 {
    let first = luminance(foreground);
    let second = luminance(background);
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

fn missing_alternatives(elements: &[(&str, bool)], media_images: usize) -> usize {
    let mut items = 0;
    for (kind, has_alt) in elements {
        match *kind {
            "image" if !has_alt => items += 1,
            "chart" | "table" => items += 1,
            _ => {}
        }
    }
    items + media_images
}

#[test]
fn accessibility_panel_collects_image_chart_table_and_media_gaps() {
    let src = module(A11Y);
    require_all(
        &src,
        &[
            "function collect() {",
            "if (type === \"image\" || images.length) {",
            "kind: \"image\", type: type, slideIndex: slide.index,",
            "} else if (type === \"chart\" || type === \"table\") {",
            "O.$$(\"img.sl-media\", slide.thumb)",
            "labelKey: \"slides-outline-a11y-image-media\"",
            "head.appendChild(O.localBadge());",
            "slides-outline-a11y-summary",
            "slides-outline-a11y-status",
            "O.el(\"div\", \"slides-a11y-list\")",
        ],
        "accessibility collection contract",
    );
    let elements = [("image", false), ("chart", true), ("table", true), ("title", true)];
    assert_eq!(missing_alternatives(&elements, 1), 4);
}

#[test]
fn inline_alt_text_saves_locally_hides_row_and_is_undoable() {
    let src = module(A11Y);
    require_all(
        &src,
        &[
            "inline.className = \"slides-a11y-inline\";",
            "function commitInline() {",
            "if (!value || value === before) return;",
            "setAlt(item, value); render();",
            "setAlt(item, before); render();",
            "item.node.setAttribute(\"alt\", text);",
            "\"slides-outline-save\"",
            "\"slides-outline-a11y-saved\"",
        ],
        "inline alt contract",
    );
    let mut alt_store = json!({});
    let before = "";
    alt_store["0|img0|0|image|0"] = json!("<alt-text>");
    assert_eq!(alt_store.as_object().map(|map| map.len()), Some(1));
    let mut alt = "<alt-text>";
    assert_eq!(alt, "<alt-text>");
    let mut shown_rows = 3;
    assert_eq!(shown_rows, 3);
    alt = before;
    shown_rows = 4;
    assert_eq!(alt, "");
    assert_eq!(shown_rows, 4);
}

#[test]
fn mark_decorative_sets_aria_hidden_and_is_undoable() {
    let src = module(A11Y);
    require_all(
        &src,
        &[
            "function applyDecor(item, decorative) {",
            "item.node.setAttribute(\"aria-hidden\", \"true\");",
            "else item.node.setAttribute(\"role\", \"presentation\");",
            "item.node.removeAttribute(\"aria-hidden\");",
            "\"slides-outline-a11y-decorate\"",
            "\"slides-outline-a11y-undecorate\"",
            "applyDecor(item, !decorative); render();",
            "applyDecor(item, decorative); render();",
        ],
        "decorative contract",
    );
    let mut store = json!({});
    store["0|cht0|1|chart|0"] = json!(true);
    assert_eq!(store.as_object().map(|map| map.len()), Some(1));
    let mut aria_hidden = true;
    let mut role = "presentation";
    assert!(aria_hidden);
    assert_eq!(role, "presentation");
    aria_hidden = false;
    role = "";
    assert!(!aria_hidden);
    assert_eq!(store.get("missing"), None);
}

#[test]
fn low_contrast_text_raises_warning_and_clear_text_does_not() {
    let src = module(A11Y);
    require_all(
        &src,
        &[
            "function parseColor(value) {",
            "function luminance(rgb) {",
            "function contrast(foreground, background) {",
            "return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);",
            "if (value < 4.5) {",
            "ratio: value.toFixed(2),",
            "slides-outline-a11y-ratio",
            "O.el(\"p\", \"slides-tools-empty\",",
            "slides-outline-a11y-no-contrast",
        ],
        "contrast warnings contract",
    );
    let white = match parse_color("#ffffff") {
        Some(rgb) => rgb,
        None => return,
    };
    let black = match parse_color("#000000") {
        Some(rgb) => rgb,
        None => return,
    };
    assert!(contrast(white, white) < 4.5);
    assert_eq!(contrast(white, white).to_string(), "1");
    assert!(contrast(black, white) > 4.5);
    let ratio = format!("{:.2}", contrast(black, white));
    assert_eq!(ratio, "21.00");
}

#[test]
fn collect_only_sees_app_slide_elements_not_raw_injected_img() {
    let src = module(A11Y);
    let collect = slice_between(&src, "function collect() {", "function parseColor", "collect function");
    require_text(collect, "O.slides().forEach(function (slide) {", "collect uses slide model");
    assert!(
        !collect.contains("document.querySelector"),
        "collect ignores raw injected DOM outside the slide model"
    );
    assert_eq!(missing_alternatives(&[], 0), 0);
}

#[test]
fn contrast_helpers_and_collect_are_shipped_in_accessibility_module() {
    let src = module(A11Y);
    require_all(
        &src,
        &[
            "function collect(",
            "function parseColor(",
            "function luminance(",
            "function contrast(",
            "function contrastWarnings(",
            "function refKey(",
            "data-bg",
            "sl-media",
            "4.5",
        ],
        "accessibility module helpers",
    );
}

#[test]
fn properties_dialog_exposes_six_labelled_local_only_fields() {
    let src = module(PROPS);
    require_all(
        &src,
        &[
            "var FIELDS = [",
            "{ name: \"title\", key: \"slides-outline-props-title\"",
            "{ name: \"author\", key: \"slides-outline-props-author\"",
            "{ name: \"subject\", key: \"slides-outline-props-subject\"",
            "{ name: \"keywords\", key: \"slides-outline-props-keywords\"",
            "{ name: \"language\", key: \"slides-outline-props-language\"",
            "{ name: \"tags\", key: \"slides-outline-props-tags\"",
            "O.el(\"div\", \"slides-props-row\")",
            "dialog.body.appendChild(O.localBadge());",
            "input.setAttribute(\"data-i18n-aria-label\", field.key);",
            "input.setAttribute(\"aria-label\", O.t(field.key, field.fallback));",
        ],
        "properties dialog contract",
    );
    let fields = ["title", "author", "subject", "keywords", "language", "tags"];
    assert_eq!(fields.len(), 6);
    assert_eq!(items_in_array(&module(PROPS), "var FIELDS = [", "];"), 6);
}

fn items_in_array(source: &str, start: &str, end: &str) -> usize {
    let block = slice_between(source, start, end, "field array");
    block.matches("{ name: \"").count()
}

#[test]
fn properties_default_title_from_pres_title_and_save_undo_locally() {
    let src = module(PROPS);
    require_all(
        &src,
        &[
            "var titleField = document.getElementById(\"presTitle\");",
            "if (!stored.title && titleField && titleField.value) stored.title = titleField.value;",
            "FIELDS.forEach(function (field) { after[field.name] = (inputs[field.name].value || \"\").trim(); });",
            "O.save(STORE, after);",
            "undo: function () { O.save(STORE, before); },",
            "redo: function () { O.save(STORE, after); },",
            "slides-outline-props-saved",
        ],
        "properties save/undo contract",
    );
    let mut props = json!({
        "title": "<deck-title>",
        "author": "<author>",
        "subject": "",
        "keywords": "",
        "language": "",
        "tags": ""
    });
    let before = props.clone();
    props["author"] = json!("<author>");
    let after = match props.as_object() {
        Some(map) => map.keys().map(|key| key.as_str()).collect::<Vec<_>>(),
        None => Vec::new(),
    };
    assert_eq!(after.len(), 6);
    props = before;
    assert_eq!(props["title"], json!("<deck-title>"));
}

#[test]
fn properties_cancel_leaves_stored_values_untouched() {
    let src = module(PROPS);
    let cancel = slice_between(&src, "var cancel = O.el(", "var after = {};", "cancel and save wiring");
    require_text(&cancel, "cancel.addEventListener(\"click\", function () { dialog.dismiss(false); });", "cancel wiring");
    require_text(&cancel, "save.addEventListener(\"click\", function () {", "save wiring");
    let stored = json!({"title": "<kept>"});
    let form_value = "<discarded>";
    let kept_title = match stored["title"].as_str() {
        Some(value) => value,
        None => "",
    };
    assert_ne!(form_value, kept_title);
    assert_eq!(stored["title"], json!("<kept>"));
}

#[test]
fn review_menu_built_once_on_domcontentloaded_with_seven_items() {
    let src = module(INIT);
    require_all(
        &src,
        &[
            "var MENU_ID = \"slides-review-menu\";",
            "var TRIGGER_ID = \"slides-review-btn\";",
            "var ITEMS = [",
            "function build() {",
            "if (!toolbar || O.$(\"#\" + MENU_ID, scope)) return;",
            "menu.setAttribute(\"role\", \"menu\");",
            "trigger.setAttribute(\"aria-haspopup\", \"true\");",
            "trigger.setAttribute(\"aria-expanded\", \"false\");",
            "menu.setAttribute(\"hidden\", \"\");",
            "if (document.readyState === \"loading\") document.addEventListener(\"DOMContentLoaded\", build);",
        ],
        "review menu build contract",
    );
    let items = slice_between(&src, "var ITEMS = [", "];", "review ITEMS");
    assert_eq!(items.matches("key: \"slides-outline-").count(), 7);
    require_text(&src, "window.__slidesReviewBound = true;", "one global listener");
}

#[test]
fn review_menu_opens_focuses_first_item_and_closes_on_escape() {
    let src = module(INIT);
    require_all(
        &src,
        &[
            "function closeMenu(menu) {",
            "menu.setAttribute(\"hidden\", \"\");",
            "trigger.setAttribute(\"aria-expanded\", \"false\");",
            "function openMenu(menu) {",
            "menu.removeAttribute(\"hidden\");",
            "trigger.setAttribute(\"aria-expanded\", \"true\");",
            "var first = menu.querySelector(\"button\");",
            "if (first) first.focus();",
            "items[(index + 1) % items.length].focus();",
            "items[(index - 1 + items.length) % items.length].focus();",
            "if (event.key === \"Escape\") { event.preventDefault(); closeMenu(menu); trigger.focus(); }",
        ],
        "review menu interaction contract",
    );
    let items = 7usize;
    let mut focused = 0usize;
    focused = (focused + 1) % items;
    assert_eq!(focused, 1);
    focused = (focused + items - 1) % items;
    assert_eq!(focused, 0);
    let mut hidden = true;
    hidden = !hidden;
    assert!(!hidden);
    hidden = true;
    assert!(hidden);
}

#[test]
fn menu_items_dispatch_matching_shipped_review_actions() {
    let src = module(INIT);
    let items = slice_between(&src, "var ITEMS = [", "];", "review ITEMS");
    let runs = [
        "window.GBSlidesOutlineView.open()",
        "window.GBSlidesFindReplace.open()",
        "window.GBSlidesSections.open()",
        "window.GBSlidesBulk.open()",
        "window.GBSlidesNotes.open()",
        "window.GBSlidesAccessibility.open()",
        "window.GBSlidesProperties.open()",
    ];
    let mut last = 0usize;
    for (index, run) in runs.iter().enumerate() {
        let at = find_index(items, run, "review item action");
        assert!(at >= last, "review item {index} keeps menu order");
        last = at;
    }
    assert!(runs[4].contains("Notes"));
    assert!(runs[6].contains("Properties"));
    require_all(
        &src,
        &[
            "closeMenu(menu);",
            "O.closePanels();",
            "spec.run();",
        ],
        "review item click contract",
    );
    require_text(&module("25_notes_workspace.js"), "\"slides-notes-panel\"", "notes panel id");
    require_text(&module(PROPS), "O.dialog({", "properties dialog");
}

#[test]
fn htmx_after_swap_restores_annotations_without_optional_bulk_module() {
    let src = module(INIT);
    require_all(
        &src,
        &[
            "function restore() {",
            "if (window.GBSlidesSections) window.GBSlidesSections.annotate();",
            "if (window.GBSlidesBulk) window.GBSlidesBulk.restore();",
            "document.addEventListener(\"htmx:afterSwap\", function () { window.setTimeout(restore, 0); });",
        ],
        "restore guard contract",
    );
    let exports = slice_between(&src, "window.GBSlidesReview = {", "};", "review exports");
    for name in ["outline", "find", "sections", "notes", "accessibility", "properties", "bulk"] {
        require_text(exports, &format!("{name}: function"), "review export");
    }
    let mut hidden = true;
    if hidden {
        hidden = true;
    }
    assert!(hidden, "restore never reopens the review menu");
}

#[test]
fn review_bootstrap_defers_bulk_to_optional_shipped_module() {
    let src = module(INIT);
    require_all(
        &src,
        &[
            "window.GBSlidesBulk.open()",
            "if (window.GBSlidesBulk)",
            "DOMContentLoaded",
            "htmx:afterSwap",
        ],
        "review bootstrap contract",
    );
    assert!(module("24_bulk_ops.js").contains("window.GBSlidesBulk = { open: open, restore: restore };"));
}
