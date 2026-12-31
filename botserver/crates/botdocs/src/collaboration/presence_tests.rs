//! #3012 / #3716 — Docs presence, heartbeat, typing and attribution proof.

use std::collections::HashMap;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::Router;
use chrono::{Duration, Utc};
use tower::ServiceExt;

use super::frame_fence::{
    apply_cursor_frame, apply_selection_frame, apply_typing_start_frame,
    apply_typing_stop_frame, owns_presence_generation,
};
use super::get_collab_channels::retain_active_typing;
use super::handle_docs_connection::{
    adopt_frame_identity, clear_typing_for, next_presence_generation, register_presence_owner,
    release_presence_owner, touch_presence, upsert_presence,
};
use super::{
    get_mentions, get_presence, handle_get_mentions, handle_get_presence, MentionNotification,
    SelectionInfo, TypingIndicator, UserPresence,
};
use crate::auth::DocUser;
use crate::handlers_api::docx_story::test_support::{state, MemoryDrive};
use crate::types::CollabMessage;

fn request(path: &str, user: Option<DocUser>) -> Request<Body> {
    let mut request = Request::builder().uri(path).body(Body::empty()).expect("request");
    if let Some(user) = user {
        request.extensions_mut().insert(user);
    }
    request
}

fn row(id: &str) -> UserPresence {
    UserPresence {
        user_id: id.into(),
        user_name: id.into(),
        user_color: "#FF6B6B".into(),
        cursor_position: Some(4),
        last_active: Utc::now(),
        status: "active".into(),
    }
}

#[tokio::test]
async fn docs_presence_rest_requires_auth_and_isolates_documents() {
    let drive = std::sync::Arc::new(MemoryDrive::default());
    let id = "docs-presence-isolation";
    drive.seed(&format!("users/alice/docs/{id}.html"), b"<p>hi</p>");
    let state = state(drive);
    get_presence().write().await.insert(id.into(), vec![row("alice")]);
    let app = Router::new()
        .route("/api/docs/:doc_id/presence", get(handle_get_presence))
        .with_state(state);

    let anonymous = app
        .clone()
        .oneshot(request(&format!("/api/docs/{id}/presence"), None))
        .await
        .expect("anonymous");
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let foreign = app
        .clone()
        .oneshot(request(
            &format!("/api/docs/{id}/presence"),
            Some(DocUser::verified("bob", "bob@example.com").expect("bob")),
        ))
        .await
        .expect("foreign");
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    let owner = app
        .oneshot(request(
            &format!("/api/docs/{id}/presence"),
            Some(DocUser::verified("alice", "alice@example.com").expect("alice")),
        ))
        .await
        .expect("owner");
    assert_eq!(owner.status(), StatusCode::OK);
    let body = to_bytes(owner.into_body(), usize::MAX).await.expect("body");
    let value: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(value["users"][0]["user_id"], serde_json::json!("alice"));
    get_presence().write().await.remove(id);
}

#[test]
fn docs_connection_aborts_and_awaits_both_socket_tasks() {
    let source = include_str!("handle_docs_connection.rs");
    for marker in [
        "let mut receive_task = tokio::spawn",
        "let mut send_task = tokio::spawn",
        "_ = &mut receive_task => {}",
        "_ = &mut send_task => {}",
        "receive_task.abort();",
        "send_task.abort();",
        "let _ = receive_task.await;",
        "let _ = send_task.await;",
    ] {
        assert!(source.contains(marker), "docs teardown is missing: {marker}");
    }
}

#[test]
fn stale_docs_socket_teardown_keeps_the_reconnected_presence_row() {
    let mut presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
    let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
    let old_generation = next_presence_generation();
    register_presence_owner(
        &mut presence,
        &mut owners,
        "doc-a",
        "u1",
        "Alice",
        "#111",
        Utc::now(),
        old_generation,
    );
    let new_generation = next_presence_generation();
    register_presence_owner(
        &mut presence,
        &mut owners,
        "doc-a",
        "u1",
        "Alice 2",
        "#222",
        Utc::now(),
        new_generation,
    );
    assert!(
        !release_presence_owner(
            &mut presence,
            &mut owners,
            "doc-a",
            "u1",
            old_generation
        ),
        "an old socket cannot release the newer generation"
    );
    let rows = presence.get("doc-a").expect("roster");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user_name, "Alice 2");
    assert!(release_presence_owner(
        &mut presence,
        &mut owners,
        "doc-a",
        "u1",
        new_generation
    ));
    assert!(presence.get("doc-a").map_or(true, |rows| rows.is_empty()));
    assert!(owners.get("doc-a").map_or(true, |room| room.is_empty()));
}

#[test]
fn stale_docs_socket_frames_are_ignored_after_reconnect() {
    let mut presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
    let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
    let mut typing: HashMap<String, Vec<TypingIndicator>> = HashMap::new();
    let mut selections: HashMap<String, Vec<SelectionInfo>> = HashMap::new();
    let old_generation = next_presence_generation();
    register_presence_owner(
        &mut presence,
        &mut owners,
        "doc-fence",
        "u1",
        "Alice",
        "#111",
        Utc::now(),
        old_generation,
    );
    let new_generation = next_presence_generation();
    register_presence_owner(
        &mut presence,
        &mut owners,
        "doc-fence",
        "u1",
        "Alice 2",
        "#222",
        Utc::now(),
        new_generation,
    );

    assert!(
        !owns_presence_generation(&owners, "doc-fence", "u1", old_generation),
        "the old socket no longer owns the room row"
    );
    assert!(owns_presence_generation(
        &owners,
        "doc-fence",
        "u1",
        new_generation
    ));
    assert!(!apply_cursor_frame(
        &mut presence,
        &owners,
        "doc-fence",
        "u1",
        old_generation,
        Some(99),
        Utc::now()
    ));
    assert!(!apply_typing_start_frame(
        &mut typing,
        &owners,
        "doc-fence",
        "u1",
        "Alice",
        old_generation,
        3,
        Utc::now()
    ));
    assert!(!apply_selection_frame(
        &mut selections,
        &owners,
        "doc-fence",
        "u1",
        "Alice",
        "#111",
        old_generation,
        Some((1, 4))
    ));
    let rows = presence.get("doc-fence").expect("roster");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user_name, "Alice 2");
    assert_eq!(rows[0].cursor_position, None);
    assert!(typing.get("doc-fence").map_or(true, Vec::is_empty));
    assert!(selections.get("doc-fence").map_or(true, Vec::is_empty));

    assert!(apply_cursor_frame(
        &mut presence,
        &owners,
        "doc-fence",
        "u1",
        new_generation,
        Some(12),
        Utc::now()
    ));
    assert!(apply_typing_start_frame(
        &mut typing,
        &owners,
        "doc-fence",
        "u1",
        "Alice 2",
        new_generation,
        7,
        Utc::now()
    ));
    assert!(apply_selection_frame(
        &mut selections,
        &owners,
        "doc-fence",
        "u1",
        "Alice 2",
        "#222",
        new_generation,
        Some((2, 6))
    ));
    assert_eq!(
        presence["doc-fence"][0].cursor_position,
        Some(12),
        "the new socket still updates its own row"
    );
    assert_eq!(typing["doc-fence"].len(), 1);
    assert_eq!(typing["doc-fence"][0].user_name, "Alice 2");
    assert_eq!(selections["doc-fence"].len(), 1);
    assert_eq!(selections["doc-fence"][0].start_position, 2);

    assert!(
        !apply_typing_stop_frame(
            &mut typing,
            &owners,
            "doc-fence",
            "u1",
            old_generation
        ),
        "a stale stop cannot clear the reconnected socket's typing"
    );
    assert_eq!(typing["doc-fence"].len(), 1);
    assert!(apply_typing_stop_frame(
        &mut typing,
        &owners,
        "doc-fence",
        "u1",
        new_generation
    ));
    assert!(typing["doc-fence"].is_empty());
}

#[tokio::test]
async fn docs_mentions_require_identity_and_scope_to_the_caller() {
    let app = Router::new().route("/api/docs/mentions/:user_id", get(handle_get_mentions));
    let mention = MentionNotification {
        id: "m1".into(),
        doc_id: "doc-a".into(),
        from_user_id: "bob".into(),
        from_user_name: "Bob".into(),
        to_user_id: "alice".into(),
        position: 2,
        message: "@alice please review".into(),
        created_at: Utc::now(),
        read: false,
    };
    get_mentions().write().await.insert("alice".into(), vec![mention]);

    let anonymous = app
        .clone()
        .oneshot(request("/api/docs/mentions/alice", None))
        .await
        .expect("anonymous");
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let foreign = app
        .clone()
        .oneshot(request(
            "/api/docs/mentions/alice",
            Some(DocUser::verified("bob", "bob@example.com").expect("bob")),
        ))
        .await
        .expect("foreign");
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);
    let owner = app
        .oneshot(request(
            "/api/docs/mentions/alice",
            Some(DocUser::verified("alice", "alice@example.com").expect("alice")),
        ))
        .await
        .expect("owner");
    assert_eq!(owner.status(), StatusCode::OK);
    let body = to_bytes(owner.into_body(), usize::MAX).await.expect("body");
    let value: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(value["mentions"][0]["id"], serde_json::json!("m1"));
    get_mentions().write().await.remove("alice");
}

#[test]
fn docs_reconnect_dedupes_presence_and_ping_refreshes_activity() {
    let mut presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
    let first = Utc::now() - Duration::seconds(90);
    upsert_presence(&mut presence, "doc-a", "u1", "Alice", "#111", first);
    upsert_presence(&mut presence, "doc-a", "u1", "Alice 2", "#222", Utc::now());
    let rows = presence.get("doc-a").expect("roster");
    assert_eq!(rows.len(), 1, "reconnect replaces the row");
    assert_eq!(rows[0].user_name, "Alice 2");

    let stale = Utc::now() - Duration::seconds(200);
    presence.get_mut("doc-a").expect("roster")[0].last_active = stale;
    touch_presence(&mut presence, "doc-a", "u1", Utc::now());
    assert!(presence["doc-a"][0].last_active > stale);
    assert_eq!(presence["doc-a"].len(), 1);
}

#[test]
fn docs_typing_expires_clears_and_cursor_identity_is_verified() {
    let now = Utc::now();
    let mut typing = HashMap::new();
    typing.insert(
        "doc-a".to_string(),
        vec![
            typing_row("old", now - Duration::seconds(20)),
            typing_row("u1", now),
            typing_row("u2", now),
        ],
    );
    let active = retain_active_typing(&mut typing, "doc-a", now);
    assert_eq!(active.len(), 2);
    assert!(active.iter().all(|row| row.user_id != "old"));
    clear_typing_for(&mut typing, "doc-a", "u1");
    let left = typing.get("doc-a").expect("typing");
    assert_eq!((left.len(), left[0].user_id.as_str()), (1, "u2"));

    let mut frame = CollabMessage {
        msg_type: "cursor".into(),
        doc_id: "forged-doc".into(),
        user_id: "mallory".into(),
        user_name: "Mallory".into(),
        user_color: "#000".into(),
        position: Some(7),
        length: None,
        content: None,
        remove_length: None,
        format: None,
        timestamp: Utc::now(),
    };
    adopt_frame_identity(&mut frame, "doc-1", "u-alice", "Alice", "#FF6B6B");
    assert_eq!(
        (frame.user_id.as_str(), frame.doc_id.as_str(), frame.position),
        ("u-alice", "doc-1", Some(7))
    );
}

fn typing_row(id: &str, started_at: chrono::DateTime<Utc>) -> TypingIndicator {
    TypingIndicator {
        user_id: id.into(),
        user_name: id.into(),
        position: 1,
        started_at,
    }
}
