//! #3050 / #3705 — server-side presence, heartbeat and typing contracts.

use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{Duration, Utc};
use tokio::sync::broadcast::error::TryRecvError;

use super::office_roundtrip_support::{alice, bob, state};
use super::socket_frames::handle_message;
use super::websocket::{
    next_presence_generation, record_presence, register_sheet_presence, release_sheet_presence,
    resync_frame, stamp_frame_identity,
};
use super::{
    get_mentions, get_presence, get_presence_owners, get_selections, get_typing,
    handle_get_mentions, handle_get_presence, sweep_collab_stale, AudiencePolicy,
    MentionNotification, TypingIndicator, UserPresence,
};
use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::types::CollabMessage;
use std::collections::HashMap;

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
        formula: None,
        display_value: None,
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

#[test]
fn stale_sheet_socket_teardown_keeps_the_reconnected_presence_row() {
    let mut presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
    let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
    let old_generation = next_presence_generation();
    register_sheet_presence(
        &mut presence,
        &mut owners,
        "sheet-a",
        "u1",
        "Alice",
        "#111",
        old_generation,
        Utc::now(),
    );
    let new_generation = next_presence_generation();
    register_sheet_presence(
        &mut presence,
        &mut owners,
        "sheet-a",
        "u1",
        "Alice 2",
        "#222",
        new_generation,
        Utc::now(),
    );
    assert!(!release_sheet_presence(
        &mut presence,
        &mut owners,
        "sheet-a",
        "u1",
        old_generation
    ));
    let rows = presence.get("sheet-a").expect("roster");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user_name, "Alice 2");
    assert!(release_sheet_presence(
        &mut presence,
        &mut owners,
        "sheet-a",
        "u1",
        new_generation
    ));
    assert!(presence.get("sheet-a").map_or(true, |rows| rows.is_empty()));
    assert!(owners.get("sheet-a").map_or(true, |room| room.is_empty()));
}

#[tokio::test]
async fn lagged_sheet_receiver_emits_docs_compatible_resync_frame() {
    let (tx, mut rx) = tokio::sync::broadcast::channel::<CollabMessage>(2);
    for _ in 0..8 {
        let _ = tx.send(cursor("sheet-resync", "u1"));
    }
    let skipped = match rx.recv().await {
        Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => skipped,
        _ => panic!("overflowing the room buffer must report lag"),
    };
    let frame = resync_frame("sheet-resync", skipped);
    assert_eq!(frame.msg_type, "resync");
    assert_eq!(frame.sheet_id, "sheet-resync");
    assert!(frame.user_id.is_empty());
    let content = frame.content.clone().unwrap_or_default();
    let payload: serde_json::Value = serde_json::from_str(&content).expect("resync payload");
    assert_eq!(payload["reason"], serde_json::json!("lagged"));
    assert_eq!(payload["skipped"], serde_json::json!(skipped));
    let wire = serde_json::to_value(&frame).expect("wire frame");
    assert_eq!(wire["msg_type"], serde_json::json!("resync"));
    assert_eq!(wire["content"], serde_json::json!(content));
}

#[tokio::test]
async fn mentions_require_identity_and_scope_to_the_caller() {
    get_mentions().write().await.insert(
        "u-alice".into(),
        vec![MentionNotification {
            id: "m1".into(),
            sheet_id: "sheet-a".into(),
            from_user_id: "u-bob".into(),
            from_user_name: "Bob".into(),
            to_user_id: "u-alice".into(),
            cell: "A1".into(),
            message: "@Alice please check".into(),
            created_at: Utc::now(),
            read: false,
        }],
    );
    let anonymous = handle_get_mentions(None, Path("u-alice".into())).await;
    assert_eq!(anonymous.expect_err("anonymous").0, StatusCode::UNAUTHORIZED);
    let foreign = handle_get_mentions(Some(Extension(bob())), Path("u-alice".into())).await;
    assert_eq!(foreign.expect_err("foreign").0, StatusCode::FORBIDDEN);
    let owner = handle_get_mentions(Some(Extension(alice())), Path("u-alice".into()))
        .await
        .expect("owner");
    assert_eq!(owner.0["mentions"][0]["id"], serde_json::json!("m1"));
    get_mentions().write().await.remove("u-alice");
}

#[tokio::test]
async fn reconnect_dedupes_presence_and_ping_refreshes_without_broadcast() {
    let id = "sheet-presence-reconnect";
    let first_generation = next_presence_generation();
    let _ = record_presence(
        id,
        "u1",
        "Alice",
        "#111",
        AudiencePolicy::full(),
        first_generation,
    )
    .await;
    let second_generation = next_presence_generation();
    let _ = record_presence(
        id,
        "u1",
        "Alice 2",
        "#222",
        AudiencePolicy::full(),
        second_generation,
    )
    .await;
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
    let owners = get_presence_owners().read().await.clone();
    let mut ping = cursor(id, "u1");
    ping.msg_type = "ping".into();
    stamp_frame_identity(&mut ping, id, "u1", "Alice 2", "#222");
    let _ = handle_message(&state, ping, &tx, &owners, second_generation).await;
    let refreshed = get_presence().read().await.get(id).map(|r| r[0].last_active);
    assert!(refreshed.is_some_and(|now| now > stale), "ping refreshes activity");
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)), "ping is not broadcast");
    get_presence().write().await.remove(id);
    get_presence_owners().write().await.remove(id);
}

#[tokio::test]
async fn cursor_attribution_typing_clear_and_expiry() {
    let (state, _drive) = state();
    let id = "sheet-presence-cursor";
    let generation = next_presence_generation();
    let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
    owners
        .entry(id.to_string())
        .or_default()
        .insert("u-alice".into(), generation);
    get_presence().write().await.insert(id.into(), vec![row("u-alice", None)]);
    let mut forged = cursor(id, "mallory");
    forged.sheet_id = "other-sheet".into();
    stamp_frame_identity(&mut forged, id, "u-alice", "Alice", "#FF6B6B");
    assert_eq!((forged.user_id.as_str(), forged.sheet_id.as_str()), ("u-alice", id));
    assert_eq!(forged.value.as_deref(), Some("B3"));

    let (tx, mut rx) = tokio::sync::broadcast::channel(8);
    let _ = handle_message(&state, forged, &tx, &owners, generation).await;
    assert_eq!(rx.try_recv().expect("cursor").user_id, "u-alice");
    assert_eq!(
        get_presence().read().await.get(id).and_then(|r| r[0].current_cell.as_deref()),
        Some("B3")
    );

    let _ = handle_message(&state, typed(id, "typing_start"), &tx, &owners, generation).await;
    assert_eq!(get_typing().read().await.get(id).map(Vec::len), Some(1));
    let _ = handle_message(&state, typed(id, "typing_stop"), &tx, &owners, generation).await;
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

#[tokio::test]
async fn stale_sheet_socket_late_cursor_typing_and_selection_are_ignored() {
    let (state, _drive) = state();
    let id = "sheet-stale-frame-fence";
    let old_generation = next_presence_generation();
    let mut ownership_presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
    let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
    register_sheet_presence(
        &mut ownership_presence,
        &mut owners,
        id,
        "u1",
        "Alice",
        "#111",
        old_generation,
        Utc::now(),
    );
    let new_generation = next_presence_generation();
    register_sheet_presence(
        &mut ownership_presence,
        &mut owners,
        id,
        "u1",
        "Alice 2",
        "#222",
        new_generation,
        Utc::now(),
    );
    let current_row = ownership_presence.get(id).expect("roster")[0].clone();
    get_presence().write().await.insert(id.into(), vec![current_row]);
    let (tx, mut rx) = tokio::sync::broadcast::channel(8);

    let mut old_cursor = cursor(id, "u1");
    stamp_frame_identity(&mut old_cursor, id, "u1", "Alice", "#111");
    let _ = handle_message(&state, old_cursor, &tx, &owners, old_generation).await;
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));
    assert_eq!(
        get_presence().read().await.get(id).and_then(|r| r[0].current_cell.clone()),
        None,
        "stale cursor does not overwrite the reconnected row"
    );

    let mut old_typing = cursor(id, "u1");
    old_typing.msg_type = "typing_start".into();
    old_typing.row = Some(1);
    old_typing.col = Some(1);
    old_typing.worksheet_index = Some(0);
    stamp_frame_identity(&mut old_typing, id, "u1", "Alice", "#111");
    let _ = handle_message(&state, old_typing, &tx, &owners, old_generation).await;
    assert!(get_typing().read().await.get(id).map_or(true, Vec::is_empty));

    let mut old_selection = cursor(id, "u1");
    old_selection.msg_type = "selection".into();
    old_selection.value = Some(
        serde_json::json!({
            "start_row": 1,
            "start_col": 1,
            "end_row": 2,
            "end_col": 2,
            "worksheet_index": 0
        })
        .to_string(),
    );
    stamp_frame_identity(&mut old_selection, id, "u1", "Alice", "#111");
    let _ = handle_message(&state, old_selection, &tx, &owners, old_generation).await;
    assert!(get_selections().read().await.get(id).map_or(true, Vec::is_empty));
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Empty)));

    let mut fresh = cursor(id, "u1");
    stamp_frame_identity(&mut fresh, id, "u1", "Alice 2", "#222");
    let _ = handle_message(&state, fresh, &tx, &owners, new_generation).await;
    assert_eq!(rx.try_recv().expect("fresh cursor").msg_type, "cursor");
    assert_eq!(
        get_presence().read().await.get(id).and_then(|r| r[0].current_cell.as_deref()),
        Some("B3")
    );
    let mut fresh_typing = cursor(id, "u1");
    fresh_typing.msg_type = "typing_start".into();
    fresh_typing.row = Some(1);
    fresh_typing.col = Some(1);
    fresh_typing.worksheet_index = Some(0);
    stamp_frame_identity(&mut fresh_typing, id, "u1", "Alice 2", "#222");
    let _ = handle_message(&state, fresh_typing, &tx, &owners, new_generation).await;
    assert_eq!(get_typing().read().await.get(id).map(Vec::len), Some(1));

    let mut old_stop = cursor(id, "u1");
    old_stop.msg_type = "typing_stop".into();
    stamp_frame_identity(&mut old_stop, id, "u1", "Alice", "#111");
    let _ = handle_message(&state, old_stop, &tx, &owners, old_generation).await;
    assert_eq!(
        get_typing().read().await.get(id).map(Vec::len),
        Some(1),
        "stale typing_stop cannot clear the reconnected socket's typing"
    );

    get_presence().write().await.remove(id);
    get_typing().write().await.remove(id);
    get_selections().write().await.remove(id);
}

#[tokio::test]
async fn cursor_frame_carries_worksheet_index_to_presence_and_peers() {
    let (state, _drive) = state();
    let id = "sheet-presence-worksheet";
    let generation = next_presence_generation();
    let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
    owners
        .entry(id.to_string())
        .or_default()
        .insert("u-alice".into(), generation);
    get_presence()
        .write()
        .await
        .insert(id.into(), vec![row("u-alice", None)]);
    let (tx, mut rx) = tokio::sync::broadcast::channel(8);

    let mut on_second = cursor(id, "u-alice");
    on_second.worksheet_index = Some(2);
    on_second.row = Some(5);
    on_second.col = Some(3);
    stamp_frame_identity(&mut on_second, id, "u-alice", "Alice", "#FF6B6B");
    let _ = handle_message(&state, on_second, &tx, &owners, generation).await;
    let broadcast = rx.try_recv().expect("cursor frame");
    assert_eq!(broadcast.msg_type, "cursor");
    assert_eq!(broadcast.worksheet_index, Some(2));
    {
        let presence = get_presence().read().await;
        let member = &presence.get(id).expect("roster")[0];
        assert_eq!(member.current_worksheet, Some(2));
        assert_eq!(member.current_cell.as_deref(), Some("D6"));
    }

    let mut legacy = cursor(id, "u-alice");
    legacy.worksheet_index = None;
    legacy.row = Some(1);
    legacy.col = Some(1);
    stamp_frame_identity(&mut legacy, id, "u-alice", "Alice", "#FF6B6B");
    let _ = handle_message(&state, legacy, &tx, &owners, generation).await;
    let broadcast = rx.try_recv().expect("legacy cursor frame");
    assert_eq!(
        broadcast.worksheet_index,
        Some(2),
        "a cursor without worksheet_index keeps the stored worksheet"
    );
    {
        let presence = get_presence().read().await;
        let member = &presence.get(id).expect("roster")[0];
        assert_eq!(member.current_worksheet, Some(2));
        assert_eq!(member.current_cell.as_deref(), Some("B2"));
    }
    get_presence().write().await.remove(id);
}
