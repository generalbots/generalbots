//! Authorization and presence bookkeeping shared by the Slides live socket.

use crate::access::can_join_deck_collab;
use crate::auth::SlidesUser;
use crate::storage::DriveOps;
use crate::types::SlideMessage;
use crate::SlidesState;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{get_presence, get_presence_owners, UserPresence};

static NEXT_PRESENCE_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Returns a process-unique socket generation used to guard presence teardown.
pub(super) fn next_presence_generation() -> u64 {
    NEXT_PRESENCE_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// Registers a slide presence row and records which socket generation owns it.
pub(super) fn register_slides_presence_row(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &mut HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    generation: u64,
) {
    let users = presence.entry(presentation_id.to_string()).or_default();
    users.retain(|member| member.user_id != user_id);
    users.push(UserPresence {
        user_id: user_id.to_string(),
        user_name: user_name.to_string(),
        user_color: user_color.to_string(),
        current_slide: Some(0),
        current_element: None,
        last_active: chrono::Utc::now(),
        status: "active".to_string(),
    });
    owners
        .entry(presentation_id.to_string())
        .or_default()
        .insert(user_id.to_string(), generation);
}

/// Removes the presence row only when this socket still owns it.
pub(super) fn release_slides_presence_row(
    presence: &mut HashMap<String, Vec<UserPresence>>,
    owners: &mut HashMap<String, HashMap<String, u64>>,
    presentation_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    let current = owners
        .get(presentation_id)
        .and_then(|room| room.get(user_id))
        .copied();
    if current != Some(generation) {
        return false;
    }
    let remove_room = if let Some(room) = owners.get_mut(presentation_id) {
        room.remove(user_id);
        room.is_empty()
    } else {
        false
    };
    if remove_room {
        owners.remove(presentation_id);
    }
    let remove_users = if let Some(users) = presence.get_mut(presentation_id) {
        users.retain(|member| member.user_id != user_id);
        users.is_empty()
    } else {
        false
    };
    if remove_users {
        presence.remove(presentation_id);
    }
    true
}

/// The explicit "you missed frames" frame, matching Docs protocol semantics.
pub(super) fn resync_frame(presentation_id: &str, skipped: u64) -> SlideMessage {
    SlideMessage {
        msg_type: "resync".to_string(),
        presentation_id: presentation_id.to_string(),
        user_id: String::new(),
        user_name: String::new(),
        user_color: String::new(),
        slide_index: None,
        element_id: None,
        data: None,
        content: Some(
            serde_json::json!({ "reason": "lagged", "skipped": skipped }).to_string(),
        ),
        timestamp: chrono::Utc::now(),
    }
}

fn forbidden_deck() -> Response {
    (
        StatusCode::FORBIDDEN,
        [
            ("x-auth-error", "forbidden_resource"),
            ("x-auth-reason", "deck_access_denied"),
        ],
        axum::Json(serde_json::json!({
            "error": "deck_access_denied",
            "code": "slides_ws_forbidden",
            "reason": "deck_access_denied",
        })),
    )
        .into_response()
}

pub(super) async fn authorize_slides_ws<D: DriveOps + Send + Sync + 'static>(
    state: &SlidesState<D>,
    presentation_id: &str,
    identity: &(String, String),
) -> Result<(), Response> {
    let user = SlidesUser::verified(identity.0.clone(), identity.1.clone());
    let allowed = match user {
        Some(user) => can_join_deck_collab(state, presentation_id, &user).await,
        None => false,
    };
    if allowed {
        Ok(())
    } else {
        log::warn!("slides ws refused for presentation {presentation_id}: deck_access_denied");
        Err(forbidden_deck())
    }
}

pub(super) async fn register_slides_presence(
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
    generation: u64,
) {
    let mut owners = get_presence_owners().write().await;
    let mut presence = get_presence().write().await;
    register_slides_presence_row(
        &mut *presence,
        &mut *owners,
        presentation_id,
        user_id,
        user_name,
        user_color,
        generation,
    );
}

pub(super) async fn release_slides_presence(
    presentation_id: &str,
    user_id: &str,
    generation: u64,
) -> bool {
    let mut owners = get_presence_owners().write().await;
    let mut presence = get_presence().write().await;
    release_slides_presence_row(
        &mut *presence,
        &mut *owners,
        presentation_id,
        user_id,
        generation,
    )
}

pub(super) async fn mark_slides_presence_active(presentation_id: &str, user_id: &str) {
    let mut presence = get_presence().write().await;
    if let Some(users) = presence.get_mut(presentation_id) {
        for user in users.iter_mut().filter(|u| u.user_id == user_id) {
            user.last_active = chrono::Utc::now();
        }
    }
}

pub(super) async fn clear_slides_typing(presentation_id: &str, user_id: &str) {
    let mut typing = crate::collaboration::get_typing().write().await;
    if let Some(indicators) = typing.get_mut(presentation_id) {
        indicators.retain(|t| t.user_id != user_id);
    }
}

/// Stamps the verified socket identity over any claimed cursor attribution.
pub(super) fn stamp_slide_frame(
    slide_msg: &mut SlideMessage,
    presentation_id: &str,
    user_id: &str,
    user_name: &str,
    user_color: &str,
) {
    slide_msg.user_id = user_id.to_string();
    slide_msg.user_name = user_name.to_string();
    slide_msg.user_color = user_color.to_string();
    slide_msg.presentation_id = presentation_id.to_string();
    slide_msg.timestamp = chrono::Utc::now();
}


#[cfg(test)]
mod tests {
    use super::{
        clear_slides_typing, mark_slides_presence_active, next_presence_generation,
        register_slides_presence, register_slides_presence_row, release_slides_presence_row,
        resync_frame, stamp_slide_frame,
    };
    use crate::collaboration::{get_presence, get_typing, TypingIndicator, UserPresence};
    use crate::types::SlideMessage;
    use chrono::{Duration, Utc};
    use std::collections::HashMap;

    #[test]
    fn slide_cursor_identity_is_stamped_from_the_verified_socket() {
        let mut frame = SlideMessage {
            msg_type: "cursor".into(),
            presentation_id: "forged".into(),
            user_id: "mallory".into(),
            user_name: "Mallory".into(),
            user_color: "#000".into(),
            slide_index: Some(2),
            element_id: Some("e1".into()),
            data: None,
            content: None,
            timestamp: Utc::now(),
        };
        stamp_slide_frame(&mut frame, "deck-1", "u-alice", "Alice", "#FF6B6B");
        assert_eq!(
            (frame.user_id.as_str(), frame.presentation_id.as_str(), frame.element_id.as_deref()),
            ("u-alice", "deck-1", Some("e1"))
        );
    }

    #[test]
    fn stale_slide_socket_teardown_keeps_the_reconnected_presence_row() {
        let mut presence: HashMap<String, Vec<UserPresence>> = HashMap::new();
        let mut owners: HashMap<String, HashMap<String, u64>> = HashMap::new();
        let old_generation = next_presence_generation();
        register_slides_presence_row(
            &mut presence,
            &mut owners,
            "deck-ws-teardown",
            "u1",
            "Alice",
            "#111",
            old_generation,
        );
        let new_generation = next_presence_generation();
        register_slides_presence_row(
            &mut presence,
            &mut owners,
            "deck-ws-teardown",
            "u1",
            "Alice 2",
            "#222",
            new_generation,
        );
        assert!(!release_slides_presence_row(
            &mut presence,
            &mut owners,
            "deck-ws-teardown",
            "u1",
            old_generation
        ));
        let rows = presence.get("deck-ws-teardown").expect("roster");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].user_name, "Alice 2");
        assert!(release_slides_presence_row(
            &mut presence,
            &mut owners,
            "deck-ws-teardown",
            "u1",
            new_generation
        ));
        assert!(presence
            .get("deck-ws-teardown")
            .map_or(true, |rows| rows.is_empty()));
        assert!(owners
            .get("deck-ws-teardown")
            .map_or(true, |room| room.is_empty()));
    }

    #[tokio::test]
    async fn lagged_slide_receiver_emits_docs_compatible_resync_frame() {
        let (tx, mut rx) = tokio::sync::broadcast::channel::<u8>(2);
        for value in 0..8u8 {
            let _ = tx.send(value);
        }
        let skipped = match rx.recv().await {
            Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => skipped,
            _ => panic!("overflowing the room buffer must report lag"),
        };
        let frame = resync_frame("deck-ws-resync", skipped);
        assert_eq!(frame.msg_type, "resync");
        assert_eq!(frame.presentation_id, "deck-ws-resync");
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
    async fn slide_reconnect_dedupes_and_ping_refreshes_presence() {
        let deck = "deck-ws-presence";
        let first_generation = next_presence_generation();
        register_slides_presence(deck, "u1", "Alice", "#111", first_generation).await;
        let second_generation = next_presence_generation();
        register_slides_presence(deck, "u1", "Alice 2", "#222", second_generation).await;
        let stale = Utc::now() - Duration::seconds(120);
        {
            let mut presence = get_presence().write().await;
            let rows = presence.get_mut(deck).expect("roster");
            assert_eq!(rows.len(), 1, "reconnect replaces the row");
            assert_eq!(rows[0].user_name, "Alice 2");
            rows[0].last_active = stale;
        }
        mark_slides_presence_active(deck, "u1").await;
        let refreshed = get_presence().read().await.get(deck).map(|r| r[0].last_active);
        assert!(refreshed.is_some_and(|now| now > stale));
        get_presence().write().await.remove(deck);
    }

    #[tokio::test]
    async fn slide_typing_stop_clears_only_the_sender() {
        let deck = "deck-ws-typing";
        let now = Utc::now();
        get_typing().write().await.insert(
            deck.into(),
            vec![
                TypingIndicator {
                    user_id: "u1".into(),
                    user_name: "Alice".into(),
                    slide_index: 0,
                    element_id: "e1".into(),
                    started_at: now,
                },
                TypingIndicator {
                    user_id: "u2".into(),
                    user_name: "Bob".into(),
                    slide_index: 0,
                    element_id: "e2".into(),
                    started_at: now,
                },
            ],
        );
        clear_slides_typing(deck, "u1").await;
        let rows = get_typing().read().await.get(deck).cloned().unwrap_or_default();
        assert_eq!((rows.len(), rows[0].user_id.as_str()), (1, "u2"));
        get_typing().write().await.remove(deck);
    }
}
