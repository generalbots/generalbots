//! Presence, selection and edit frames on the sheet collaboration socket
//! (#791, #3050, #3208, #3210).
//!
//! Split from `websocket.rs` so the connection loop only frames, and so the
//! per-frame branches — which are the bulk of the protocol — live in one place.
//! The caller has already overwritten the identity fields from the verified
//! socket, so this module never trusts an inbound `user_id`.

use super::{
    get_mentions, get_presence, get_selections, get_typing, sheet_audience, MentionNotification,
    SelectionInfo, TypingIndicator,
};
use crate::state::SheetState;
use crate::types::CollabMessage;
use botsheet_core::formulas::cell_to_a1;
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast;

/// True when `generation` still owns `user_id`'s row in `sheet_id`.
pub(super) fn owns_sheet_generation(
    owners: &HashMap<String, HashMap<String, u64>>,
    sheet_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    owners
        .get(sheet_id)
        .and_then(|room| room.get(user_id))
        .is_some_and(|current| *current == generation)
}

/// Handles one parsed collaboration frame and broadcasts what peers must see.
/// Frames from a socket superseded by a newer reconnect are ignored before
/// any presence, typing, selection or edit state is touched.
pub(super) async fn handle_message(
    state: &Arc<SheetState>,
    mut collab_msg: CollabMessage,
    broadcast_tx: &broadcast::Sender<CollabMessage>,
    owners: &HashMap<String, HashMap<String, u64>>,
    generation: u64,
) -> Option<CollabMessage> {
    let sheet_id = collab_msg.sheet_id.clone();
    let user_id = collab_msg.user_id.clone();
    if !owns_sheet_generation(owners, &sheet_id, &user_id, generation) {
        log::debug!("sheet collab: ignored stale socket frame for {user_id} on {sheet_id}");
        return None;
    }
    let user_name = collab_msg.user_name.clone();
    let user_color = collab_msg.user_color.clone();
    let audience = sheet_audience(&sheet_id);

    // #3050 — the client heartbeat was ignored, so an idle user's `last_active`
    // aged past the 75 s TTL and the roster swept a connected participant.
    if collab_msg.msg_type == "ping" {
        touch_presence(&sheet_id, &user_id).await;
        return None;
    }

    match collab_msg.msg_type.as_str() {
        "cursor" | "cell_select" => {
            let mut presence = get_presence().write().await;
            if let Some(users) = presence.get_mut(&sheet_id) {
                for user in users.iter_mut().filter(|user| user.user_id == user_id) {
                    if let (Some(row), Some(col)) = (collab_msg.row, collab_msg.col) {
                        user.current_cell = cell_to_a1(row, col);
                    }
                    if let Some(worksheet_index) = collab_msg.worksheet_index {
                        user.current_worksheet = Some(worksheet_index);
                    }
                    if collab_msg.worksheet_index.is_none() {
                        collab_msg.worksheet_index = user.current_worksheet;
                    }
                    user.last_active = Utc::now();
                }
            }
            // Always carry the worksheet the cursor belongs to so peers can
            // gate off-tab cursors and follow onto the right tab.
            if collab_msg.worksheet_index.is_none() {
                collab_msg.worksheet_index = Some(0);
            }
            if !audience.cursor {
                return None;
            }
        }
        "typing_start" => {
            if !audience.typing {
                return None;
            }
            if let (Some(row), Some(col), Some(ws_idx)) =
                (collab_msg.row, collab_msg.col, collab_msg.worksheet_index)
            {
                let mut typing = get_typing().write().await;
                let indicators = typing.entry(sheet_id.clone()).or_default();
                indicators.retain(|t| t.user_id != user_id);
                indicators.push(TypingIndicator {
                    user_id: user_id.clone(),
                    user_name: user_name.clone(),
                    cell: cell_to_a1(row, col).unwrap_or_else(|| format!("{row},{col}")),
                    worksheet_index: ws_idx,
                    started_at: Utc::now(),
                });
            }
        }
        "typing_stop" => {
            let mut typing = get_typing().write().await;
            if let Some(indicators) = typing.get_mut(&sheet_id) {
                indicators.retain(|t| t.user_id != user_id);
            }
            if !audience.typing {
                return None;
            }
        }
        "selection" => {
            if !audience.selection {
                return None;
            }
            if let Some(value) = &collab_msg.value {
                if let Ok(sel) = serde_json::from_str::<serde_json::Value>(value) {
                    let mut selections = get_selections().write().await;
                    let sels = selections.entry(sheet_id.clone()).or_default();
                    sels.retain(|s| s.user_id != user_id);
                    if let (Some(sr), Some(sc), Some(er), Some(ec), Some(ws)) = (
                        sel.get("start_row").and_then(|v| v.as_u64()),
                        sel.get("start_col").and_then(|v| v.as_u64()),
                        sel.get("end_row").and_then(|v| v.as_u64()),
                        sel.get("end_col").and_then(|v| v.as_u64()),
                        sel.get("worksheet_index").and_then(|v| v.as_u64()),
                    ) {
                        sels.push(SelectionInfo {
                            user_id: user_id.clone(),
                            user_name: user_name.clone(),
                            user_color: user_color.clone(),
                            start_row: sr as u32,
                            start_col: sc as u32,
                            end_row: er as u32,
                            end_col: ec as u32,
                            worksheet_index: ws as usize,
                        });
                    }
                }
            }
        }
        "mention" => {
            if let Some(value) = &collab_msg.value {
                if let Ok(mention) = serde_json::from_str::<serde_json::Value>(value) {
                    if let (Some(to_user), Some(message), Some(cell)) = (
                        mention.get("to_user_id").and_then(|v| v.as_str()),
                        mention.get("message").and_then(|v| v.as_str()),
                        mention.get("cell").and_then(|v| v.as_str()),
                    ) {
                        let mut mentions = get_mentions().write().await;
                        let user_mentions = mentions.entry(to_user.to_string()).or_default();
                        user_mentions.push(MentionNotification {
                            id: uuid::Uuid::new_v4().to_string(),
                            sheet_id: sheet_id.clone(),
                            from_user_id: user_id.clone(),
                            from_user_name: user_name.clone(),
                            to_user_id: to_user.to_string(),
                            cell: cell.to_string(),
                            message: message.to_string(),
                            created_at: Utc::now(),
                            read: false,
                        });
                    }
                }
            }
        }
        // Server-authoritative edit (#791): stage against the convergent
        // register, record the op and stamp the version the peers advance their
        // cursor to (#3208).
        "edit" | "cell_update" => {
            if let (Some(row), Some(col), Some(content)) =
                (collab_msg.row, collab_msg.col, collab_msg.value.as_ref())
            {
                let frame = super::socket_edit::apply_socket_edit(
                    state,
                    super::socket_edit::SocketEdit {
                        sheet_id: &sheet_id,
                        user_id: &user_id,
                        user_name: &user_name,
                        user_color: &user_color,
                        row,
                        col,
                        worksheet_index: collab_msg.worksheet_index,
                        content,
                        cursor: collab_msg.seq,
                    },
                )
                .await;
                if let Some(frame) = frame {
                    // Targeted frames (validation refusal, stale conflict) go
                    // back to the writer on its private reply queue; the
                    // broadcast sender would drop them as self-authored.
                    if frame.target_user_id.as_deref() == Some(user_id.as_str()) {
                        return Some(frame);
                    }
                    if let Err(e) = broadcast_tx.send(frame) {
                        log::error!("Failed to broadcast sheet edit: {e}");
                    }
                }
                // The stamped frame (or the typed conflict) is the only thing
                // peers may see; the raw inbound edit must not be echoed.
                return None;
            }
        }
        _ => {}
    }

    if let Err(e) = broadcast_tx.send(collab_msg) {
        log::error!("Failed to broadcast message: {e}");
    }
    None
}

async fn touch_presence(sheet_id: &str, user_id: &str) {
    let mut presence = get_presence().write().await;
    if let Some(users) = presence.get_mut(sheet_id) {
        for user in users.iter_mut().filter(|user| user.user_id == user_id) {
            user.last_active = Utc::now();
        }
    }
}
