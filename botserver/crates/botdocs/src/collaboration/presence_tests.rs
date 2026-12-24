//! #3012 / #3716 — Docs presence, heartbeat, typing and attribution proof.

use std::collections::HashMap;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::Router;
use chrono::{Duration, Utc};
use tower::ServiceExt;

use super::get_collab_channels::retain_active_typing;
use super::handle_docs_connection::{
    adopt_frame_identity, clear_typing_for, touch_presence, upsert_presence,
};
use super::{get_presence, handle_get_presence, TypingIndicator, UserPresence};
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
