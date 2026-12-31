use super::*;
use super::frame_fence::{
    apply_cursor_frame, apply_selection_frame, apply_typing_start_frame, apply_typing_stop_frame,
    owns_presence_generation,
};
use super::send_queue::{coalesce, drain_ready, resync_frame};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PRESENCE_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Returns a process-unique socket generation used to guard presence teardown.
pub(super) fn next_presence_generation() -> u64 {
    NEXT_PRESENCE_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// Stamps verified socket identity over any claimed cursor attribution.
pub(super) fn adopt_frame_identity(
    collab_msg: &mut CollabMessage,
    doc_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
) {
    collab_msg.user_id = user_id.to_string();
    collab_msg.user_name = user_name.to_string();
    collab_msg.user_color = user_color.to_string();
    collab_msg.doc_id = doc_id.to_string();
    collab_msg.timestamp = Utc::now();
}
/// Inserts or replaces the one presence row per user (reconnect dedupe).
pub(super) fn upsert_presence(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    doc_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    now: chrono::DateTime<Utc>,
) {
    let users = presence.entry(doc_id.to_string()).or_default();
    users.retain(|member| member.user_id != user_id);
    users.push(UserPresence {
        user_id: user_id.to_string(),
        user_name: user_name.to_string(),
        user_color: user_color.to_string(),
        cursor_position: None,
        last_active: now,
        status: "active".to_string(),
    });
}
/// Registers a presence row and records which socket generation owns it.
pub(super) fn register_presence_owner(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &mut HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    now: chrono::DateTime<Utc>,
    generation: u64,
) {
    upsert_presence(
        presence, doc_id, user_id, user_name, user_color, now,
    );
    owners
        .entry(doc_id.to_string())
        .or_default()
        .insert(user_id.to_string(), generation);
}

/// Removes the presence row only when this socket still owns it. An old
/// socket's late teardown must not clobber a newer reconnect's row.
pub(super) fn release_presence_owner(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &mut HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    let current = owners
        .get(doc_id)
        .and_then(|room| room.get(user_id))
        .copied();
    if current != Some(generation) {
        return false;
    }
    let remove_room = if let Some(room) = owners.get_mut(doc_id) {
        room.remove(user_id);
        room.is_empty()
    } else {
        false
    };
    if remove_room {
        owners.remove(doc_id);
    }
    let remove_users = if let Some(users) = presence.get_mut(doc_id) {
        users.retain(|member| member.user_id != user_id);
        users.is_empty()
    } else {
        false
    };
    if remove_users {
        presence.remove(doc_id);
    }
    true
}

/// Refreshes activity without emitting a presence frame.
pub(super) fn touch_presence(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    doc_id: &str,
    user_id: &str,
    now: chrono::DateTime<Utc>,
) {
    if let Some(users) = presence.get_mut(doc_id) {
        for user in users.iter_mut().filter(|u| u.user_id == user_id) {
            user.last_active = now;
        }
    }
}

/// Clears one sender's typing row, leaving other peers untouched.
pub(super) fn clear_typing_for(
    typing: &mut HashMap<String, Vec<TypingIndicator>>,
    doc_id: &str,
    user_id: &str,
) {
    if let Some(indicators) = typing.get_mut(doc_id) {
        indicators.retain(|t| t.user_id != user_id);
    }
}

pub(super) async fn handle_docs_connection(
    socket: WebSocket,
    doc_id: String,
    identity: (String, String),
) {
    let (mut sender, mut receiver) = socket.split();

    let channels = get_collab_channels();
    let broadcast_tx = {
        let mut channels_write = channels.write().await;
        channels_write
            .entry(doc_id.clone())
            .or_insert_with(|| broadcast::channel(100).0)
            .clone()
    };

    let mut broadcast_rx = broadcast_tx.subscribe();

    // Only a verified identity reaches this point; there is no guest fallback.
    let (user_id, user_name) = identity;
    let user_id_for_send = user_id.clone();
    let user_color = get_random_color();

    let presence_generation = next_presence_generation();
    {
        let now = Utc::now();
        let mut owners = get_presence_owners().write().await;
        let mut presence = get_presence().write().await;
        register_presence_owner(
            &mut *presence,
            &mut *owners,
            &doc_id,
            &user_id,
            &user_name,
            &user_color,
            now,
            presence_generation,
        );
    }

    let join_msg = CollabMessage {
        msg_type: "join".to_string(),
        doc_id: doc_id.clone(),
        user_id: user_id.clone(),
        user_name: user_name.clone(),
        user_color: user_color.clone(),
        position: None,
        length: None,
        content: None,
        remove_length: None,
        format: None,
        timestamp: Utc::now(),
    };

    if let Err(e) = broadcast_tx.send(join_msg) {
        log::error!("Failed to broadcast join: {}", e);
    }

    // #3012 — the newcomer learns who is already in the room. The join
    // broadcast above only reaches connections that subscribed before it,
    // so the second user never rendered the first user's avatar. Replay the
    // current roster to this connection as join frames (the client's
    // dispatch populates its presence map from them); the user's own row is
    // skipped because the client already knows itself.
    let roster = {
        let presence = get_presence().read().await;
        presence
            .get(&doc_id)
            .map(|users| {
                users
                    .iter()
                    .filter(|member| member.user_id != user_id)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(Vec::new)
    };
    for member in roster {
        let snapshot = CollabMessage {
            msg_type: "join".to_string(),
            doc_id: doc_id.clone(),
            user_id: member.user_id,
            user_name: member.user_name,
            user_color: member.user_color,
            position: member.cursor_position,
            length: None,
            content: None,
            remove_length: None,
            format: None,
            timestamp: Utc::now(),
        };
        if let Ok(text) = serde_json::to_string(&snapshot) {
            if sender.send(Message::Text(text)).await.is_err() {
                break;
            }
        }
    }

    let broadcast_tx_clone = broadcast_tx.clone();
    let user_id_clone = user_id.clone();
    let doc_id_clone = doc_id.clone();
    let user_name_clone = user_name.clone();
    let user_color_clone = user_color.clone();

    let mut receive_task = tokio::spawn(async move {
        while let Some(msg) = receiver.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    if let Ok(mut collab_msg) = serde_json::from_str::<CollabMessage>(&text) {
                        adopt_frame_identity(
                            &mut collab_msg,
                            &doc_id_clone,
                            &user_id_clone,
                            &user_name_clone,
                            &user_color_clone,
                        );

                        // #3012 — a delta that changes the body needs an
                        // editing grant. Without this check a commenter's
                        // edit was re-broadcast and persisted by the owner's
                        // own autosave, which made the REST 403 meaningless.
                        if collab_msg.msg_type == "edit" {
                            let gate_doc = doc_id_clone.clone();
                            let gate_user = user_id_clone.clone();
                            let allowed = tokio::task::spawn_blocking(move || {
                                super::access_gate::may_apply_edit(&gate_doc, &gate_user)
                            })
                            .await
                            .unwrap_or(false);
                            if !allowed {
                                log::warn!(
                                    "docs collab: dropped an edit without edit rights on {doc_id_clone}"
                                );
                                continue;
                            }
                        }

                        // A newer socket for this user owns the room row now;
                        // ignore late frames from the superseded connection
                        // until it closes.
                        let owners = get_presence_owners().read().await;
                        if !owns_presence_generation(
                            &owners,
                            &doc_id_clone,
                            &user_id_clone,
                            presence_generation,
                        ) {
                            log::debug!(
                                "docs collab: ignored stale socket frame for {user_id_clone} on {doc_id_clone}"
                            );
                            continue;
                        }

                        if collab_msg.msg_type == "ping" {
                            let now = Utc::now();
                            let mut presence = get_presence().write().await;
                            touch_presence(
                                &mut *presence,
                                &doc_id_clone,
                                &user_id_clone,
                                now,
                            );
                            continue;
                        }

                        match collab_msg.msg_type.as_str() {
                            "cursor" => {
                                let mut presence = get_presence().write().await;
                                if !apply_cursor_frame(
                                    &mut *presence,
                                    &owners,
                                    &doc_id_clone,
                                    &user_id_clone,
                                    presence_generation,
                                    collab_msg.position,
                                    Utc::now(),
                                ) {
                                    continue;
                                }
                            }
                            "typing_start" => {
                                if let Some(pos) = collab_msg.position {
                                    let mut typing = get_typing().write().await;
                                    if !apply_typing_start_frame(
                                        &mut *typing,
                                        &owners,
                                        &doc_id_clone,
                                        &user_id_clone,
                                        &user_name_clone,
                                        presence_generation,
                                        pos,
                                        Utc::now(),
                                    ) {
                                        continue;
                                    }
                                }
                            }
                            "typing_stop" => {
                                let mut typing = get_typing().write().await;
                                if !apply_typing_stop_frame(
                                    &mut *typing,
                                    &owners,
                                    &doc_id_clone,
                                    &user_id_clone,
                                    presence_generation,
                                ) {
                                    continue;
                                }
                            }
                            "selection" => {
                                if let Some(content) = &collab_msg.content {
                                    if let Ok(sel_data) =
                                        serde_json::from_str::<serde_json::Value>(content)
                                    {
                                        let bounds = match (
                                            sel_data.get("start").and_then(|v| v.as_u64()),
                                            sel_data.get("end").and_then(|v| v.as_u64()),
                                        ) {
                                            (Some(start), Some(end)) => {
                                                Some((start as usize, end as usize))
                                            }
                                            _ => None,
                                        };
                                        let mut selections = get_selections().write().await;
                                        if !apply_selection_frame(
                                            &mut *selections,
                                            &owners,
                                            &doc_id_clone,
                                            &user_id_clone,
                                            &user_name_clone,
                                            &user_color_clone,
                                            presence_generation,
                                            bounds,
                                        ) {
                                            continue;
                                        }
                                    }
                                }
                            }
                            "mention" => {
                                if let Some(content) = &collab_msg.content {
                                    if let Ok(mention_data) =
                                        serde_json::from_str::<serde_json::Value>(content)
                                    {
                                        if let (Some(to_user), Some(message)) = (
                                            mention_data.get("to_user_id").and_then(|v| v.as_str()),
                                            mention_data.get("message").and_then(|v| v.as_str()),
                                        ) {
                                            let mut mentions = get_mentions().write().await;
                                            let user_mentions =
                                                mentions.entry(to_user.to_string()).or_default();
                                            user_mentions.push(MentionNotification {
                                                id: uuid::Uuid::new_v4().to_string(),
                                                doc_id: doc_id_clone.clone(),
                                                from_user_id: user_id_clone.clone(),
                                                from_user_name: user_name_clone.clone(),
                                                to_user_id: to_user.to_string(),
                                                position: collab_msg.position.unwrap_or(0),
                                                message: message.to_string(),
                                                created_at: Utc::now(),
                                                read: false,
                                            });
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }

                        if let Err(e) = broadcast_tx_clone.send(collab_msg) {
                            log::error!("Failed to broadcast message: {}", e);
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

    let doc_id_for_send = doc_id.clone();
    let mut send_task = tokio::spawn(async move {
        loop {
            let first = match broadcast_rx.recv().await {
                Ok(message) => message,
                // #3716 — a socket that fell behind the room buffer used to
                // end this task, which closed the connection without telling
                // the peer that it had missed edits. Keep the socket and hand
                // it an explicit resync instead.
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    let resync = resync_frame(&doc_id_for_send, skipped);
                    let Ok(json) = serde_json::to_string(&resync) else {
                        continue;
                    };
                    if sender.send(Message::Text(json)).await.is_err() {
                        break;
                    }
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            };

            let mut batch = vec![first];
            let (drained, lagged) = drain_ready(&mut broadcast_rx);
            batch.extend(drained);
            batch.retain(|message| message.user_id != user_id_for_send);

            for message in coalesce(batch) {
                let Ok(json) = serde_json::to_string(&message) else {
                    continue;
                };
                if sender.send(Message::Text(json)).await.is_err() {
                    return;
                }
            }

            if let Some(skipped) = lagged {
                let resync = resync_frame(&doc_id_for_send, skipped);
                let Ok(json) = serde_json::to_string(&resync) else {
                    continue;
                };
                if sender.send(Message::Text(json)).await.is_err() {
                    break;
                }
            }
        }
    });

    let doc_id_leave = doc_id.clone();
    let user_id_leave = user_id.clone();

    let leave_msg = CollabMessage {
        msg_type: "leave".to_string(),
        doc_id: doc_id.clone(),
        user_id: user_id.clone(),
        user_name,
        user_color,
        position: None,
        length: None,
        content: None,
        remove_length: None,
        format: None,
        timestamp: Utc::now(),
    };

    tokio::select! {
        _ = &mut receive_task => {}
        _ = &mut send_task => {}
    }

    // #3716 — stop the sibling task and await it, like Sheet and Slides, so
    // neither socket half outlives the connection or races presence teardown.
    receive_task.abort();
    send_task.abort();
    let _ = receive_task.await;
    let _ = send_task.await;

    let released = {
        let mut owners = get_presence_owners().write().await;
        let mut presence = get_presence().write().await;
        release_presence_owner(
            &mut *presence,
            &mut *owners,
            &doc_id_leave,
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
        clear_typing_for(&mut *typing, &doc_id_leave, &user_id_leave);
    }

    {
        let mut selections = get_selections().write().await;
        if let Some(sels) = selections.get_mut(&doc_id_leave) {
            sels.retain(|s| s.user_id != user_id_leave);
        }
    }

    if let Err(e) = broadcast_tx.send(leave_msg) {
        info!("User left (broadcast may have no receivers): {}", e);
    }
}
pub async fn broadcast_doc_change(
    doc_id: &str,
    user_id: &str,
    user_name: &str,
    position: Option<usize>,
    content: Option<&str>,
) {
    let channels = get_collab_channels().read().await;
    if let Some(tx) = channels.get(doc_id) {
        let msg = CollabMessage {
            msg_type: "edit".to_string(),
            doc_id: doc_id.to_string(),
            user_id: user_id.to_string(),
            user_name: user_name.to_string(),
            user_color: get_random_color(),
            position,
            length: None,
            content: content.map(|s| s.to_string()),
            remove_length: None,
            format: None,
            timestamp: Utc::now(),
        };
        if let Err(e) = tx.send(msg) {
            log::warn!("Docs collaboration: failed to broadcast doc change: {e}");
        }
    }
}
pub async fn mark_mention_read(user_id: &str, mention_id: &str) {
    let mut mentions = get_mentions().write().await;
    if let Some(user_mentions) = mentions.get_mut(user_id) {
        for mention in user_mentions.iter_mut() {
            if mention.id == mention_id {
                mention.read = true;
            }
        }
    }
}
pub async fn clear_user_mentions(user_id: &str) {
    let mut mentions = get_mentions().write().await;
    mentions.remove(user_id);
}
pub(super) fn get_random_color() -> String {
    use rand::Rng;
    let colors = [
        "#FF6B6B", "#4ECDC4", "#45B7D1", "#96CEB4", "#FFEAA7", "#DDA0DD", "#98D8C8", "#F7DC6F",
        "#BB8FCE", "#85C1E9", "#F1948A", "#82E0AA", "#F8C471", "#AED6F1", "#D7BDE2",
    ];
    let idx = rand::rng().random_range(0..colors.len());
    colors[idx].to_string()
}
