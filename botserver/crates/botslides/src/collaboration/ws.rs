use super::send_queue::{drain_ready, SendQueue, SEND_QUEUE_CAPACITY};
use super::ws_frames::{
    apply_slide_cursor_frame, apply_slide_selection_frame, apply_slide_typing_start_frame,
    apply_slide_typing_stop_frame, owns_slides_generation,
};
use super::ws_guard::{
    authorize_slides_ws, clear_slides_typing, mark_slides_presence_active,
    next_presence_generation, register_slides_presence, release_slides_presence,
    stamp_slide_frame,
};
use crate::collaboration::ws_auth::{
    access_token_cookie, extract_user_from_token, reason_code, unauthorized, WsAuthQuery,
};
use crate::collaboration::{
    get_mentions, get_presence, get_presence_owners, get_presenter_control, get_questions,
    get_selections, get_slide_channels, get_typing, MentionNotification, PresenterControl,
    Question,
};
use crate::storage::DriveOps;
use crate::types::SlideMessage;
use crate::SlidesState;
use axum::extract::{
    ws::{Message, WebSocket, WebSocketUpgrade},
    Path, Query, State,
};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use futures_util::{stream::SplitSink, SinkExt, StreamExt};
use std::sync::Arc;

pub async fn handle_slides_websocket<D: DriveOps + Send + Sync + 'static>(
    ws: WebSocketUpgrade,
    Path(presentation_id): Path<String>,
    Query(q): Query<WsAuthQuery>,
    headers: HeaderMap,
    State(state): State<Arc<SlidesState<D>>>,
) -> Response {
    // Browser sessions no longer expose a readable token; the same-origin
    // upgrade carries the HttpOnly cookie, which is verified identically.
    let token = if q.token.trim().is_empty() {
        access_token_cookie(&headers).unwrap_or_default()
    } else {
        q.token.trim().to_string()
    };
    match extract_user_from_token(&token) {
        Ok(identity) => {
            match authorize_slides_ws(state.as_ref(), &presentation_id, &identity).await {
                Ok(()) => ws
                    .on_upgrade(move |socket| {
                        handle_slides_connection(socket, presentation_id, identity)
                    })
                    .into_response(),
                Err(response) => response,
            }
        }
        Err(reason) => {
            log::warn!(
                "slides ws refused for presentation {presentation_id}: {}",
                reason_code(&reason)
            );
            unauthorized(reason)
        }
    }
}

async fn handle_slides_connection(
    socket: WebSocket,
    presentation_id: String,
    identity: (String, String),
) {
    let (mut sender, mut receiver) = socket.split();

    let channels = get_slide_channels();
    let broadcast_tx = {
        let mut channels_write = channels.write().await;
        channels_write
            .entry(presentation_id.clone())
            .or_insert_with(|| tokio::sync::broadcast::channel(100).0)
            .clone()
    };

    let mut broadcast_rx = broadcast_tx.subscribe();

    // Only a verified identity reaches this point; there is no guest fallback.
    let (user_id, user_name) = identity;
    let user_id_for_send = user_id.clone();
    let user_color = {
        use rand::Rng;
        let colors = [
            "#FF6B6B", "#4ECDC4", "#45B7D1", "#96CEB4", "#FFEAA7", "#DDA0DD",
        ];
        let idx = rand::rng().random_range(0..colors.len());
        colors[idx].to_string()
    };

    let presence_generation = next_presence_generation();
    register_slides_presence(
        &presentation_id,
        &user_id,
        &user_name,
        &user_color,
        presence_generation,
    )
    .await;

    let join_msg = SlideMessage {
        msg_type: "join".to_string(),
        presentation_id: presentation_id.clone(),
        user_id: user_id.clone(),
        user_name: user_name.clone(),
        user_color: user_color.clone(),
        slide_index: None,
        element_id: None,
        data: None,
        content: None,
        timestamp: chrono::Utc::now(),
    };

    if let Err(e) = broadcast_tx.send(join_msg) {
        log::error!("Failed to broadcast join: {}", e);
    }

    // #3055 — a socket only receives frames broadcast after it subscribed, so
    // the joining client never learned who was already in the room: the avatar
    // bar stayed empty and follow had nobody to list. Hand this socket the
    // current roster as ordinary join frames before the send task takes it.
    {
        let presence = get_presence().read().await;
        if let Some(users) = presence.get(&presentation_id) {
            for peer in users.iter() {
                if peer.user_id == user_id {
                    continue;
                }
                let roster_msg = SlideMessage {
                    msg_type: "join".to_string(),
                    presentation_id: presentation_id.clone(),
                    user_id: peer.user_id.clone(),
                    user_name: peer.user_name.clone(),
                    user_color: peer.user_color.clone(),
                    slide_index: peer.current_slide,
                    element_id: peer.current_element.clone(),
                    data: None,
                    content: None,
                    timestamp: chrono::Utc::now(),
                };
                let Ok(json) = serde_json::to_string(&roster_msg) else {
                    continue;
                };
                if sender.send(Message::Text(json)).await.is_err() {
                    break;
                }
            }
        }
    }

    let broadcast_tx_clone = broadcast_tx.clone();
    let user_id_clone = user_id.clone();
    let presentation_id_clone = presentation_id.clone();
    let user_name_clone = user_name.clone();
    let user_color_clone = user_color.clone();

    let mut receive_task = tokio::spawn(async move {
        while let Some(msg) = receiver.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    if let Ok(mut slide_msg) = serde_json::from_str::<SlideMessage>(&text) {
                        let mut suppress = false;
                        // A newer socket for this user owns the room row now;
                        // ignore late frames from the superseded connection.
                        let owners = get_presence_owners().read().await;
                        if !owns_slides_generation(
                            &owners,
                            &presentation_id_clone,
                            &user_id_clone,
                            presence_generation,
                        ) {
                            log::debug!(
                                "slides collab: ignored stale socket frame for {user_id_clone} on {presentation_id_clone}"
                            );
                            continue;
                        }
                        stamp_slide_frame(
                            &mut slide_msg,
                            &presentation_id_clone,
                            &user_id_clone,
                            &user_name_clone,
                            &user_color_clone,
                        );
                        if slide_msg.msg_type == "ping" {
                            mark_slides_presence_active(&presentation_id_clone, &user_id_clone)
                                .await;
                            continue;
                        }

                        match slide_msg.msg_type.as_str() {
                            "slide_change" | "cursor" => {
                                let mut presence = get_presence().write().await;
                                if !apply_slide_cursor_frame(
                                    &mut *presence,
                                    &owners,
                                    &presentation_id_clone,
                                    &user_id_clone,
                                    presence_generation,
                                    slide_msg.slide_index,
                                    slide_msg.element_id.as_deref(),
                                    chrono::Utc::now(),
                                ) {
                                    continue;
                                }
                            }
                            "typing_start" => {
                                if let (Some(slide_idx), Some(element_id)) =
                                    (slide_msg.slide_index, &slide_msg.element_id)
                                {
                                    let mut typing = get_typing().write().await;
                                    if !apply_slide_typing_start_frame(
                                        &mut *typing,
                                        &owners,
                                        &presentation_id_clone,
                                        &user_id_clone,
                                        &user_name_clone,
                                        presence_generation,
                                        slide_idx,
                                        element_id.as_str(),
                                        chrono::Utc::now(),
                                    ) {
                                        continue;
                                    }
                                }
                            }
                            "typing_stop" => {
                                let mut typing = get_typing().write().await;
                                if !apply_slide_typing_stop_frame(
                                    &mut *typing,
                                    &owners,
                                    &presentation_id_clone,
                                    &user_id_clone,
                                    presence_generation,
                                ) {
                                    continue;
                                }
                            }
                            "selection" => {
                                if let Some(data) = &slide_msg.data {
                                    let selection = match (
                                        data.get("slide_index").and_then(|v| v.as_u64()),
                                        data.get("element_ids").and_then(|v| v.as_array()),
                                    ) {
                                        (Some(slide_idx), Some(element_ids)) => {
                                            let ids = element_ids
                                                .iter()
                                                .filter_map(|v| v.as_str().map(str::to_string))
                                                .collect::<Vec<_>>();
                                            Some((slide_idx as usize, ids))
                                        }
                                        _ => None,
                                    };
                                    let mut sels_map = get_selections().write().await;
                                    if !apply_slide_selection_frame(
                                        &mut *sels_map,
                                        &owners,
                                        &presentation_id_clone,
                                        &user_id_clone,
                                        &user_name_clone,
                                        &user_color_clone,
                                        presence_generation,
                                        selection,
                                    ) {
                                        continue;
                                    }
                                }
                            }
                            "mention" => {
                                if let Some(data) = &slide_msg.data {
                                    if let (Some(to_user), Some(message), Some(slide_idx)) = (
                                        data.get("to_user_id").and_then(|v| v.as_str()),
                                        data.get("message").and_then(|v| v.as_str()),
                                        data.get("slide_index").and_then(|v| v.as_u64()),
                                    ) {
                                        let mut mentions = get_mentions().write().await;
                                        let user_mentions =
                                            mentions.entry(to_user.to_string()).or_default();
                                        user_mentions.push(MentionNotification {
                                            id: uuid::Uuid::new_v4().to_string(),
                                            presentation_id: presentation_id_clone.clone(),
                                            from_user_id: user_id_clone.clone(),
                                            from_user_name: user_name_clone.clone(),
                                            to_user_id: to_user.to_string(),
                                            slide_index: slide_idx as usize,
                                            message: message.to_string(),
                                            created_at: chrono::Utc::now(),
                                            read: false,
                                        });
                                    }
                                }
                            }
                            "question" => {
                                let text = slide_msg
                                    .data
                                    .as_ref()
                                    .and_then(|v| v.get("text"))
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string());
                                if let Some(text) = text {
                                    let qid = uuid::Uuid::new_v4().to_string();
                                    let mut questions = get_questions().write().await;
                                    questions
                                        .entry(presentation_id_clone.clone())
                                        .or_default()
                                        .push(Question {
                                            id: qid.clone(),
                                            presentation_id: presentation_id_clone.clone(),
                                            author_id: user_id_clone.clone(),
                                            author_name: user_name_clone.clone(),
                                            author_color: user_color_clone.clone(),
                                            text,
                                            slide_index: slide_msg.slide_index,
                                            upvotes: 0,
                                            answered: false,
                                            created_at: chrono::Utc::now(),
                                        });
                                    // Echo the authoritative id so peer upvotes
                                    // resolve against the stored question.
                                    if let Some(obj) =
                                        slide_msg.data.as_mut().and_then(|v| v.as_object_mut())
                                    {
                                        obj.insert(
                                            "question_id".to_string(),
                                            serde_json::Value::String(qid),
                                        );
                                    }
                                }
                            }
                            "question_upvote" | "question_answered" => {
                                if let Some(data) = &slide_msg.data {
                                    if let Some(qid) =
                                        data.get("question_id").and_then(|v| v.as_str())
                                    {
                                        let mut questions = get_questions().write().await;
                                        if let Some(list) =
                                            questions.get_mut(&presentation_id_clone)
                                        {
                                            for q in list.iter_mut() {
                                                if q.id == qid {
                                                    if slide_msg.msg_type == "question_upvote" {
                                                        q.upvotes += 1;
                                                    } else {
                                                        q.answered = true;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            "presenter_take" | "presenter_assign" | "presenter_release" => {
                                let mut controls = get_presenter_control().write().await;
                                match slide_msg.msg_type.as_str() {
                                    "presenter_take" => {
                                        controls
                                            .entry(presentation_id_clone.clone())
                                            .or_insert_with(|| PresenterControl {
                                                presentation_id: presentation_id_clone.clone(),
                                                presenter_id: user_id_clone.clone(),
                                                presenter_name: user_name_clone.clone(),
                                                co_presenters: Vec::new(),
                                            });
                                    }
                                    "presenter_assign" => {
                                        let target = slide_msg
                                            .data
                                            .as_ref()
                                            .and_then(|v| v.get("target_user_id"))
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string());
                                        if let Some(target) = target {
                                            let entry = controls
                                                .entry(presentation_id_clone.clone())
                                                .or_insert_with(|| PresenterControl {
                                                    presentation_id: presentation_id_clone.clone(),
                                                    presenter_id: user_id_clone.clone(),
                                                    presenter_name: user_name_clone.clone(),
                                                    co_presenters: Vec::new(),
                                                });
                                            if !entry.co_presenters.iter().any(|c| c == &target) {
                                                entry.co_presenters.push(target);
                                            }
                                        }
                                    }
                                    "presenter_release" => {
                                        let is_presenter = controls
                                            .get(&presentation_id_clone)
                                            .map(|c| c.presenter_id == user_id_clone)
                                            .unwrap_or(false);
                                        if is_presenter {
                                            controls.remove(&presentation_id_clone);
                                        } else if let Some(control) =
                                            controls.get_mut(&presentation_id_clone)
                                        {
                                            control.co_presenters.retain(|c| c != &user_id_clone);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            "remote_nav" => {
                                let authorized = {
                                    let controls = get_presenter_control().read().await;
                                    match controls.get(&presentation_id_clone) {
                                        Some(c) => {
                                            c.presenter_id == user_id_clone
                                                || c.co_presenters.contains(&user_id_clone)
                                        }
                                        None => false,
                                    }
                                };
                                if !authorized {
                                    suppress = true;
                                }
                            }
                            _ => {}
                        }

                        if !suppress {
                            if let Err(e) = broadcast_tx_clone.send(slide_msg) {
                                log::error!("Failed to broadcast message: {}", e);
                            }
                        }
                    }
                }
                Ok(Message::Close(_)) => break,
                Err(e) => {
                    log::error!("WebSocket error: {}", e);
                    break;
                }
                _ => {}
            }
        }
    });

    let presentation_id_for_send = presentation_id.clone();
    let mut send_task = tokio::spawn(async move {
        let mut queue = SendQueue::new(SEND_QUEUE_CAPACITY);
        loop {
            let first = match broadcast_rx.recv().await {
                Ok(msg) => msg,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    // #3716 — reset the bounded socket queue and tell the
                    // client explicitly so it can reconcile the deck instead
                    // of silently missing edits.
                    queue.reset_for_lag(&presentation_id_for_send, skipped);
                    let (drained, more_lagged) = drain_ready(&mut broadcast_rx);
                    if let Some(more) = more_lagged {
                        queue.reset_for_lag(&presentation_id_for_send, more);
                    }
                    let batch: Vec<SlideMessage> = drained
                        .into_iter()
                        .filter(|msg| msg.user_id != user_id_for_send)
                        .collect();
                    queue.push_batch(batch);
                    if !flush_send_queue(&mut sender, &mut queue).await {
                        break;
                    }
                    continue;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };

            let mut batch = vec![first];
            let (drained, lagged) = drain_ready(&mut broadcast_rx);
            batch.extend(drained);
            if let Some(skipped) = lagged {
                queue.reset_for_lag(&presentation_id_for_send, skipped);
            }
            batch.retain(|msg| msg.user_id != user_id_for_send);
            queue.push_batch(batch);
            if !flush_send_queue(&mut sender, &mut queue).await {
                break;
            }
        }
        queue.close();
    });

    let presentation_id_leave = presentation_id.clone();
    let user_id_leave = user_id.clone();

    let leave_msg = SlideMessage {
        msg_type: "leave".to_string(),
        presentation_id: presentation_id.clone(),
        user_id: user_id.clone(),
        user_name,
        user_color,
        slide_index: None,
        element_id: None,
        data: None,
        content: None,
        timestamp: chrono::Utc::now(),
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

    let released = release_slides_presence(
        &presentation_id_leave,
        &user_id_leave,
        presence_generation,
    )
    .await;
    if !released {
        // A newer socket owns this user now; its typing, selection and roster
        // row must survive this socket's teardown.
        return;
    }

    clear_slides_typing(&presentation_id_leave, &user_id_leave).await;

    {
        let mut sels = get_selections().write().await;
        if let Some(s) = sels.get_mut(&presentation_id_leave) {
            s.retain(|s| s.user_id != user_id_leave);
        }
    }

    if let Err(e) = broadcast_tx.send(leave_msg) {
        log::info!("User left (broadcast may have no receivers): {}", e);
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
