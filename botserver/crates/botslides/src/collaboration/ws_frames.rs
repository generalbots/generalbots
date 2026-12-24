//! Generation fence for Slides socket frames.
//!
//! Once a reconnect registers a newer generation for the same user in the
//! deck room, late cursor/typing/selection frames from the superseded socket
//! must be ignored instead of mutating metadata for the new connection.

use super::{SelectionInfo, TypingIndicator, UserPresence};
use std::collections::HashMap;

/// True when `generation` still owns `user_id`'s row in `presentation_id`.
pub(super) fn owns_slides_generation(
    owners: &HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    owners
        .get(presentation_id)
        .and_then(|room| room.get(user_id))
        .is_some_and(|current| *current == generation)
}

/// Updates the user's slide/element position only while it owns the room row.
pub(super) fn apply_slide_cursor_frame(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    generation: u64,
    slide_index: Option<usize>,
    element_id: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if !owns_slides_generation(owners, presentation_id, user_id, generation) {
        return false;
    }
    if let Some(users) = presence.get_mut(presentation_id) {
        for user in users.iter_mut().filter(|user| user.user_id == user_id) {
            user.current_slide = slide_index;
            user.current_element = element_id.map(str::to_string);
            user.last_active = now;
        }
    }
    true
}

/// Adds or refreshes the user's typing indicator only while still owning it.
pub(super) fn apply_slide_typing_start_frame(
    typing: &mut HashMap<String, Vec<TypingIndicator>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    generation: u64,
    slide_index: usize,
    element_id: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    if !owns_slides_generation(owners, presentation_id, user_id, generation) {
        return false;
    }
    let indicators = typing.entry(presentation_id.to_string()).or_default();
    indicators.retain(|indicator| indicator.user_id != user_id);
    indicators.push(TypingIndicator {
        user_id: user_id.to_string(),
        user_name: user_name.to_string(),
        slide_index,
        element_id: element_id.to_string(),
        started_at: now,
    });
    true
}

/// Clears the user's typing indicator only while this socket still owns it.
pub(super) fn apply_slide_typing_stop_frame(
    typing: &mut HashMap<String, Vec<TypingIndicator>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    if !owns_slides_generation(owners, presentation_id, user_id, generation) {
        return false;
    }
    if let Some(indicators) = typing.get_mut(presentation_id) {
        indicators.retain(|indicator| indicator.user_id != user_id);
    }
    true
}

/// Replaces the user's selection only while this socket still owns the row.
pub(super) fn apply_slide_selection_frame(
    selections: &mut HashMap<String, Vec<SelectionInfo>>,
    owners: &HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    generation: u64,
    selection: Option<(usize, Vec<String>)>,
) -> bool {
    if !owns_slides_generation(owners, presentation_id, user_id, generation) {
        return false;
    }
    let rows = selections.entry(presentation_id.to_string()).or_default();
    rows.retain(|row| row.user_id != user_id);
    if let Some((slide_index, element_ids)) = selection {
        rows.push(SelectionInfo {
            user_id: user_id.to_string(),
            user_name: user_name.to_string(),
            user_color: user_color.to_string(),
            slide_index,
            element_ids,
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{
        apply_slide_cursor_frame, apply_slide_selection_frame, apply_slide_typing_start_frame,
        apply_slide_typing_stop_frame, owns_slides_generation,
    };
    use crate::collaboration::ws_guard::register_slides_presence_row;
    use crate::collaboration::{SelectionInfo, TypingIndicator, UserPresence};
    use chrono::Utc;
    use std::collections::HashMap;

    #[test]
    fn stale_slide_socket_frames_are_ignored_after_reconnect() {
        let mut presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
        let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
        let mut typing: HashMap<String, Vec<TypingIndicator>> = HashMap::new();
        let mut selections: HashMap<String, Vec<SelectionInfo>> = HashMap::new();
        let old_generation = crate::collaboration::ws_guard::next_presence_generation();
        register_slides_presence_row(
            &mut presence,
            &mut owners,
            "deck-fence",
            "u1",
            "Alice",
            "#111",
            old_generation,
        );
        let new_generation = crate::collaboration::ws_guard::next_presence_generation();
        register_slides_presence_row(
            &mut presence,
            &mut owners,
            "deck-fence",
            "u1",
            "Alice 2",
            "#222",
            new_generation,
        );

        assert!(!owns_slides_generation(
            &owners,
            "deck-fence",
            "u1",
            old_generation
        ));
        assert!(owns_slides_generation(
            &owners,
            "deck-fence",
            "u1",
            new_generation
        ));
        assert!(!apply_slide_cursor_frame(
            &mut presence,
            &owners,
            "deck-fence",
            "u1",
            old_generation,
            Some(4),
            Some("e-old"),
            Utc::now()
        ));
        assert!(!apply_slide_typing_start_frame(
            &mut typing,
            &owners,
            "deck-fence",
            "u1",
            "Alice",
            old_generation,
            4,
            "e-old",
            Utc::now()
        ));
        assert!(!apply_slide_selection_frame(
            &mut selections,
            &owners,
            "deck-fence",
            "u1",
            "Alice",
            "#111",
            old_generation,
            Some((4, vec!["e-old".to_string()]))
        ));
        let rows = presence.get("deck-fence").expect("roster");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].user_name, "Alice 2");
        assert_eq!(rows[0].current_slide, Some(0));
        assert_eq!(rows[0].current_element, None);
        assert!(typing.get("deck-fence").map_or(true, Vec::is_empty));
        assert!(selections.get("deck-fence").map_or(true, Vec::is_empty));

        assert!(apply_slide_cursor_frame(
            &mut presence,
            &owners,
            "deck-fence",
            "u1",
            new_generation,
            Some(2),
            Some("e-new"),
            Utc::now()
        ));
        assert!(apply_slide_typing_start_frame(
            &mut typing,
            &owners,
            "deck-fence",
            "u1",
            "Alice 2",
            new_generation,
            2,
            "e-new",
            Utc::now()
        ));
        assert!(apply_slide_selection_frame(
            &mut selections,
            &owners,
            "deck-fence",
            "u1",
            "Alice 2",
            "#222",
            new_generation,
            Some((2, vec!["e-new".to_string()]))
        ));
        assert_eq!(presence["deck-fence"][0].current_slide, Some(2));
        assert_eq!(presence["deck-fence"][0].current_element.as_deref(), Some("e-new"));
        assert_eq!(typing["deck-fence"].len(), 1);
        assert_eq!(selections["deck-fence"].len(), 1);

        assert!(!apply_slide_typing_stop_frame(
            &mut typing,
            &owners,
            "deck-fence",
            "u1",
            old_generation
        ));
        assert_eq!(typing["deck-fence"].len(), 1);
        assert!(apply_slide_typing_stop_frame(
            &mut typing,
            &owners,
            "deck-fence",
            "u1",
            new_generation
        ));
        assert!(typing["deck-fence"].is_empty());
    }
}
