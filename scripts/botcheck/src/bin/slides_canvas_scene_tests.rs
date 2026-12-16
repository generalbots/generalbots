//! Offline Rust regressions for the slides canvas scene (#4190/#4191/#4192).
//!
//! The committed UI modules are plain browser scripts. These checks pin the
//! target resolver, drag/resize/rotate thresholds and failure restores, the
//! inert preview contract, the zoom controls and the authored page size in the
//! server exporters without spawning node or python.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..6 {
        if dir.join("botui/ui/suite/slides").is_dir() {
            return dir;
        }
        if !dir.pop() {
            break;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_file(relative: &str) -> String {
    let path = repo_root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
}

fn module(name: &str) -> String {
    read_file(&format!("botui/ui/suite/slides/modules/{name}"))
}

fn check(condition: bool, label: &str) {
    assert!(condition, "FAIL: {label}");
}

fn contains(text: &str, needle: &str, label: &str) {
    assert!(
        text.contains(needle),
        "FAIL: {label}: expected to find {needle:?}"
    );
}

fn between<'a>(text: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = match text.find(start) {
        Some(index) => index + start.len(),
        None => panic!("FAIL: {label}: missing start marker {start:?}"),
    };
    let rest = &text[start_at..];
    let length = match rest.find(end) {
        Some(index) => index,
        None => panic!("FAIL: {label}: missing end marker {end:?}"),
    };
    &rest[..length]
}

#[test]
fn canvas_targets_resolve_to_the_active_canvas_not_a_clone() {
    let state = module("01_state.js");
    let toolbar = module("08_toolbar.js");
    let presence = module("05_presence.js");
    let undo = module("09_undo.js");
    let preview = module("09c_undo_preview.js");
    let events = module("04_events.js");
    let insert = module("13_insert_place.js");
    let outline = module("20_outline_shared.js");
    let sidebars = read_file("botserver/crates/botslides/src/ui_fragments/sidebars.rs");

    for (text, label) in [
        (&toolbar, "toolbar"),
        (&presence, "presence"),
        (&undo, "undo"),
        (&preview, "undo preview"),
        (&events, "events collab"),
    ] {
        contains(
            text,
            "window.SlideCanvas.elementById",
            &format!("{label} uses the scoped resolver"),
        );
    }
    contains(&state, "elementById: function", "state defines the scoped resolver");
    contains(&state, "activeScope: function", "resolver has an active window scope");
    contains(&state, "activeCanvas: function", "resolver exposes the active canvas");
    contains(
        &state,
        "sl-preview-element",
        "resolver ignores inert preview elements",
    );
    check(
        toolbar.contains("return window.SlideCanvas.elementById(id);"),
        "toolbar returns the active element (or null), never a document clone",
    );
    check(
        presence.contains("return window.SlideCanvas.elementById(id);"),
        "presence targets the active canvas copy",
    );
    check(
        undo.contains("return window.SlideCanvas.elementById(id);")
            && preview.contains("return window.SlideCanvas.elementById(id);"),
        "undo and its preview never fall back to a thumbnail copy",
    );
    contains(&events, "liveSlide !== updateSlide", "collab edits match the visible slide");
    contains(&insert, "SlidesInsertPlace.canvas = function", "insert placement uses the active canvas");
    contains(&outline, "function soCanvas()", "outline reads the active canvas");
    contains(
        &sidebars,
        r#"data-preview-id=\"{}\""#,
        "preview elements carry a preview id, not an editor id",
    );
    contains(
        &sidebars,
        "sl-element sl-preview-element",
        "previews are inert elements",
    );
}

#[test]
fn drag_resize_rotate_have_threshold_cancel_and_restore() {
    let state = module("01_state.js");
    let canvas = module("03_canvas.js");
    let handles = module("02_handles.js");
    let toolbar = module("08_toolbar.js");
    let undo = module("09_undo.js");

    contains(&state, "var DRAG_THRESHOLD = 3;", "one shared drag threshold");
    contains(
        &canvas,
        "Math.sqrt(dxPx * dxPx + dyPx * dyPx) < DRAG_THRESHOLD",
        "move below the threshold never writes",
    );
    contains(
        &handles,
        "Math.sqrt(dxPx * dxPx + dyPx * dyPx) < DRAG_THRESHOLD",
        "resize and rotate use the same threshold",
    );
    contains(&canvas, "window.addEventListener(\"pointercancel\", onCancel)", "drag cancels");
    contains(
        &canvas,
        "window.removeEventListener(\"pointercancel\", onCancel)",
        "drag releases the cancel listener",
    );
    let drag_finish = between(&canvas, "var finish = function (commit)", "var onUp", "drag finish");
    contains(drag_finish, "if (!commit)", "drag handles cancel");
    contains(drag_finish, "el.style.left = start.left + \"px\";", "cancel restores x");
    contains(drag_finish, "self.persistElement(el, null, changed,", "move writes only changed fields");
    contains(drag_finish, "left: start.left + \"px\"", "failure restore keeps the starting x");
    contains(&handles, "if (!commit)", "resize and rotate cancel");
    contains(&handles, "restore();", "resize cancel restores the rectangle");
    contains(&handles, "el.dataset.rotation = startRotation;", "rotate cancel restores the angle");
    contains(
        &handles,
        "Math.atan2(dy, dx) - startAngle",
        "rotation starts from the pointer-down angle without a jump",
    );
    contains(&canvas, "self.persistElement(el, null, changed, previous);", "keyboard writes one axis");
    contains(&canvas, "if (changed.x) el.style.left", "horizontal arrow writes only x");
    contains(&canvas, "if (changed.y) el.style.top", "vertical arrow writes only y");
    contains(&canvas, "if (previous.rotation !== undefined)", "failure restores rotation");
    contains(&canvas, "self.updateRotationInput(el);", "failure restores the rotation field");
    contains(&canvas, "parent.insertBefore(el, reference);", "failed delete restores the element");
    contains(&canvas, "!this.selectedId", "failed delete restores selection only when still empty");
    contains(&canvas, "_gbRotationPrevious", "rotation input remembers the prior value");
    contains(&toolbar, "if (!response.ok) throw new Error(\"HTTP \" + response.status);", "toolbar style rejects HTTP errors");
    contains(&toolbar, "applyLocal(el, before);", "toolbar style failure restores the element");
    contains(&undo, "parent.insertBefore(el, reference);", "undo delete failure restores the element");
}

#[test]
fn selection_handles_track_stored_rect_and_rotated_resize_keeps_anchor() {
    let handles = module("02_handles.js");
    let events = module("04_events.js");

    contains(&handles, "container.dataset.handleFor = el.dataset.id || \"\";", "handles bind to the element id");
    contains(&handles, "canvas.appendChild(container);", "handles live on the canvas layer");
    contains(&handles, "container.style.transform = \"rotate(\" + rotation + \"deg)\";", "handles follow rotation");
    contains(&handles, "growEast * (cos - 1) / 2", "east handle keeps the west edge anchored");
    contains(&handles, "west * (1 + cos) / 2", "west handle keeps the east edge anchored");
    contains(&handles, "growSouth * sin / 2", "south handle keeps the north edge anchored");
    contains(&handles, "north * (1 + cos) / 2", "north handle keeps the south edge anchored");
    contains(&handles, "west * sin / 2", "rotated west handle moves along local x");
    contains(&handles, "north * sin / 2", "rotated north handle moves along local y");
    contains(
        &events,
        ".sl-preview-element{cursor:default !important;pointer-events:none !important;}",
        "preview elements are non-interactive",
    );
}

#[test]
fn zoom_fit_controls_and_resize_share_one_scale() {
    let zoom = module("04e_zoom.js");
    let canvas = module("03_canvas.js");

    contains(&zoom, "var state = { mode: \"fit\"", "Fit is the default mode");
    contains(&zoom, "state.mode = \"fit\"", "a new deck starts at Fit");
    contains(&zoom, "canvas.style.transform = \"none\"", "zoom never rewrites element transforms");
    contains(&zoom, "canvas.style.zoom = String(scale)", "zoom is applied once on the scene");
    contains(&zoom, "function fitScale(canvas)", "Fit measures both axes");
    contains(&zoom, "Math.min(space.width / page.width, space.height / page.height", "Fit picks the limiting axis");
    contains(&zoom, "function actual()", "100% control exists");
    contains(&zoom, "return setZoom(1);", "100% is exactly one");
    contains(&zoom, "zoomBy(1 / 1.1)", "zoom out uses the inverse step");
    contains(&zoom, "zoomBy(1.1)", "zoom in uses the step");
    contains(&zoom, "new window.ResizeObserver", "resize recomputes Fit");
    contains(&zoom, "state.observer.disconnect()", "a replaced host stops observing the old one");
    contains(&zoom, "state.observedHost = host;", "the observer tracks the current host");
    contains(&zoom, "state.deckKey !== deckKey", "slide navigation keeps the chosen zoom");
    contains(&zoom, "host.addEventListener(\"wheel\"", "wheel zoom has one owner");
    let scroll = between(&canvas, "SlideCanvas.bindCanvasScroll = function (host)", "SlideCanvas.bindQuickShapes", "canvas scroll");
    check(
        !scroll.contains("addEventListener(\"wheel\""),
        "the canvas must not attach a second ctrl-wheel zoom handler",
    );
}

#[test]
fn authored_page_size_reaches_exports_canvas_and_thumbnails() {
    let page = read_file("botserver/crates/botslides/src/layouts/page.rs");
    let html = read_file("botserver/crates/botslides/src/ui/export.rs");
    let pdf = read_file("botserver/crates/botslides/src/ui/export_pdf.rs");
    let png = read_file("botserver/crates/botslides/src/ui/png/mod.rs");
    let sidebars = read_file("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
    let bridge = read_file("botserver/crates/botslides/src/ui_fragments/get_bridge.rs");
    let panels = read_file("botserver/crates/botslides/src/ui_fragments/panels.rs");

    contains(&page, "pub fn page_for_size(size: SlideSize)", "authored size maps to a page");
    contains(&page, "size.width.is_finite()", "invalid authored sizes are rejected");
    contains(&page, "WIDE_PAGE", "invalid authored sizes fall back to 16:9");
    contains(&page, "pub fn page_for_slide_in", "per-slide page resolution exists");
    contains(&page, ".slide_size", "authored size wins over the default");
    contains(&html, "page_for_slide_in(presentation, slide)", "HTML keeps the authored page");
    contains(&html, "width: {}px; height: {}px;", "HTML emits the page dimensions");
    contains(&pdf, "page_for_slide_in(presentation, slide)", "PDF keeps the authored page");
    contains(&pdf, "page_for_presentation(presentation)", "empty PDF uses the deck page");
    contains(&png, "export_slide_to_png_on_page", "PNG shares the page rasteriser");
    contains(&png, "page_for_slide_in(presentation, slide)", "PNG keeps the authored page");
    contains(&sidebars, "page_for_slide_in(pres, slide)", "canvas uses the authored page");
    contains(&sidebars, "data-page-width=\"{pw}\"", "canvas publishes the page size");
    contains(&sidebars, "data-page-height=\"{ph}\"", "canvas publishes the page height");
    contains(&sidebars, "if s.layout.trim().eq_ignore_ascii_case(\"poster\")", "legacy canvas keeps poster sheets");
    contains(&bridge, "page_for_slide_in(pres, slide)", "rail thumbnails use the authored page");
    contains(&bridge, "data-page-width=\"{pw}\"", "thumbnails publish the page size");
    contains(&bridge, "transform:scale({scale})", "thumbnail scene is scaled once");
    contains(&panels, "aspect-ratio:{pw}/{ph}", "sorter thumbnails use each slide page");
    check(
        !panels.contains("aspect-ratio:16/9"),
        "sorter thumbnails must not hardcode 16:9",
    );
}
