//! Unread arithmetic for meet rooms and threads (#3150).
//!
//! Unread is derived from the per-user read marker: a message counts when it
//! was written by someone else after the marker. Keeping the rule in one pure
//! place lets the channel badge, the thread badge and the tests agree, instead
//! of each query inventing its own "is it new" question.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::conversation_types::MessageResponse;

/// Whether one message is unread for `viewer`.
///
/// A tombstone is never unread, a message the viewer wrote is never unread, and
/// with no marker yet every message from someone else is unread.
pub fn is_unread(
    viewer_id: Uuid,
    sender_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    is_deleted: bool,
    marker: Option<DateTime<Utc>>,
) -> bool {
    if is_deleted || sender_id == Some(viewer_id) {
        return false;
    }
    marker.map_or(true, |marker| created_at > marker)
}

/// Unread replies under one thread root.
///
/// The root itself is not counted here (it belongs to the channel view); only
/// replies from other people written after the marker raise the thread badge.
pub fn count_thread_unread(
    messages: &[MessageResponse],
    root_id: Uuid,
    viewer_id: Uuid,
    marker: Option<DateTime<Utc>>,
) -> u32 {
    let count = messages
        .iter()
        .filter(|message| message.thread_root_id == Some(root_id))
        .filter(|message| {
            is_unread(
                viewer_id,
                Some(message.sender_id),
                message.created_at,
                message.is_deleted,
                marker,
            )
        })
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Unread messages of a whole room (roots and replies), for callers that
/// already hold a bounded window of messages.
pub fn count_unread(
    messages: &[MessageResponse],
    viewer_id: Uuid,
    marker: Option<DateTime<Utc>>,
) -> u32 {
    let count = messages
        .iter()
        .filter(|message| {
            is_unread(
                viewer_id,
                Some(message.sender_id),
                message.created_at,
                message.is_deleted,
                marker,
            )
        })
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::{count_thread_unread, count_unread, is_unread};
    use crate::conversation_types::MessageResponse;
    use chrono::{Duration, Utc};
    use uuid::Uuid;

    fn message(root: Option<Uuid>, sender: Uuid, minutes_ago: i64) -> MessageResponse {
        MessageResponse {
            channel_id: None,
            sender_kind: "user".to_string(),
            sender_badge: None,
            id: Uuid::new_v4(),
            conversation_id: Uuid::new_v4(),
            sender_id: sender,
            sender_name: "tester".to_string(),
            content: "body".to_string(),
            message_type: "text".to_string(),
            reply_to: None,
            thread_root_id: root,
            attachments: Vec::new(),
            mentions: Vec::new(),
            reactions: Vec::new(),
            reaction_summary: Vec::new(),
            reply_count: 0,
            is_pinned: false,
            is_edited: false,
            is_deleted: false,
            created_at: Utc::now() - Duration::minutes(minutes_ago),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn own_messages_and_tombstones_are_never_unread() {
        let me = Uuid::new_v4();
        let other = Uuid::new_v4();
        let now = Utc::now();
        assert!(!is_unread(me, Some(me), now, false, None));
        assert!(!is_unread(me, Some(other), now, true, None));
        assert!(is_unread(me, Some(other), now, false, None));
    }

    #[test]
    fn a_thread_reply_raises_the_root_unread_state() {
        let root = Uuid::new_v4();
        let me = Uuid::new_v4();
        let ana = Uuid::new_v4();
        let marker = Utc::now() - Duration::minutes(10);
        let messages = vec![
            message(None, ana, 30),
            message(Some(root), ana, 5),
            message(Some(root), me, 4),
        ];
        assert_eq!(count_thread_unread(&messages, root, me, Some(marker)), 1);
        assert_eq!(count_unread(&messages, me, Some(marker)), 1);
    }

    #[test]
    fn two_devices_derive_the_same_unread_from_the_stored_marker() {
        // One room, three messages from Ana. The marker lives in the database,
        // so a second browser opening the same account reads the same count.
        let me = Uuid::new_v4();
        let ana = Uuid::new_v4();
        let messages = vec![
            message(None, ana, 40),
            message(None, ana, 30),
            message(None, me, 20),
            message(None, ana, 10),
        ];
        let marker = Some(Utc::now() - Duration::minutes(35));
        let laptop = count_unread(&messages, me, marker);
        let phone = count_unread(&messages, me, marker);
        assert_eq!(laptop, 2);
        assert_eq!(laptop, phone);
        // One device marks read up to now; both devices now report zero, and
        // the count never falls below zero for an older marker replay.
        let read_marker = Some(Utc::now());
        assert_eq!(count_unread(&messages, me, read_marker), 0);
        assert_eq!(
            count_unread(&messages, me, Some(Utc::now() - Duration::minutes(50))),
            3
        );
    }
}
