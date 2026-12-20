use super::*;

fn ok_response(revision: Option<u64>) -> HttpResponse {
    let mut data = json!({ "success": true });
    if let Some(revision) = revision {
        data["revision"] = json!(revision);
    }
    HttpResponse {
        ok: true,
        status: 200,
        data,
    }
}

fn failed_response(status: u16) -> HttpResponse {
    HttpResponse {
        ok: false,
        status,
        data: json!({ "success": false }),
    }
}

fn ready(response: HttpResponse) -> HandlerResult {
    HandlerResult::Ready(response)
}

#[test]
fn slides_ai_deck_switch_keeps_target_and_content() {
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let mut handler = |_url: &str, _body: &Value| HandlerResult::Pending;
    let payload = json!({
        "id": "batch-deck-switch",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": [
                { "title": "Quarterly plan", "body": "Ship the adapter — keep Unicode: ação" },
                { "title": "Risks", "body": "Ordered inserts, not a burst" }
            ]},
            { "op": "finalize" }
        ]
    });
    let batch_id = delta.apply(&payload, &mut handler);
    assert_eq!(batch_id, "batch-deck-switch");
    let calls = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(calls.len(), 1, "the first generated slide was not sent");
    let first = &calls[0];
    let first_operation = first["operation_id"].as_str().unwrap_or("").to_string();
    assert_eq!(first["presentation_id"], "deck-A");
    assert_eq!(first["batch_id"], "batch-deck-switch");
    assert_eq!(first["title"], "Quarterly plan");
    assert_eq!(first["body"], "Ship the adapter — keep Unicode: ação");

    delta.live_deck = "deck-B".to_string();
    delta.resolve_pending(ok_response(None), &mut handler);
    assert_eq!(delta.toasts_of("success").len(), 0);
    assert_eq!(delta.refresh_calls.len(), 0);
    let calls = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(calls.len(), 2);
    let second = &calls[1];
    assert_eq!(second["presentation_id"], "deck-A");
    assert_eq!(second["title"], "Risks");
    assert_eq!(second["body"], "Ordered inserts, not a burst");
    assert_ne!(second["operation_id"], json!(first_operation));
    delta.resolve_pending(ok_response(None), &mut handler);
    assert_eq!(delta.call_bodies("/api/slides/slide/add").len(), 2);
    assert_eq!(delta.toasts_of("success").len(), 1);
    assert_eq!(delta.toasts_of("error").len(), 0);
    assert_eq!(delta.refresh_calls.len(), 0);
}

#[test]
fn slides_ai_failed_insert_blocks_success_and_retry_writes_only_that_slide() {
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let generated: Vec<Value> = (0..100)
        .map(|i| json!({ "title": format!("Heading {}", i + 1), "body": format!("Body {}", i + 1) }))
        .collect();
    let mut inserts = 0usize;
    let mut handler = |url: &str, _body: &Value| {
        if url == "/api/slides/slide/add" {
            inserts += 1;
            if inserts == 37 {
                return ready(failed_response(500));
            }
        }
        ready(ok_response(None))
    };
    let payload = json!({
        "id": "batch-failed-insert",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": generated },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut handler);
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 100);
    for (index, body) in bodies.iter().enumerate() {
        assert_eq!(body["presentation_id"], "deck-A");
        assert_eq!(body["title"], json!(format!("Heading {}", index + 1)));
        assert_eq!(body["body"], json!(format!("Body {}", index + 1)));
    }
    assert_eq!(delta.toasts_of("success").len(), 0);
    assert_eq!(delta.toasts_of("error").len(), 1);
    assert_eq!(delta.refresh_calls.len(), 1);

    let mut ok_handler = |_url: &str, _body: &Value| ready(ok_response(None));
    delta.retry("batch-failed-insert", &mut ok_handler);
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 101);
    assert_eq!(bodies[100]["title"], "Heading 37");
    assert_eq!(bodies[100]["body"], "Body 37");
    assert_eq!(bodies[100]["operation_id"], bodies[36]["operation_id"]);
    assert_eq!(bodies[100]["presentation_id"], "deck-A");
    assert_eq!(delta.refresh_calls.len(), 2);
    let successes = delta.toasts_of("success");
    assert_eq!(successes.len(), 1);
    assert_eq!(successes[0].kind, "success");
    assert_eq!(delta.toasts_of("error").len(), 1);
}

#[test]
fn slides_ai_explicit_target_deck_and_revision_contract() {
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-B".to_string();
    let mut handler = |_url: &str, _body: &Value| ready(ok_response(None));
    let payload = json!({
        "id": "batch-other-deck",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "title", "value": "Generated title" },
            { "op": "fill", "field": "body", "value": "Only body" },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut handler);
    let renames = delta.call_bodies("/api/slides/rename");
    assert_eq!(renames.len(), 1);
    assert_eq!(renames[0]["presentation_id"], "deck-A");
    assert_eq!(renames[0]["title"], "Generated title");
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["presentation_id"], "deck-A");
    assert_eq!(bodies[0]["title"], "Only body");
    assert_eq!(bodies[0]["body"], "Only body");
    assert_eq!(delta.refresh_calls.len(), 0);
    assert_eq!(delta.toasts_of("success").len(), 1);

    // Every insert carries the last acknowledged deck revision.
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let mut revision = 1000u64;
    let mut revision_handler = |_url: &str, _body: &Value| {
        revision += 1;
        ready(ok_response(Some(revision)))
    };
    let generated = json!([
        { "title": "First", "body": "One" },
        { "title": "Second", "body": "Two" },
        { "title": "Third", "body": "Three" }
    ]);
    let payload = json!({
        "id": "batch-revision",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": generated },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut revision_handler);
    let bodies = delta.call_bodies("/api/slides/slide/add");
    assert_eq!(bodies.len(), 3);
    assert!(bodies[0].get("revision").is_none());
    assert_eq!(bodies[1]["revision"], 1001);
    assert_eq!(bodies[2]["revision"], 1002);
    assert_ne!(bodies[2]["operation_id"], bodies[1]["operation_id"]);
    assert_eq!(delta.toasts_of("success").len(), 1);

    // A stale revision stops the queue and reports one clear error.
    let mut delta = SlidesDelta::new();
    delta.reset();
    delta.live_deck = "deck-A".to_string();
    let mut inserts = 0usize;
    let mut stale_handler = |_url: &str, _body: &Value| {
        inserts += 1;
        if inserts == 1 {
            return ready(ok_response(Some(2000)));
        }
        ready(HttpResponse {
            ok: false,
            status: 409,
            data: json!({
                "success": false,
                "error": "stale revision: the deck changed after this operation was created",
                "message": "The deck changed after this generation started.",
                "code": "stale_revision",
                "revision": 2000,
                "current_revision": 2005
            }),
        })
    };
    let generated: Vec<Value> = (0..5)
        .map(|i| json!({ "title": format!("Stale {i}"), "body": format!("Body {i}") }))
        .collect();
    let payload = json!({
        "id": "batch-stale",
        "file": "deck-A",
        "ops": [
            { "op": "fill", "field": "slides", "value": generated },
            { "op": "finalize" }
        ]
    });
    delta.apply(&payload, &mut stale_handler);
    drop(stale_handler);
    assert_eq!(inserts, 2, "a stale refusal must stop the queue");
    let batch = match delta.batches.get("batch-stale") {
        Some(batch) => batch,
        None => {
            assert!(false, "stale batch missing");
            return;
        }
    };
    assert!(batch.stale_revision);
    assert_eq!(
        batch.last_error.as_ref().and_then(|e| e.code.as_deref()),
        Some("stale_revision")
    );
    assert_eq!(batch.last_error.as_ref().map(|e| e.status), Some(409));
    assert_eq!(batch.failed_items.len(), 1);
    assert_eq!(batch.failed_items[0].title, "Stale 1");
    assert_eq!(batch.slides_saved, 1);
    assert_eq!(delta.toasts_of("success").len(), 0);
    let errors = delta.toasts_of("error");
    assert_eq!(errors.len(), 1);
    assert!(errors[0].message.contains("slides-insert-status-failed"));
}

#[test]
fn slides_ai_insert_route_and_service_contract_static() {
    let request = read("botserver/crates/botslides/src/types/requests.rs");
    require_source(
        &request,
        &[
            "pub title: Option<String>",
            "pub body: Option<String>",
            "pub batch_id: Option<String>",
            "pub operation_id: Option<String>",
            "pub revision: Option<u64>",
            "pub struct AddSlideResponse",
            "pub replayed: bool",
        ],
        "AddSlideRequest/AddSlideResponse",
    );
    let handler = read("botserver/crates/botslides/src/handlers/slides/slide_ops.rs");
    require_source(
        &handler,
        &[
            "fn revision_of",
            "fn advance_revision",
            "replayed: true",
            "StatusCode::CONFLICT",
            "\"code\": \"stale_revision\"",
            "presentation.slides.iter().any(|slide| &slide.id == id)",
        ],
        "add-slide handler contract",
    );
    let source = suite("slides/modules/13_delta.js");
    require_source(
        &source,
        &[
            "payload.file",
            "body.title",
            "body.body",
            "failedItems",
            "batch_id",
            "operation_id",
            "body.revision = ctx.revision",
            "ctx.revision = saved.revision",
            "error.code === \"stale_revision\"",
        ],
        "delta adapter contract",
    );
}
