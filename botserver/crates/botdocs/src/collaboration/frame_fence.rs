//! Generation fence for Docs socket frames.
//!
//! A reconnect registers a newer `presence_generation` for the same user in the
//! room. Late frames from the superseded socket must not mutate metadata or be
//! broadcast after that handoff.

use super::{SelectionInfo, TypingIndicator, UserPresence};
use std::collections::HashMap;

/// True when `generation` still owns `user_id`'s row in `doc_id`.
pub(super) fn owns_presence_generation(
    owners: &HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    owners
        .get(doc_id)
        .and_then(|room| room.get(user_id))
        .is_some_and(|current| *current == generation)
}

/// Updates the user's cursor only while this socket still owns the room row.
pub(super) fn apply_cursor_frame(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    generation: u64,
    position: Option<usize>,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if !owns_presence_generation(owners, doc_id, user_id, generation) {
        return false;
    }
    if let Some(users) = presence.get_mut(doc_id) {
        for user in users.iter_mut().filter(|user| user.user_id == user_id) {
            user.cursor_position = position;
            user.last_active = now;
        }
    }
    true
}

/// Adds or refreshes the user's typing indicator only while still owning it.
pub(super) fn apply_typing_start_frame(
    typing: &mut HashMap<String, Vec<TypingIndicator>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    user_name: &str,
    generation: u64,
    position: usize,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if !owns_presence_generation(owners, doc_id, user_id, generation) {
        return false;
    }
    let indicators = typing.entry(doc_id.to_string()).or_default();
    indicators.retain(|indicator| indicator.user_id != user_id);
    indicators.push(TypingIndicator {
        user_id: user_id.to_string(),
        user_name: user_name.to_string(),
        position,
        started_at: now,
    });
    true
}

/// Clears the user's typing indicator only while this socket still owns it.
pub(super) fn apply_typing_stop_frame(
    typing: &mut HashMap<String, Vec<TypingIndicator>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    if !owns_presence_generation(owners, doc_id, user_id, generation) {
        return false;
    }
    if let Some(indicators) = typing.get_mut(doc_id) {
        indicators.retain(|indicator| indicator.user_id != user_id);
    }
    true
}

/// Replaces the user's selection only while this socket still owns the row.
pub(super) fn apply_selection_frame(
    selections: &mut HashMap<String, Vec<SelectionInfo>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    doc_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    generation: u64,
    bounds: Option<(usize, usize)>,
) -> bool {
    if !owns_presence_generation(owners, doc_id, user_id, generation) {
        return false;
    }
    let rows = selections.entry(doc_id.to_string()).or_default();
    rows.retain(|selection| selection.user_id != user_id);
    if let Some((start_position, end_position)) = bounds {
        rows.push(SelectionInfo {
            user_id: user_id.to_string(),
            user_name: user_name.to_string(),
            user_color: user_color.to_string(),
            start_position,
            end_position,
        });
    }
    true
}
