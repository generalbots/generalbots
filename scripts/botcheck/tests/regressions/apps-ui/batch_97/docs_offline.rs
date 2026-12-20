//! Port of `botui/ui/suite/tests/webtest-docs-offline.js` (#3210 docs half).

use super::docs_offline_model::{
    queue_key, sign_off_from_status, OfflineFixture, Request, RouteResponse,
    INVALID_TRANSITION_MESSAGE, QUEUED_MESSAGE, REFUSED_MESSAGE,
};
use super::support::{find_index, forbid_text, require_text, suite};
use serde_json::{json, Value};

fn replay_route(response: Value) -> impl FnMut(&Request) -> RouteResponse {
    move |request| {
        if request.url.contains("/review/replay") {
            RouteResponse::Ok(response.clone())
        } else {
            RouteResponse::Http {
                status: 404,
                body: Some(json!({"error": "not found"})),
            }
        }
    }
}

fn comment_field(items: &[super::docs_offline_model::QueueItem], index: usize) -> Option<String> {
    items.get(index).map(|item| item.comment.clone())
}

#[test]
fn offline_decision_is_queued_instead_of_lost() {
    let mut fx = OfflineFixture::new(false, "doc-1");
    fx.server_status = "draft".to_string();
    fx.server_version = 3;
    let mut route = |_: &Request| RouteResponse::TransportError;
    let ok = fx.transition_to("approved", Some("looks good to me"), &mut route);
    assert_eq!(ok, true, "queued decision accepted locally");
    let queued = fx.pending("doc-1");
    assert_eq!(queued.len(), 2, "both steps queued");
    assert_eq!(queued[0].to, "in_review", "first step submit-for-review");
    assert_eq!(queued[1].to, "approved", "second step approval");
    assert_eq!(queued[1].comment, "looks good to me", "reviewer note travels");
    assert_eq!(fx.server_status, "draft", "local status not faked forward");
    assert_eq!(fx.sign_off, "pending", "optimistic sign-off reverted");
    assert_eq!(fx.status_text, QUEUED_MESSAGE, "editor says decision queued");
}

#[test]
fn reconnect_replays_queue_through_merge_endpoint() {
    let mut fx = OfflineFixture::new(true, "doc-1");
    fx.server_status = "in_review".to_string();
    fx.server_version = 5;
    assert_eq!(
        fx.enqueue("doc-1", "approved", Some("looks good to me")),
        true,
        "intent queued"
    );
    let mut route = replay_route(json!({
        "applied": true,
        "code": "applied",
        "status": "approved",
        "version": 6,
        "reviewer": "ana",
        "comment": "ship it",
        "allowed_next": []
    }));
    let result = fx.replay("doc-1", &mut route);
    assert_eq!(result.applied, 1, "one decision replayed");
    assert_eq!(result.refused, 0, "nothing refused");
    assert_eq!(result.remaining, 0, "queue drained");
    assert_eq!(fx.pending("doc-1").len(), 0, "localStorage queue empty");
    assert_eq!(fx.server_status, "approved", "server status adopted");
    assert_eq!(fx.server_version, 6, "server version adopted");
    assert_eq!(fx.current_user, "ana", "server reviewer adopted");
    let replay = fx
        .requests
        .iter()
        .find(|request| request.url.contains("/review/replay"));
    let replay = match replay {
        Some(request) => request,
        None => {
            assert!(false, "replay endpoint called");
            return;
        }
    };
    assert_eq!(replay.method, "POST", "replay is POST");
    assert_eq!(replay.url, "/api/docs/doc-1/review/replay", "per-document URL");
    let keys = match replay.body.as_ref().and_then(Value::as_object) {
        Some(obj) => obj.keys().cloned().collect::<Vec<String>>().join(","),
        None => String::new(),
    };
    assert_eq!(keys, "comment,to", "no stale from/base_version sent");
    assert_eq!(
        replay.body.as_ref().and_then(|b| b.get("to")).and_then(Value::as_str),
        Some("approved"),
        "queued target sent"
    );
    assert_eq!(
        replay.body.as_ref().and_then(|b| b.get("comment")).and_then(Value::as_str),
        Some("looks good to me"),
        "note sent"
    );
}

#[test]
fn conflicting_remote_status_reported_never_overwritten() {
    let mut fx = OfflineFixture::new(true, "doc-1");
    fx.server_status = "approved".to_string();
    fx.server_version = 7;
    fx.enqueue("doc-1", "changes_requested", Some("please fix the table"));
    let mut route = replay_route(json!({
        "applied": false,
        "code": "illegal_transition",
        "status": "signed_off",
        "version": 9,
        "reviewer": "owner",
        "comment": "signed",
        "allowed_next": ["in_review"]
    }));
    let result = fx.replay("doc-1", &mut route);
    assert_eq!(result.applied, 0, "nothing applied");
    assert_eq!(result.refused, 1, "conflict reported");
    assert_eq!(result.code, "illegal_transition", "server code surfaced");
    assert_eq!(result.remaining, 1, "intent stays queued");
    assert_eq!(fx.pending("doc-1")[0].to, "changes_requested", "queue keeps decision");
    assert_eq!(fx.server_status, "approved", "local status not overwritten");
    assert_eq!(fx.server_version, 7, "local version not overwritten");
    assert_eq!(
        OfflineFixture::message(&result),
        REFUSED_MESSAGE,
        "editor explains refusal"
    );
}

#[test]
fn refused_intent_is_retried_first_on_next_reconnect() {
    let answers = [
        json!({"applied": false, "code": "illegal_transition", "status": "signed_off", "version": 9}),
        json!({"applied": true, "code": "applied", "status": "in_review", "version": 10}),
    ];
    let mut calls = 0usize;
    let mut route = |request: &Request| -> RouteResponse {
        if !request.url.contains("/review/replay") {
            return RouteResponse::Http {
                status: 404,
                body: Some(json!({})),
            };
        }
        let index = if calls < answers.len() { calls } else { answers.len() - 1 };
        calls += 1;
        RouteResponse::Ok(answers[index].clone())
    };
    let mut fx = OfflineFixture::new(true, "doc-1");
    fx.enqueue("doc-1", "approved", Some(""));
    fx.enqueue("doc-1", "in_review", Some(""));
    assert_eq!(fx.count("doc-1"), 2, "two intents queued");
    let first = fx.replay("doc-1", &mut route);
    assert_eq!(first.refused, 1, "first intent refused");
    assert_eq!(first.remaining, 2, "nothing dequeued on refusal");
    let second = fx.replay("doc-1", &mut route);
    assert_eq!(second.applied, 2, "retry applies both queued intents");
    assert_eq!(second.remaining, 0, "both intents settled");
}

#[test]
fn only_transport_or_5xx_queued_4xx_stays_refusal() {
    let mut server = OfflineFixture::new(true, "doc-1");
    server.server_status = "draft".to_string();
    server.server_version = 2;
    let mut route500 = |_: &Request| RouteResponse::Http {
        status: 500,
        body: Some(json!({"error": "gateway"})),
    };
    let ok = server.transition_to("in_review", Some(""), &mut route500);
    assert_eq!(ok, true, "5xx treated as retryable");
    assert_eq!(server.count("doc-1"), 1, "decision queued");

    let mut client = OfflineFixture::new(true, "doc-1");
    client.server_status = "draft".to_string();
    client.server_version = 2;
    let mut route400 = |_: &Request| RouteResponse::Http {
        status: 400,
        body: Some(json!({"error": "invalid transition", "code": "invalid_transition"})),
    };
    let refused = client.transition_to("in_review", Some(""), &mut route400);
    assert_eq!(refused, false, "400 is server verdict");
    assert_eq!(client.count("doc-1"), 0, "nothing queued for refusal");
    assert_eq!(
        client.status_text, INVALID_TRANSITION_MESSAGE,
        "editor shows refusal"
    );
}

#[test]
fn queue_survives_document_switch_and_keyed_per_document() {
    let mut fx = OfflineFixture::new(false, "doc-1");
    fx.enqueue("doc-1", "approved", Some("one"));
    fx.enqueue("doc-2", "approved", Some("two"));
    assert_eq!(fx.count("doc-1"), 1, "doc-1 own queue");
    assert_eq!(fx.count("doc-2"), 1, "doc-2 own queue");
    assert_eq!(comment_field(&fx.pending("doc-1"), 0), Some("one".to_string()));
    fx.clear("doc-1");
    assert_eq!(fx.count("doc-1"), 0, "clearing one leaves other");
    assert_eq!(fx.count("doc-2"), 1, "doc-2 untouched");
    assert_eq!(queue_key("doc-2"), "docs2425:doc-2:offline-review");
    assert_eq!(sign_off_from_status("signed_off"), "approved");
}

#[test]
fn static_page_loads_offline_module_and_review_uses_it() {
    let page = suite("docs/docs.html");
    let review_at = find_index(
        &page,
        "/suite/docs/modules/49_review_state.js",
        "49_review_state.js loaded by docs.html",
    );
    let offline_at = find_index(
        &page,
        "/suite/docs/modules/49b_collab_offline.js",
        "49b loaded after review state",
    );
    assert!(review_at > 0, "49_review_state.js loaded");
    assert!(offline_at > review_at, "49b loads after review state");
    let review = suite("docs/modules/49_review_state.js");
    require_text(&review, "DocsOffline.enqueue", "offline failure enqueues decision");
    require_text(&review, "replayOffline", "review panel replays queue");
    forbid_text(&review, "fetch(", "49 never calls fetch directly");
    let api = suite("docs/modules/48_collab_sync.js");
    require_text(&api, "review/replay", "collab API exposes merge endpoint");
    let offline = suite("docs/modules/49b_collab_offline.js");
    forbid_text(&offline, "fetch(", "queue module goes through collab API");
    forbid_text(&offline, "base_version:", "replay never sends stale base_version");
}
