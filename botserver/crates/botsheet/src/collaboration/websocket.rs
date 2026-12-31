use super::send_queue::{drain_ready, SendQueue, SEND_QUEUE_CAPACITY};
use super::{
    ensure_sweep_started, get_collab_channels, get_presence, get_presence_owners,
    get_random_color, get_selections, get_typing, scrub_presence, sheet_audience,
    PresenceAudience, UserPresence,
};
use crate::state::SheetState;
use crate::types::CollabMessage;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use chrono::Utc;
use futures_util::{stream::SplitSink, SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::broadcast;

mod websocket_auth;

use self::websocket_auth::{extract_user_from_request, reason_code, unauthorized, WsAuthQuery};

static NEXT_PRESENCE_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Returns a process-unique socket generation used to guard presence teardown.
pub(super) fn next_presence_generation() -> u64 {
    NEXT_PRESENCE_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// Registers a sheet presence row and records which socket generation owns it.
pub(super) fn register_sheet_presence(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &mut HashMap<String, HashMap<String, u64>>,
    sheet_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    generation: u64,
    now: chrono::DateTime<Utc>,
) {
    let users = presence.entry(sheet_id.to_string()).or_default();
    users.retain(|member| member.user_id != user_id);
    users.push(UserPresence {
        user_id: user_id.to_string(),
        user_name: user_name.to_string(),
        user_color: user_color.to_string(),
        current_cell: None,
        current_worksheet: Some(0),
        last_active: now,
        status: "active".to_string(),
    });
    owners
        .entry(sheet_id.to_string())
        .or_default()
        .insert(user_id.to_string(), generation);
}

/// Removes the presence row only when this socket still owns it.
pub(super) fn release_sheet_presence(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &mut HashMap<String, HashMap<String, u64>>,
    sheet_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    let current = owners
        .get(sheet_id)
        .and_then(|room| room.get(user_id))
        .copied();
    if current != Some(generation) {
        return false;
    }
    let remove_room = if let Some(room) = owners.get_mut(sheet_id) {
        room.remove(user_id);
        room.is_empty()
    } else {
        false
    };
    if remove_room {
        owners.remove(sheet_id);
    }
    let remove_users = if let Some(users) = presence.get_mut(sheet_id) {
        users.retain(|member| member.user_id != user_id);
        users.is_empty()
    } else {
        false
    };
    if remove_users {
        presence.remove(sheet_id);
    }
    true
}

/// The explicit "you missed frames" frame, matching Docs protocol semantics.
pub(super) fn resync_frame(sheet_id: &str, skipped: u64) -> CollabMessage {
    CollabMessage {
        msg_type: "resync".to_string(),
        sheet_id: sheet_id.to_string(),
        user_id: String::new(),
        user_name: String::new(),
        user_color: String::new(),
        row: None,
        col: None,
        value: None,
        formula: None,
        display_value: None,
        content: Some(
            serde_json::json!({ "reason": "lagged", "skipped": skipped }).to_string(),
        ),
        worksheet_index: None,
        seq: None,
        target_user_id: None,
        timestamp: Utc::now(),
    }
}

/// Records the verified socket identity as the one presence row for this user
/// in the workbook and returns the audience-safe public identity for join/leave
/// frames. Reconnects replace the previous row instead of duplicating it
/// (#3050); a restricted workbook never stores a raw name/cell in the room.
pub(super) async fn record_presence(
    sheet_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    audience: super::AudiencePolicy,
    generation: u64,
) -> (String, String, String) {
    let (public_id, public_name, public_color) =
        if audience.presence == PresenceAudience::Full {
            (
                user_id.to_string(),
                user_name.to_string(),
                user_color.to_string(),
            )
        } else {
            let safe = scrub_presence(
                audience,
                &[UserPresence {
                    user_id: user_id.to_string(),
                    user_name: user_name.to_string(),
                    user_color: user_color.to_string(),
                    current_cell: None,
                    current_worksheet: None,
                    last_active: Utc::now(),
                    status: "active".to_string(),
                }],
            );
            match safe.into_iter().next() {
                Some(member) => (member.user_id, member.user_name, member.user_color),
                None => (
                    user_id.to_string(),
                    user_name.to_string(),
                    user_color.to_string(),
                ),
            }
        };
    {
        let mut owners = get_presence_owners().write().await;
        let mut presence = get_presence().write().await;
        register_sheet_presence(
            &mut *presence,
            &mut *owners,
            sheet_id,
            user_id,
            user_name,
            user_color,
            generation,
            Utc::now(),
        );
    }
    (public_id, public_name, public_color)
}

/// Replaces the frame's claimed identity with the verified socket identity so
/// a peer cannot attribute a cursor or edit to somebody else.
pub(super) fn stamp_frame_identity(
    collab_msg: &mut CollabMessage,
    sheet_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
) {
    collab_msg.user_id = user_id.to_string();
    collab_msg.user_name = user_name.to_string();
    collab_msg.user_color = user_color.to_string();
    collab_msg.sheet_id = sheet_id.to_string();
    collab_msg.timestamp = Utc::now();
    if collab_msg.value.is_none() {
        collab_msg.value = collab_msg.content.clone();
    }
}

fn forbidden_sheet() -> Response {
    (
        axum::http::StatusCode::FORBIDDEN,
        [
            ("x-auth-error", "forbidden_resource"),
            ("x-auth-reason", "sheet_access_denied"),
        ],
        axum::Json(serde_json::json!({
            "error": "sheet_access_denied",
            "code": "sheet_ws_forbidden",
            "reason": "sheet_access_denied",
        })),
    )
        .into_response()
}

pub async fn handle_sheet_websocket(
    ws: WebSocketUpgrade,
    State(state): State<Arc<SheetState>>,
    Path(sheet_id): Path<String>,
    Query(q): Query<WsAuthQuery>,
    headers: HeaderMap,
) -> Response {
    // #3705 — a cookie-only SSO session has no JS-readable token, so the
    // upgrade is authenticated by the HttpOnly `gb-access-token` cookie when
    // the query string carries none. Bearer (non-browser clients) still wins.
    match extract_user_from_request(&headers, &q.token) {
        Ok(identity) => {
            if state
                .sessions
                .get_or_load(state.as_ref(), &identity.0, &sheet_id)
                .await
                .is_err()
            {
                log::warn!("sheet ws refused for sheet {sheet_id}: sheet_access_denied");
                return forbidden_sheet();
            }
            ws.on_upgrade(move |socket| {
                handle_sheet_connection(socket, state, sheet_id, identity)
            })
            .into_response()
        }
        Err(reason) => {
            log::warn!(
                "sheet ws refused for sheet {sheet_id}: {}",
                reason_code(&reason)
            );
            unauthorized(reason)
        }
    }
}

pub async fn handle_sheet_connection(
    socket: WebSocket,
    state: Arc<SheetState>,
    sheet_id: String,
    identity: (String, String),
) {
    ensure_sweep_started();
    let (mut sender, mut receiver) = socket.split();

    let channels = get_collab_channels();
    let broadcast_tx = {
        let mut channels_write = channels.write().await;
        channels_write
            .entry(sheet_id.clone())
            .or_insert_with(|| broadcast::channel(100).0)
            .clone()
    };

    let mut broadcast_rx = broadcast_tx.subscribe();

    // #3210 — control frames (undo, anchors, offline replay) are answered on
    // the requesting socket only. The broadcast channel cannot carry a targeted
    // reply because the sender task drops frames authored by the recipient, so
    // replies travel on their own queue to the same writer task.
    let (reply_tx, mut reply_rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    // Only a verified identity reaches this point; there is no guest fallback.
    let (user_id, user_name) = identity;
    let user_id_for_send = user_id.clone();
    let user_color = get_random_color();
    let audience = sheet_audience(&sheet_id);
    let presence_generation = next_presence_generation();
    let (public_id, public_name, public_color) = record_presence(
        &sheet_id,
        &user_id,
        &user_name,
        &user_color,
        audience,
        presence_generation,
    )
    .await;

    let join_msg = CollabMessage {
        msg_type: "join".to_string(),
        sheet_id: sheet_id.clone(),
        user_id: public_id.clone(),
        user_name: public_name.clone(),
        user_color: public_color.clone(),
        row: None,
        col: None,
        value: None,
        formula: None,
        display_value: None,
        content: None,
        worksheet_index: None,
        seq: None,
        target_user_id: None,
        timestamp: Utc::now(),
    };

    if let Err(e) = broadcast_tx.send(join_msg) {
        log::error!("Failed to broadcast join: {e}");
    }

    // #3050 — the broadcast above only reaches sockets that subscribed before
    // this one, so a late joiner never learned who was already in the room
    // (the presence list was one-sided). Replay the roster to the newcomer as
    // join frames on its own socket.
    {
        let presence = get_presence().read().await;
        if let Some(users) = presence.get(&sheet_id) {
            for raw in users.iter().filter(|member| member.user_id != user_id) {
                for member in scrub_presence(audience, std::slice::from_ref(raw)) {
                    let snapshot = CollabMessage {
                        msg_type: "join".to_string(),
                        sheet_id: sheet_id.clone(),
                        user_id: member.user_id,
                        user_name: member.user_name,
                        user_color: member.user_color,
                        row: None,
                        col: None,
                        value: None,
                        formula: None,
                        display_value: None,
                        content: None,
                        worksheet_index: None,
                        seq: None,
                        target_user_id: None,
                        timestamp: Utc::now(),
                    };
                    if let Ok(text) = serde_json::to_string(&snapshot) {
                        if sender.send(Message::Text(text)).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }

    let broadcast_tx_clone = broadcast_tx.clone();
    let user_id_clone = user_id.clone();
    let sheet_id_clone = sheet_id.clone();
    let user_name_clone = user_name.clone();
    let user_color_clone = user_color.clone();
    let state_clone = Arc::clone(&state);
    let reply_tx_receive = reply_tx.clone();

    let mut receive_task = tokio::spawn(async move {
        while let Some(msg) = receiver.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    // A newer socket for this user owns the room row; ignore
                    // late frames from the superseded connection until it
                    // closes, including targeted control frames.
                    let owners = get_presence_owners().read().await;
                    if !super::socket_frames::owns_sheet_generation(
                        &owners,
                        &sheet_id_clone,
                        &user_id_clone,
                        presence_generation,
                    ) {
                        log::debug!(
                            "sheet collab: ignored stale socket frame for {user_id_clone} on {sheet_id_clone}"
                        );
                        continue;
                    }
                    // #3210 — undo/redo/anchor/offline-replay frames carry data
                    // the edit envelope does not model, so they are parsed
                    // first and answered only to this connection.
                    if let Some(parsed) = super::parse_frame(&text) {
                        let reply = match parsed {
                            Ok(frame) => {
                                let requester = super::control_dispatch::Requester {
                                    id: &user_id_clone,
                                    name: &user_name_clone,
                                    color: &user_color_clone,
                                };
                                let result = super::control_dispatch::handle(
                                    &state_clone,
                                    &sheet_id_clone,
                                    requester,
                                    frame,
                                )
                                .await;
                                for frame in result.broadcasts {
                                    if let Err(e) = broadcast_tx_clone.send(frame) {
                                        log::warn!("sheet collab: control broadcast failed: {e}");
                                    }
                                }
                                result.reply
                            }
                            Err(error) => super::SheetCollabReply::Refused {
                                code: error.code(),
                                message: error.message(),
                                worksheet: None,
                                worksheet_index: None,
                                row: None,
                                col: None,
                                address: None,
                                reason: None,
                                current_value: None,
                            },
                        };
                        match serde_json::to_string(&reply) {
                            Ok(text) => {
                                let _ = reply_tx_receive.send(text);
                            }
                            Err(e) => log::error!("sheet collab: reply encode failed: {e}"),
                        }
                        continue;
                    }
                    if let Ok(mut collab_msg) = serde_json::from_str::<CollabMessage>(&text) {
                        // Identity is always the verified socket, never the
                        // frame: a peer cannot claim to be somebody else.
                        stamp_frame_identity(
                            &mut collab_msg,
                            &sheet_id_clone,
                            &user_id_clone,
                            &user_name_clone,
                            &user_color_clone,
                        );
                        if let Some(targeted) = super::socket_frames::handle_message(
                            &state_clone,
                            collab_msg,
                            &broadcast_tx_clone,
                            &owners,
                            presence_generation,
                        )
                        .await
                        {
                            match serde_json::to_string(&targeted) {
                                Ok(text) => {
                                    let _ = reply_tx_receive.send(text);
                                }
                                Err(e) => {
                                    log::error!("sheet collab: targeted reply encode failed: {e}");
                                }
                            }
                        }
                    } else {
                        // #2447 — log length only; payload may contain cell content.
                        log::warn!(
                            "collab: dropped unparseable WS frame ({} bytes)",
                            text.len()
                        );
                    }
                }
                Ok(Message::Close(_)) => break,
                Err(e) => {
                    log::error!("WebSocket error: {e}");
                    break;
                }
                _ => {}
            }
        }
    });

    let public_id_for_send = public_id.clone();
    let sheet_id_for_send = sheet_id.clone();
    let mut send_task = tokio::spawn(async move {
        let mut queue = SendQueue::new(SEND_QUEUE_CAPACITY);
        loop {
            tokio::select! {
                // A targeted reply (undo_ack, anchors, offline_merged, refused)
                // always reaches the connection that asked for it.
                reply = reply_rx.recv() => {
                    let Some(text) = reply else { break };
                    if !flush_send_queue(&mut sender, &mut queue).await {
                        break;
                    }
                    if sender.send(Message::Text(text)).await.is_err() {
                        break;
                    }
                }
                msg = broadcast_rx.recv() => {
                    let first = match msg {
                        Ok(msg) => msg,
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            // #3716 — reset the bounded socket queue and tell the
                            // client explicitly so it can reconcile the workbook
                            // instead of silently missing edits.
                            queue.reset_for_lag(&sheet_id_for_send, skipped);
                            let (drained, more_lagged) = drain_ready(&mut broadcast_rx);
                            if let Some(more) = more_lagged {
                                queue.reset_for_lag(&sheet_id_for_send, more);
                            }
                            let batch: Vec<CollabMessage> = drained
                                .into_iter()
                                .filter(|msg| {
                                    msg.user_id != user_id_for_send
                                        && msg.user_id != public_id_for_send
                                })
                                .collect();
                            queue.push_batch(batch);
                            if !flush_send_queue(&mut sender, &mut queue).await {
                                break;
                            }
                            continue;
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    };
                    let mut batch = vec![first];
                    let (drained, lagged) = drain_ready(&mut broadcast_rx);
                    batch.extend(drained);
                    if let Some(skipped) = lagged {
                        queue.reset_for_lag(&sheet_id_for_send, skipped);
                    }
                    batch.retain(|msg| {
                        msg.user_id != user_id_for_send && msg.user_id != public_id_for_send
                    });
                    queue.push_batch(batch);
                    if !flush_send_queue(&mut sender, &mut queue).await {
                        break;
                    }
                }
            }
        }
        queue.close();
    });

    let sheet_id_leave = sheet_id.clone();
    let user_id_leave = user_id.clone();

    let leave_msg = CollabMessage {
        msg_type: "leave".to_string(),
        sheet_id: sheet_id.clone(),
        user_id: public_id,
        user_name: public_name,
        user_color: public_color,
        row: None,
        col: None,
        value: None,
        formula: None,
        display_value: None,
        content: None,
        worksheet_index: None,
        seq: None,
        target_user_id: None,
        timestamp: Utc::now(),
    };

    tokio::select! {
        _ = &mut receive_task => {}
        _ = &mut send_task => {}
    }

    // #3716 — stop the sibling task and release its per-socket queue even when
    // only one side of the split socket noticed the disconnect, so no send or
    // receive task outlives the connection.
    receive_task.abort();
    send_task.abort();
    let _ = receive_task.await;
    let _ = send_task.await;

    let released = {
        let mut owners = get_presence_owners().write().await;
        let mut presence = get_presence().write().await;
        release_sheet_presence(
            &mut *presence,
            &mut *owners,
            &sheet_id_leave,
            &user_id_leave,
            presence_generation,
        )
    };
    if !released {
        // A newer socket owns this user now; its typing, selection and roster
        // row must survive this socket's teardown.
        return;
    }

    {
        let mut typing = get_typing().write().await;
        if let Some(indicators) = typing.get_mut(&sheet_id_leave) {
            indicators.retain(|t| t.user_id != user_id_leave);
        }
    }

    {
        let mut selections = get_selections().write().await;
        if let Some(sels) = selections.get_mut(&sheet_id_leave) {
            sels.retain(|s| s.user_id != user_id_leave);
        }
    }
    if let Err(e) = broadcast_tx.send(leave_msg) {
        log::warn!("Sheet collaboration: failed to broadcast leave: {e}");
    }
}

async fn flush_send_queue(
    sender: &mut SplitSink<WebSocket, Message>,
    queue: &mut SendQueue,
) -> bool {
    for message in queue.drain_all() {
        let Ok(json) = serde_json::to_string(&message) else {
            continue;
        };
        if sender.send(Message::Text(json)).await.is_err() {
            return false;
        }
    }
    true
}
