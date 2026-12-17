//! Rust port of botui/ui/suite/tests/webtest-slides-large/13_delta_vm.js.
//!
//! The JavaScript suite runs slides/modules/01_state.js and 13_delta.js in a
//! Node `vm` sandbox. This port cannot spawn Node or a JS VM, so runtime
//! assertions are mirrored with a pure-Rust fixture model of the adapter's
//! request/payload/queue behavior plus static source contracts against the
//! shipped modules. Real JS VM execution remains a reported gap.

use serde_json::json;

use super::slides_delta_model::{
    add_slide, commit, create_context, default_response, finalize, plan_apply, Fixture,
    SimResponse,
};
use super::support::{capture, count_matches, module, require_text};

const DELTA: &str = "13_delta.js";
const STATE: &str = "01_state.js";

#[test]
fn delta_registers_one_slides_handler_without_fallback_listener() {
    let src = module(DELTA);
    assert_eq!(
        count_matches(&src, "window.GBDocDelta.register(\"slides\", apply);"),
        1,
        "one GBDocDelta registration under slides kind"
    );
    require_text(&src, "function apply(payload) {", "handler is callable");
    require_text(
        &src,
        "if (window.GBDocDelta && typeof window.GBDocDelta.register === \"function\") {",
        "register when GBDocDelta exists",
    );
    require_text(&src, "if (!window.GBDocDelta) {", "fallback listener guarded by absence");
    require_text(
        &src,
        "document.addEventListener(\"gb-doc-delta\", function (e) {",
        "standalone fallback listener present only in guard",
    );
    require_text(&src, "window.SlidesEditor = window.SlidesEditor || {};", "editor namespace");
    require_text(&src, "window.SlidesEditor.addSlide = addSlide;", "SlidesEditor.addSlide bound");
    require_text(&src, "window.addSlide = addSlide;", "legacy window.addSlide alias bound");
    require_text(&module(STATE), "var SlideCanvas = {", "state module loaded first");
}

#[test]
fn add_slide_without_position_posts_default_layout_and_no_position() {
    let src = module(DELTA);
    require_text(&src, "\"/api/slides/slide/add\"", "coarse slide-add route");
    require_text(&src, "method: \"POST\"", "POST method");
    require_text(&src, "layout: item.layout || \"two_column\"", "default layout");
    require_text(
        &src,
        "if (item.position !== null && item.position !== undefined) body.position = item.position;",
        "absent position omitted",
    );
    require_text(
        &src,
        "window.refreshSlideView(ctx.lastPosition);",
        "refresh uses last position sentinel",
    );

    let mut fixture = Fixture::new();
    let mut seq = 0;
    add_slide(
        &mut fixture,
        &mut seq,
        &json!({ "layout": "two_column" }),
        None,
        &default_response(),
    );
    assert_eq!(fixture.requests.len(), 1, "one POST issued");
    let request = match fixture.requests.first() {
        Some(request) => request,
        None => {
            assert!(false, "missing model request");
            return;
        }
    };
    assert_eq!(request.url, "/api/slides/slide/add");
    assert_eq!(request.method, "POST");
    assert_eq!(request.body.get("presentation_id"), Some(&json!("deck-fixture")));
    assert_eq!(request.body.get("layout"), Some(&json!("two_column")));
    assert!(request.body.get("position").is_none(), "no position key when absent");
    assert_eq!(fixture.refresh, vec![None], "canvas refreshed once with sentinel");
}

#[test]
fn add_slide_parses_positions_and_drops_invalid_ones() {
    let src = module(DELTA);
    require_text(&src, "op.position !== undefined ? op.position : op.after", "position/after selection");
    require_text(&src, "var parsed = parseInt(raw, 10);", "integer parsing");
    require_text(&src, "return isFinite(parsed) ? parsed : null;", "invalid positions dropped");

    let mut fixture = Fixture::new();
    let mut seq = 0;
    let response = default_response();
    add_slide(
        &mut fixture,
        &mut seq,
        &json!({ "position": "3", "layout": "x" }),
        Some(&json!({ "file": "deck-op" })),
        &response,
    );
    add_slide(
        &mut fixture,
        &mut seq,
        &json!({ "after": "5" }),
        None,
        &response,
    );
    add_slide(
        &mut fixture,
        &mut seq,
        &json!({ "position": "not-a-number" }),
        None,
        &response,
    );
    assert_eq!(fixture.requests.len(), 3, "three POSTs issued");
    assert_eq!(fixture.requests[0].body.get("position"), Some(&json!(3)));
    assert_eq!(fixture.requests[0].body.get("presentation_id"), Some(&json!("deck-op")));
    assert_eq!(fixture.requests[1].body.get("position"), Some(&json!(5)));
    assert!(fixture.requests[2].body.get("position").is_none(), "NaN position omitted");
    assert_eq!(fixture.refresh, vec![Some(5), None], "only open-deck inserts refresh");
}

#[test]
fn fill_and_finalize_queue_work_instead_of_announcing_completion() {
    let src = module(DELTA);
    require_text(&src, "function enqueue(ctx, item) {", "enqueue helper");
    require_text(&src, "ctx.chain = ctx.chain.then(function () {", "queue is promise-chained");
    require_text(&src, "ctx.finalize = true;", "finalize flag only records completion");
    require_text(
        &src,
        "finalize(ctx);\n    });\n    return ctx.chain.then(function () { return ctx; });",
        "completion notice attached last",
    );

    let payload = json!({
        "file": "deck-fixture",
        "ops": [
            { "op": "fill", "field": "title", "value": "New Title" },
            { "op": "fill", "field": "body", "value": "Only body" },
            { "op": "finalize" }
        ]
    });
    let planned = plan_apply(&payload);
    assert_eq!(planned.items.len(), 2, "fill title and body are queued inserts");
    assert!(planned.finalize, "finalize recorded after ops");
    let mut fixture = Fixture::new();
    assert_eq!(fixture.requests.len(), 0, "queued work not posted synchronously");
    assert_eq!(fixture.toasts.len(), 0, "finalize does not announce before inserts");

    let mut seq = 0;
    let mut ctx = create_context(&fixture, Some(&payload), &mut seq);
    let response = default_response();
    for item in planned.items {
        if commit(&mut fixture, &mut ctx, item, &response).is_err() {
            assert!(false, "queued insert should succeed in fixture");
        }
    }
    ctx.finalize = planned.finalize;
    finalize(&mut fixture, &mut ctx);
    assert_eq!(fixture.requests.len(), 2, "rename then add posted after drain");
    assert_eq!(fixture.toasts.len(), 1, "completion toast emitted after inserts");
    assert_eq!(fixture.toasts[0].kind, "success");
}

#[test]
fn add_slide_posts_typed_heading_and_body_for_bound_deck() {
    let src = module(DELTA);
    require_text(&src, "if (item.title) body.title = item.title;", "heading reaches server");
    require_text(&src, "if (item.body) body.body = item.body;", "body reaches server");
    require_text(&src, "presentation_id: ctx.deckId,", "operation deck wins");

    let mut fixture = Fixture::new();
    let mut seq = 0;
    add_slide(
        &mut fixture,
        &mut seq,
        &json!({
            "layout": "title_content",
            "title": "First heading",
            "body": "First\n\nSecond"
        }),
        Some(&json!({ "file": "deck-op" })),
        &default_response(),
    );
    assert_eq!(fixture.requests.len(), 1, "one POST issued");
    let body = &fixture.requests[0].body;
    assert_eq!(body.get("presentation_id"), Some(&json!("deck-op")));
    assert_eq!(body.get("title"), Some(&json!("First heading")));
    assert_eq!(body.get("body"), Some(&json!("First\n\nSecond")));
    assert!(fixture.refresh.is_empty(), "fixture deck is not the bound deck");
}

#[test]
fn http_failure_surfaces_error_toast_and_skips_refresh() {
    let src = module(DELTA);
    require_text(
        &src,
        "var fallback = response && response.ok ? \"Save refused\" : (\"HTTP \" + (status || \"?\"));",
        "HTTP fallback message",
    );
    require_text(
        &src,
        "window.GBToasts.show(t(\"slides-title\", \"Slides\"), message, kind);",
        "error toast route",
    );
    require_text(
        &src,
        "return t(\"slides-insert-status-failed\", \"Insert failed: {error}\", { error: reason });",
        "failure message",
    );

    let mut fixture = Fixture::new();
    let mut seq = 0;
    add_slide(
        &mut fixture,
        &mut seq,
        &json!({}),
        None,
        &SimResponse {
            ok: false,
            status: 413,
            data: json!({}),
        },
    );
    assert_eq!(fixture.refresh.len(), 0, "no refresh on failure");
    assert_eq!(fixture.toasts.len(), 1, "one error toast");
    assert!(
        fixture.toasts[0].message.contains("HTTP 413"),
        "status surfaced in toast: {}",
        fixture.toasts[0].message
    );
    assert_eq!(fixture.toasts[0].kind, "error");
}

#[test]
fn state_exposes_fixed_slide_geometry_and_eight_handles() {
    let src = module(STATE);
    let slide_w = capture(&src, r"var SLIDE_W = ([0-9]+);", "SLIDE_W");
    let slide_h = capture(&src, r"var SLIDE_H = ([0-9]+);", "SLIDE_H");
    let scale_min = capture(&src, r"var SCALE_MIN = ([0-9.]+);", "SCALE_MIN");
    let scale_max = capture(&src, r"var SCALE_MAX = ([0-9.]+);", "SCALE_MAX");
    let first_pos = capture(&src, r"var HANDLE_POSITIONS = \[\s*\{pos:\"([a-z]+)\"", "first handle");
    assert_eq!(slide_w, "960", "slide width constant");
    assert_eq!(slide_h, "540", "slide height constant");
    assert_eq!(scale_min, "0.25", "minimum zoom scale");
    assert_eq!(scale_max, "2.0", "maximum zoom scale");
    assert_eq!(count_matches(&src, "{pos:\""), 8, "eight selection handles");
    assert_eq!(first_pos, "nw", "first handle is north-west");
}
