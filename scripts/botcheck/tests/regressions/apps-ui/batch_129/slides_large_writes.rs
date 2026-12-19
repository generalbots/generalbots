//! Rust port of botui/ui/suite/tests/webtest-slides-large/11_writes.js.

use super::support::{
    all_slides_js, count_matches, forbid_text, module, read, require_text,
};

const ELEMENT_OPS_RS: &str = "botserver/crates/botslides/src/handlers/slides/element_ops.rs";
const HANDLERS_RS: &str = "botserver/crates/botslides/src/handlers/slides/mod.rs";

#[test]
fn server_element_ops_read_and_write_the_entire_deck() {
    let ops = read(ELEMENT_OPS_RS);
    let handlers = read(HANDLERS_RS);
    assert!(
        count_matches(&ops, "load_pres!(") >= 3,
        "element handlers load the whole presentation"
    );
    assert!(
        count_matches(&ops, "save_pres!(") >= 5,
        "element handlers save the whole presentation"
    );
    require_text(
        &handlers,
        "load_presentation_by_id(drive, $user_id, &requested_id)",
        "load_pres! reads one whole deck object from Drive",
    );
    require_text(
        &handlers,
        "save_presentation_to_drive(drive, $user_id, $presentation)",
        "save_pres! writes one whole deck object back to Drive",
    );
}

#[test]
fn element_update_payload_is_element_scoped() {
    let src = module("03_canvas.js");
    require_text(
        &src,
        "SlideCanvas.persistElement = function",
        "persistElement is the edit path",
    );
    require_text(
        &src,
        "\"/api/slides/element/update\"",
        "edits POST to the element route",
    );
    require_text(&src, "element_id: el.dataset.id", "payload names a single element");
    // The JS test pinned `x: parseInt(el.style.left, 10)`. Current
    // 03_canvas.js serializes geometry with parseFloat, so the port pins the
    // current equivalent while keeping the element-scoped payload contract.
    require_text(
        &src,
        "payload.x = parseFloat(el.style.left) || 0;",
        "payload carries geometry only",
    );
}

#[test]
fn collaboration_sends_element_scoped_content_not_full_deck() {
    let src = module("03_canvas.js");
    assert!(
        count_matches(&src, "GBCollab.send(\"slide_update\"") >= 2,
        "drag and text edits publish slide_update"
    );
    require_text(
        &src,
        "content: JSON.stringify(payload)",
        "broadcast content is the element payload",
    );
    require_text(
        &src,
        "element_id: el.dataset.id",
        "broadcast identifies the one edited element",
    );
}

#[test]
fn no_manifest_or_per_element_persistence_module_is_shipped() {
    let js = all_slides_js();
    let ops = read(ELEMENT_OPS_RS);
    for marker in ["element-manifest", "deck-manifest", "patch_element", "persist_element_delta"] {
        forbid_text(&js, marker, "no shipped JS marker");
        forbid_text(&ops, marker, "no shipped Rust marker");
    }
}
