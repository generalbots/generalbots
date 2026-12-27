//! Per-socket send policy for Docs collaboration (#3716).
//!
//! The room fan-out is a bounded `broadcast` channel shared by every socket.
//! A slow socket therefore has three distinct outcomes and they used to be
//! conflated: the send task ended on `Lagged`, which closed the connection and
//! told the browser nothing about the edits it had missed. This module keeps
//! that decision explicit:
//!
//! * every non-ephemeral frame (an edit, a join, a leave) is written in order;
//! * ephemeral frames (cursor, typing, selection) of the same author and kind
//!   collapse to the newest one, so a burst cannot fill a reader's socket with
//!   values that are already stale;
//! * when the socket really fell behind the room buffer, the peer receives a
//!   `resync` frame naming how many frames were skipped, and the connection
//!   stays open. The client's own queue keeps its unsent changes; the server
//!   never pretends a skipped edit was delivered.

use super::*;
use tokio::sync::broadcast::error::TryRecvError;

/// Frame types whose value is only "the latest state of this peer".
const EPHEMERAL_TYPES: [&str; 4] = ["cursor", "typing_start", "typing_stop", "selection"];

/// Most frames drained from the room buffer for one socket in one wake. The
/// cap bounds the work a burst can demand from a single slow reader.
pub(super) const MAX_COALESCED: usize = 64;

#[must_use]
pub(super) fn is_ephemeral(msg_type: &str) -> bool {
    EPHEMERAL_TYPES.contains(&msg_type)
}

/// Collapses a burst for one peer.
///
/// Non-ephemeral frames keep their order and are never removed. An ephemeral
/// frame replaces the previous frame of the same author and kind in place, so
/// only the newest cursor/typing/selection survives.
#[must_use]
pub(super) fn coalesce(messages: Vec<CollabMessage>) -> Vec<CollabMessage> {
    let mut kept: Vec<CollabMessage> = Vec::with_capacity(messages.len());
    for message in messages {
        if is_ephemeral(&message.msg_type) {
            if let Some(index) = kept.iter().position(|older| {
                older.msg_type == message.msg_type && older.user_id == message.user_id
            }) {
                kept.remove(index);
            }
        }
        kept.push(message);
    }
    kept
}

/// The explicit "you missed frames" frame. `skipped` is how many room frames
/// this socket's receiver dropped, so the client can report a resync rather
/// than silently diverge.
#[must_use]
pub(super) fn resync_frame(doc_id: &str, skipped: u64) -> CollabMessage {
    CollabMessage {
        msg_type: "resync".to_string(),
        doc_id: doc_id.to_string(),
        user_id: String::new(),
        user_name: String::new(),
        user_color: String::new(),
        position: None,
        length: None,
        content: Some(
            serde_json::json!({ "reason": "lagged", "skipped": skipped }).to_string(),
        ),
        remove_length: None,
        format: None,
        timestamp: Utc::now(),
    }
}

/// Drains what the room buffer already holds for this socket, up to
/// [`MAX_COALESCED`] frames, and reports the highest drop count seen while
/// draining. The caller sends the drained frames through [`coalesce`].
#[must_use]
pub(super) fn drain_ready(
    receiver: &mut broadcast::Receiver<CollabMessage>,
) -> (Vec<CollabMessage>, Option<u64>) {
    let mut drained = Vec::new();
    let mut skipped: Option<u64> = None;
    while drained.len() < MAX_COALESCED {
        match receiver.try_recv() {
            Ok(message) => drained.push(message),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Closed) => break,
            Err(TryRecvError::Lagged(dropped)) => {
                skipped = Some(skipped.map_or(dropped, |seen| seen.max(dropped)));
            }
        }
    }
    (drained, skipped)
}

#[cfg(test)]
mod tests {
    use super::{coalesce, drain_ready, is_ephemeral, resync_frame, MAX_COALESCED};
    use crate::types::CollabMessage;
    use chrono::Utc;

    fn frame(msg_type: &str, user_id: &str, content: &str) -> CollabMessage {
        CollabMessage {
            msg_type: msg_type.to_string(),
            doc_id: "doc-1".to_string(),
            user_id: user_id.to_string(),
            user_name: user_id.to_string(),
            user_color: String::new(),
            position: Some(content.len()),
            length: None,
            content: Some(content.to_string()),
            remove_length: None,
            format: None,
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn edits_and_membership_are_never_dropped() {
        let messages = vec![
            frame("edit", "a", "1"),
            frame("join", "b", ""),
            frame("edit", "c", "2"),
            frame("leave", "d", ""),
        ];
        let kept = coalesce(messages);
        assert_eq!(kept.len(), 4);
        assert_eq!(kept[2].content.as_deref(), Some("2"));
    }

    #[test]
    fn a_cursor_burst_keeps_only_the_newest_value_per_author() {
        let messages = vec![
            frame("cursor", "a", "10"),
            frame("cursor", "a", "11"),
            frame("cursor", "b", "20"),
            frame("cursor", "a", "12"),
        ];
        let kept = coalesce(messages);
        assert_eq!(kept.len(), 2, "one cursor per author");
        assert_eq!(kept[0].user_id, "b");
        assert_eq!(kept[1].content.as_deref(), Some("12"));
    }

    #[test]
    fn ephemeral_kinds_do_not_replace_each_other() {
        let messages = vec![
            frame("typing_start", "a", "3"),
            frame("selection", "a", "sel"),
            frame("typing_stop", "a", ""),
        ];
        assert_eq!(coalesce(messages).len(), 3);
        assert!(is_ephemeral("cursor"));
        assert!(!is_ephemeral("edit"));
    }

    #[test]
    fn a_resync_names_its_reason_and_skip_count() {
        let message = resync_frame("doc-1", 7);
        assert_eq!(message.msg_type, "resync");
        let content = message.content.unwrap_or_default();
        assert!(content.contains("\"skipped\":7"), "{content}");
        assert!(content.contains("\"reason\":\"lagged\""));
    }

    #[test]
    fn a_lagged_socket_gets_an_explicit_resync_and_keeps_edits() {
        let (tx, mut rx) = tokio::sync::broadcast::channel(4);
        for index in 0..12 {
            if tx.send(frame("edit", "a", &index.to_string())).is_err() {
                break;
            }
        }
        let (drained, skipped) = drain_ready(&mut rx);
        let skipped = skipped.unwrap_or(0);
        assert!(skipped > 0, "overflowing the room buffer reports skipped frames");
        let resync = resync_frame("doc-1", skipped);
        assert_eq!(resync.msg_type, "resync");
        assert!(
            resync.user_id.is_empty(),
            "a resync is addressed to this socket, not filtered as a peer frame"
        );
        let kept = coalesce(vec![resync, frame("edit", "a", "latest")]);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].msg_type, "resync");
        assert_eq!(kept[1].msg_type, "edit");
        assert!(
            !drained.is_empty() && drained.len() <= MAX_COALESCED,
            "the frame budget bounds what one wake drains"
        );
    }

    #[test]
    fn draining_stops_at_the_budget_and_reports_no_drop_when_current() {
        let (tx, mut rx) = tokio::sync::broadcast::channel(MAX_COALESCED + 8);
        for index in 0..MAX_COALESCED + 4 {
            if tx.send(frame("edit", "a", &index.to_string())).is_err() {
                break;
            }
        }
        let (drained, skipped) = drain_ready(&mut rx);
        assert_eq!(drained.len(), MAX_COALESCED);
        assert_eq!(skipped, None, "a current receiver dropped nothing");
        assert!(drain_ready(&mut rx).0.len() >= 4);
    }
}
