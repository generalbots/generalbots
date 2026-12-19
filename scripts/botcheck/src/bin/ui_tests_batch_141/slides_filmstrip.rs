use super::support::{require_match, require_text, suite};

#[test]
fn slides_filmstrip_static_contracts() {
    let css = suite("slides/slides-filmstrip.css");
    require_match(
        &css,
        r"\.sl-filmstrip-bar\s*\{[^}]*position:\s*absolute",
        "reorder bar overlays instead of pushing rail",
    );
    require_match(
        &css,
        r"\.sl-thumb-actions\s*\{[^}]*position:\s*static\s*!important",
        "thumbnail actions moved out of preview hit area",
    );
    require_match(
        &css,
        r"\[data-section-name\]::after\s*\{[^}]*position:\s*static\s*!important",
        "section badges no longer overlap slide number",
    );

    let js = suite("slides/modules/91_filmstrip.js");
    require_text(&js, "data-thumb-key", "filmstrip keys use stable thumb key");
    require_text(&js, "slides-filmstrip-save-order", "Save order has specific label key");
    for key in ["Escape", "Home", "End"] {
        require_text(&js, key, &format!("keyboard navigation implements {key}"));
    }
    for needle in [
        "DRAG_THRESHOLD = 6",
        "data-film=\"save\"",
        "sl-filmstrip-count",
        "aria-current",
        "/api/slides/slide/reorder",
        "slide_order",
        "pointerdown",
        "pointermove",
        "dragstart",
        "isOrderDirty",
        "consumeClickSuppression",
        "is-selected",
    ] {
        require_text(&js, needle, &format!("91_filmstrip carries {needle}"));
    }
    for rel in [
        "slides/modules/91a_thumb_window.js",
        "slides/modules/91d_thumb_window_dom.js",
        "slides/modules/91e_thumb_window_bind.js",
        "slides/modules/04_events.js",
    ] {
        assert!(!suite(rel).is_empty(), "{rel} exists and is non-empty");
    }
}
