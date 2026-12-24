//! #3050 / #3705 — server-side presence, heartbeat and typing contracts.

use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{Duration, Utc};
use tokio::sync::broadcast::error::TryRecvError;

use super::office_roundtrip_support::{alice, bob, state};
use super::socket_frames::handle_message;
use super::websocket::{record_presence, stamp_frame_identity};
use super::{
    get_presence, get_typing, handle_get_presence, sweep_collab_stale, AudiencePolicy,
    TypingIndicator, UserPresence,
};
use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::types::CollabMessage;

fn row(id: &str, cell: Option<&str>) -> UserPresence {
    UserPresence {
        user_id: id.into(),
        user_name: id.into(),
        user_color: "#FF6B6B".into(),
        current_cell: cell.map(str::to_string),
        current_worksheet: Some(0),
        last_active: Utc::now(),
        status: "active".into(),
    }
}

fn cursor(sheet_id: &str, user_id: &str) -> CollabMessage {
    CollabMessage {
        msg_type: "cursor".into(),
        sheet_id: sheet_id.into(),
        user_id: user_id.into(),
        user_name: "Spoofed".into(),
        user_color: "#000".into(),
        row: Some(2),
        col: Some(1),
        value: None,
        content: Some("B3".into()),
        worksheet_index: Some(0),
        seq: None,
        target_user_id: None,
        timestamp: Utc::now(),
    }
}

fn typed(sheet_id: &str, kind: &str) -> CollabMessage {
    let mut frame = cursor(sheet_id, "u-alice");
    frame.msg_type = kind.into();
    stamp_frame_identity(&mut frame, sheet_id, "u-alice", "Alice", "#FF6B6B");
    frame
}

#[tokio::test]
async fn presence_rest_requires_auth_and_rejects_a_foreign_workbook() {
    let (state, _drive) = state();
    let Json(created) = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Presence isolation".into()),
            rows: None,
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect("workbook");
    let id = created.id.clone();
    get_presence().write().await.insert(id.clone(), vec![row("u-alice", Some("B2"))]);

    let anonymous = handle_get_presence(State(state.clone()), None, Path(id.clone())).await;
    assert_eq!(anonymous.expect_err("anonymous").0, StatusCode::UNAUTHORIZED);
    let foreign = handle_get_presence(
        State(state.clone()),
        Some(Extension(bob())),
        Path(id.clone()),
    )
    .await;
    assert_eq!(foreign.expect_err("foreign").0, StatusCode::FORBIDDEN);
    let owner = handle_get_presence(
        State(state.clone()),
        Some(Extension(alice())),
        Path(id.clone()),
    )
    .await
    .expect("owner");
    assert_eq!(owner.0["users"][0]["user_id"], serde_json::json!("u-alice"));
    get_presence().write().await.remove(&id);
}

#[tokio::test]
async fn reconnect_dedupes_presence_and_ping_refreshes_without_broadcast() {
    let id = "sheet-presence-reconnect";
    let _ = record_presence(id, "u1", "Alice", "#111", AudiencePolicy::full()).await;
    let _ = record_presence(id, "u1", "Alice 2", "#222", AudiencePolicy::full()).await;
    {
        let presence = get_presence().read().await;
        let rows = presence.get(id).expect("roster");
        assert_eq!(rows.len(), 1, "reconnect replaces the row");
        assert_eq!(rows[0].user_name, "Alice 2");
    }
    let (state, _drive) = state();
    let stale = Utc::now() - Duration::seconds(200);
    get_presence().write().await.get_mut(id).expect("roster")[0].last_active = stale;
    let (tx, mut rx) = tokio::sync::broadcast::channel(8);
    let mut ping = cursor(id, "u1");
    ping.msg_type = "ping".into();
    stamp_frame_identity(&mut ping, id, "u1", "Alice 2", "#222");
    handle_message(&state, ping, &tx).await;
    let refreshed = get_presence().read().await.get(id).map(|r| r[0].last_active);
    assert!(refreshed.is_some_and(|now| now > stale), "ping refreshes activity");
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)), "ping is not broadcast");
    get_presence().write().await.remove(id);
}

#[tokio::test]
async fn cursor_attribution_typing_clear_and_expiry() {
    let (state, _drive) = state();
    let id = "sheet-presence-cursor";
    get_presence().write().await.insert(id.into(), vec![row("u-alice", None)]);
    let mut forged = cursor(id, "mallory");
    forged.sheet_id = "other-sheet".into();
    stamp_frame_identity(&mut forged, id, "u-alice", "Alice", "#FF6B6B");
    assert_eq!((forged.user_id.as_str(), forged.sheet_id.as_str()), ("u-alice", id));
    assert_eq!(forged.value.as_deref(), Some("B3"));

    let (tx, mut rx) = tokio::sync::broadcast::channel(8);
    handle_message(&state, forged, &tx).await;
    assert_eq!(rx.try_recv().expect("cursor").user_id, "u-alice");
    assert_eq!(
        get_presence().read().await.get(id).and_then(|r| r[0].current_cell.as_deref()),
        Some("B3")
    );

    handle_message(&state, typed(id, "typing_start"), &tx).await;
    assert_eq!(get_typing().read().await.get(id).map(Vec::len), Some(1));
    handle_message(&state, typed(id, "typing_stop"), &tx).await;
    assert_eq!(get_typing().read().await.get(id).map(Vec::len), Some(0));

    let mut map = get_typing().write().await;
    map.insert(
        id.into(),
        vec![
            TypingIndicator {
                user_id: "old".into(),
                user_name: "Old".into(),
                cell: "A1".into(),
                worksheet_index: 0,
                started_at: Utc::now() - Duration::seconds(20),
            },
            TypingIndicator {
                user_id: "fresh".into(),
                user_name: "Fresh".into(),
                cell: "A2".into(),
                worksheet_index: 0,
                started_at: Utc::now(),
            },
        ],
    );
    drop(map);
    sweep_collab_stale().await;
    let rows = get_typing().read().await.get(id).cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "expired typing is swept");
    assert_eq!(rows[0].user_id, "fresh");
    get_presence().write().await.remove(id);
    get_typing().write().await.remove(id);
}
