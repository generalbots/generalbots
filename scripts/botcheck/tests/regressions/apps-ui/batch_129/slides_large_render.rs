//! Rust port of botui/ui/suite/tests/webtest-slides-large/12_render.js.

use super::support::{forbid_text, module, read, require_match, require_text};

const SIDEBARS_RS: &str = "botserver/crates/botslides/src/ui_fragments/sidebars.rs";
const GET_BRIDGE_RS: &str = "botserver/crates/botslides/src/ui_fragments/get_bridge.rs";
const PANELS_RS: &str = "botserver/crates/botslides/src/ui_fragments/panels.rs";

#[test]
fn presentation_view_renders_exactly_one_requested_slide() {
    let src = read(SIDEBARS_RS);
    require_text(
        &src,
        "pub fn render_presentation_view(pres: &Presentation, requested: usize)",
        "view renderer takes a requested slide index",
    );
    require_text(&src, "pres.slides.get(current)", "only one slide is selected");
    require_text(
        &src,
        "current_slide.map_or_else(String::new, render_slide)",
        "only the selected slide is rendered",
    );
    forbid_text(
        &src,
        "for (index, slide) in pres.slides.iter()",
        "no all-slide loop in the view renderer",
    );
}

#[test]
fn thumbnail_fragment_exposes_stable_keys_for_windowed_rail() {
    let src = read(GET_BRIDGE_RS);
    require_text(
        &src,
        "fn thumbnails_html(pres: &Presentation)",
        "thumbnail fragment builder exists",
    );
    require_text(
        &src,
        "fn thumbnail_html(pres: &Presentation, index: usize, total: usize)",
        "single preview builder exists",
    );
    require_text(&src, "for index in 0..total", "initial render covers requested deck");
    require_text(&src, "data-thumb-key=", "stable slide key survives reorder");
    require_text(&src, "data-thumb-total=", "rail carries total for scroll extents");
    require_text(&src, ".get(\"index\")", "an edit can request one preview");
}

#[test]
fn sorter_grid_is_bounded_scroll_host_on_client() {
    let src = read(PANELS_RS);
    require_text(&src, "sl-sorter-grid", "sorter grid carries the window hook");
    require_text(&src, "max-height:70vh;overflow:auto", "sorter grid is the scroll host");
    let js = module("05_sorter.js");
    require_text(&js, "api.ensure(grid", "sorter asks shared window to mount");
    require_text(&js, "api.nodes(grid", "sorter saves the full logical order");
}

#[test]
fn edit_requests_one_preview_instead_of_rebuilding_rail() {
    let src = module("04_events.js");
    // Original JS asserted the literal `window.refreshSlideView = function (slideIndex)`.
    // The shipped signature gained an optional `options` argument, so the
    // port matches the entry point and slide-scoped behavior.
    require_match(
        &src,
        r"window\.refreshSlideView = function \(slideIndex\b",
        "refresh entry point exists",
    );
    require_text(&src, "\"&slide=\" + encodeURIComponent(index)", "canvas request is slide-scoped");
    require_text(&src, "rail.refreshSlide(thumbs, target, deck)", "rail patches touched slide");
    require_text(&src, "slide-thumbnails?id=", "full rail remains structural fallback");
}

#[test]
fn windowing_keeps_bounded_dom_and_reconciles_changed_previews() {
    let core = module("91a_thumb_window.js");
    let dom = module("91d_thumb_window_dom.js");
    let bind = module("91e_thumb_window_bind.js");
    require_text(&core, "NS.visibleRange = function", "shared range math exists");
    require_text(&core, "NS.OVERSCAN", "overscan is explicit");
    require_text(&core, "NS.fingerprint = function", "preview fingerprint exists");
    require_text(&dom, "NS.reconcile = function", "keyed reconcile exists");
    require_text(&dom, "data-window-total", "mount exposes total for scroll extents");
    require_text(&dom, "sl-thumb-window-spacer", "spacers keep scroll geometry");
    require_text(&bind, "NS.refreshSlide = function", "single-preview refresh exists");
}
