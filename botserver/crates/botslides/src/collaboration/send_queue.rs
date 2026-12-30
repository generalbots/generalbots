//! Per-socket send policy for Slides collaboration (#3716).
//!
//! The room fan-out is a bounded `broadcast` channel shared by every socket,
//! so a slow reader has three separate outcomes that must stay explicit:
//!
//! * every non-ephemeral frame (an edit, element update, question, presenter
//!   change or membership frame) keeps its order and is never dropped silently;
//! * ephemeral frames (cursor, slide change, typing and selection) of the same
//!   author and kind collapse to the newest value and are counted as dropped;
//! * when the room buffer lags or the bounded per-socket queue overflows, the
//!   queue resets and the peer receives an explicit `resync` frame. Slides has
//!   no op-log replay, so the browser reconciles by fetching the authoritative
//!   deck once (see `SlidesCollabResync.catchUp`).
//!
//! The queue is owned by the socket's send task and released on disconnect;
//! no per-socket state is kept in a process-wide map.

use super::ws_guard::resync_frame;
use crate::types::SlideMessage;
use std::collections::VecDeque;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::TryRecvError;

/// Frame types whose value is only "the latest state of this peer".
const EPHEMERAL_TYPES: [&str; 5] = [
    "cursor",
    "slide_change",
    "typing_start",
    "typing_stop",
    "selection",
];

/// Most frames drained from the room buffer for one socket in one wake. The
/// cap bounds the work a burst can demand from a single slow reader.
pub(super) const MAX_COALESCED: usize = 64;

/// Bounded per-socket outgoing queue capacity. A normal drain batch fits; an
/// acknowledged frame beyond the bound resets the queue and forces a resync.
pub(super) const SEND_QUEUE_CAPACITY: usize = 128;

/// Outcome of offering one frame to the per-socket queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PushOutcome {
    /// Stored as-is.
    Queued,
    /// Replaced an older ephemeral frame of the same author and kind.
    Coalesced,
    /// Dropped because the queue was full and the frame was ephemeral.
    DroppedEphemeral,
    /// Acknowledged data overflowed: the queue was reset for an explicit resync.
    ResetForResync,
}

#[must_use]
pub(super) fn is_ephemeral(msg_type: &str) -> bool {
    EPHEMERAL_TYPES.contains(&msg_type)
}

/// Collapses a burst for one peer.
///
/// Non-ephemeral frames keep their order and are never removed. An ephemeral
/// frame replaces the previous frame of the same author and kind, so only the
/// newest cursor/typing/selection survives.
#[must_use]
pub(super) fn coalesce(messages: Vec<SlideMessage>) -> Vec<SlideMessage> {
    let mut kept: Vec<SlideMessage> = Vec::with_capacity(messages.len());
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

/// Drains what the room buffer already holds for this socket, up to
/// [`MAX_COALESCED`] frames, and reports the highest drop count seen while
/// draining.
#[must_use]
pub(super) fn drain_ready(
    receiver: &mut broadcast::Receiver<SlideMessage>,
) -> (Vec<SlideMessage>, Option<u64>) {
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

struct PendingResync {
    presentation_id: String,
    skipped: u64,
}

/// Bounded outgoing queue for one Slides socket.
///
/// Ephemeral frames are coalesced before they can grow the queue; acknowledged
/// frames are kept in arrival order. If acknowledged data outgrows the bound
/// (or the room receiver lags), queued frames are cleared and one explicit
/// resync is scheduled ahead of any newer frames, so a client reconciles
/// instead of applying a silently incomplete stream.
pub(super) struct SendQueue {
    capacity: usize,
    frames: VecDeque<SlideMessage>,
    pending_resync: Option<PendingResync>,
    dropped_ephemeral: u64,
    dropped_frames: u64,
}

impl SendQueue {
    #[must_use]
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            frames: VecDeque::new(),
            pending_resync: None,
            dropped_ephemeral: 0,
            dropped_frames: 0,
        }
    }

    fn record_resync(&mut self, presentation_id: &str, skipped: u64) {
        if skipped == 0 {
            return;
        }
        match &mut self.pending_resync {
            Some(pending) => {
                pending.presentation_id = presentation_id.to_string();
                pending.skipped = pending.skipped.saturating_add(skipped);
            }
            None => {
                self.pending_resync = Some(PendingResync {
                    presentation_id: presentation_id.to_string(),
                    skipped,
                });
            }
        }
    }

    /// Adds one frame, coalescing ephemerals and resetting on data overflow.
    pub(super) fn push(&mut self, frame: SlideMessage) -> PushOutcome {
        if is_ephemeral(&frame.msg_type) {
            if let Some(index) = self.frames.iter().position(|older| {
                older.msg_type == frame.msg_type && older.user_id == frame.user_id
            }) {
                self.frames.remove(index);
                self.frames.push_back(frame);
                self.dropped_ephemeral += 1;
                return PushOutcome::Coalesced;
            }
            if self.frames.len() >= self.capacity {
                self.dropped_ephemeral += 1;
                return PushOutcome::DroppedEphemeral;
            }
            self.frames.push_back(frame);
            return PushOutcome::Queued;
        }

        if self.frames.len() >= self.capacity {
            let presentation_id = frame.presentation_id.clone();
            let dropped = self.frames.len() as u64 + 1;
            self.frames.clear();
            self.dropped_frames += dropped;
            self.record_resync(&presentation_id, dropped);
            return PushOutcome::ResetForResync;
        }
        self.frames.push_back(frame);
        PushOutcome::Queued
    }

    /// Coalesces a drained batch and offers it to the bounded queue. The
    /// ephemeral frames removed by coalescing are counted as dropped.
    pub(super) fn push_batch(&mut self, messages: Vec<SlideMessage>) {
        let before = messages.len();
        let coalesced = coalesce(messages);
        self.dropped_ephemeral += before.saturating_sub(coalesced.len()) as u64;
        for message in coalesced {
            self.push(message);
        }
    }

    /// Explicit resync after the room receiver lagged: queued frames are stale
    /// or incomplete, so reset the queue and schedule one resync frame first.
    pub(super) fn reset_for_lag(&mut self, presentation_id: &str, skipped: u64) {
        let queued = self.frames.len() as u64;
        self.frames.clear();
        self.dropped_frames += queued;
        self.record_resync(presentation_id, skipped.saturating_add(queued));
    }

    /// Returns the resync frame (if any) followed by the ordered frames.
    pub(super) fn drain_all(&mut self) -> Vec<SlideMessage> {
        let mut out = Vec::new();
        if let Some(pending) = self.pending_resync.take() {
            out.push(resync_frame(&pending.presentation_id, pending.skipped));
        }
        out.extend(self.frames.drain(..));
        out
    }

    /// Releases all buffers when a socket disconnects.
    pub(super) fn close(&mut self) {
        if !self.frames.is_empty() || self.pending_resync.is_some() {
            log::debug!(
                "slides collab: closing socket send queue with {} queued frames, {} dropped ephemeral, {} dropped frames",
                self.frames.len(),
                self.dropped_ephemeral,
                self.dropped_frames
            );
        }
        self.frames.clear();
        self.pending_resync = None;
    }
}

impl Drop for SendQueue {
    fn drop(&mut self) {
        self.frames.clear();
        self.pending_resync = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        coalesce, drain_ready, is_ephemeral, PushOutcome, SendQueue, MAX_COALESCED,
        SEND_QUEUE_CAPACITY,
    };
    use crate::collaboration::ws_guard::resync_frame;
    use crate::types::SlideMessage;
    use chrono::Utc;

    fn frame(msg_type: &str, user_id: &str, content: &str) -> SlideMessage {
        SlideMessage {
            msg_type: msg_type.to_string(),
            presentation_id: "deck-1".to_string(),
            user_id: user_id.to_string(),
            user_name: user_id.to_string(),
            user_color: String::new(),
            slide_index: Some(0),
            element_id: None,
            data: None,
            content: Some(content.to_string()),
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
            frame("slide_change", "a", "1"),
        ];
        assert_eq!(coalesce(messages).len(), 4);
        assert!(is_ephemeral("cursor"));
        assert!(is_ephemeral("selection"));
        assert!(is_ephemeral("typing_start"));
        assert!(is_ephemeral("slide_change"));
        assert!(!is_ephemeral("edit"));
    }

    #[test]
    fn a_resync_names_its_reason_and_skip_count() {
        let message = resync_frame("deck-1", 7);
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
        let mut queue = SendQueue::new(SEND_QUEUE_CAPACITY);
        queue.push_batch(drained);
        queue.reset_for_lag("deck-1", skipped);
        let resync = resync_frame("deck-1", skipped);
        assert_eq!(resync.msg_type, "resync");
        assert!(
            resync.user_id.is_empty(),
            "a resync is addressed to this socket, not filtered as a peer frame"
        );
        queue.push(frame("edit", "a", "latest"));
        let flushed = queue.drain_all();
        assert_eq!(flushed[0].msg_type, "resync");
        assert_eq!(flushed[1].msg_type, "edit");
        assert_eq!(flushed[1].content.as_deref(), Some("latest"));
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

    #[test]
    fn queue_coalesces_ephemerals_and_counts_dropped_values() {
        let mut queue = SendQueue::new(SEND_QUEUE_CAPACITY);
        assert_eq!(queue.push(frame("cursor", "a", "1")), PushOutcome::Queued);
        assert_eq!(
            queue.push(frame("cursor", "a", "2")),
            PushOutcome::Coalesced
        );
        assert_eq!(
            queue.push(frame("cursor", "b", "9")),
            PushOutcome::Queued
        );
        assert_eq!(
            queue.push(frame("selection", "a", "e1")),
            PushOutcome::Queued
        );
        queue.push_batch(vec![
            frame("typing_start", "a", "e1"),
            frame("typing_start", "a", "e2"),
        ]);
        assert_eq!(queue.frames.len(), 4, "one cursor per author plus selection/typing");
        assert_eq!(queue.dropped_ephemeral, 2);
        let frames = queue.drain_all();
        assert_eq!(frames[0].content.as_deref(), Some("2"));
        assert_eq!(frames[1].user_id, "b");
        assert_eq!(frames[3].content.as_deref(), Some("e2"));
    }

    #[test]
    fn bounded_queue_keeps_acknowledged_order_and_resets_on_data_overflow() {
        let mut queue = SendQueue::new(3);
        queue.push(frame("element_updated", "a", "1"));
        queue.push(frame("cursor", "b", "10"));
        queue.push(frame("element_deleted", "a", "2"));
        assert_eq!(queue.frames.len(), 3);
        // A new ephemeral frame is dropped without touching acknowledged data.
        assert_eq!(
            queue.push(frame("typing_start", "c", "e")),
            PushOutcome::DroppedEphemeral
        );
        assert_eq!(queue.dropped_ephemeral, 1);
        assert!(queue.pending_resync.is_none());

        // Acknowledged data beyond the bound resets the queue and asks for resync.
        assert_eq!(
            queue.push(frame("element_added", "a", "3")),
            PushOutcome::ResetForResync
        );
        assert_eq!(queue.frames.len(), 0);
        assert!(queue.pending_resync.is_some());
        assert_eq!(queue.dropped_frames, 4);

        queue.push(frame("element_updated", "a", "4"));
        let flushed = queue.drain_all();
        assert_eq!(flushed.len(), 2);
        assert_eq!(flushed[0].msg_type, "resync");
        assert_eq!(flushed[1].content.as_deref(), Some("4"));
    }

    #[test]
    fn acknowledged_frames_keep_their_order_across_ephemeral_coalescing() {
        let mut queue = SendQueue::new(SEND_QUEUE_CAPACITY);
        queue.push_batch(vec![
            frame("element_updated", "a", "edit-1"),
            frame("cursor", "b", "c1"),
            frame("element_added", "a", "edit-2"),
            frame("cursor", "b", "c2"),
            frame("remote_nav", "a", "edit-3"),
            frame("selection", "b", "sel"),
        ]);
        let flushed = queue.drain_all();
        let data: Vec<&str> = flushed
            .iter()
            .filter(|msg| !is_ephemeral(&msg.msg_type))
            .filter_map(|msg| msg.content.as_deref())
            .collect();
        assert_eq!(data, vec!["edit-1", "edit-2", "edit-3"]);
        assert_eq!(queue.dropped_ephemeral, 1, "old cursor b was coalesced");
    }

    #[test]
    fn slow_reader_lag_resets_queue_and_schedules_resync_first() {
        let (tx, mut rx) = tokio::sync::broadcast::channel(3);
        for index in 0..9 {
            let _ = tx.send(frame("element_updated", "a", &index.to_string()));
        }
        let (drained, skipped) = drain_ready(&mut rx);
        let skipped = skipped.unwrap_or(0);
        assert!(skipped > 0);
        let mut queue = SendQueue::new(SEND_QUEUE_CAPACITY);
        queue.push(frame("element_updated", "a", "stale-queued"));
        queue.reset_for_lag("deck-1", skipped);
        assert_eq!(queue.frames.len(), 0, "lag resets stale queued frames");
        assert!(queue.pending_resync.is_some());
        queue.push_batch(drained);
        queue.push(frame("element_updated", "a", "fresh"));
        let flushed = queue.drain_all();
        assert_eq!(flushed[0].msg_type, "resync");
        let content = flushed[0].content.clone().unwrap_or_default();
        let total_skipped = skipped + 1;
        assert!(
            content.contains(&format!("\"skipped\":{total_skipped}")),
            "{content}"
        );
        assert_eq!(flushed.last().and_then(|m| m.content.as_deref()), Some("fresh"));
    }

    #[test]
    fn disconnect_releases_per_socket_queue_buffers() {
        let mut queue = SendQueue::new(4);
        queue.push(frame("cursor", "a", "1"));
        queue.push(frame("element_updated", "a", "2"));
        queue.push(frame("cursor", "b", "3"));
        queue.reset_for_lag("deck-1", 2);
        queue.push(frame("cursor", "a", "4"));
        assert!(!queue.frames.is_empty() && queue.pending_resync.is_some());
        queue.close();
        assert_eq!(queue.frames.len(), 0, "queued frames released on disconnect");
        assert!(queue.pending_resync.is_none(), "pending resync released on disconnect");
        // A new socket starts with independent bounded state.
        let fresh = SendQueue::new(2);
        assert_eq!((fresh.frames.len(), fresh.dropped_ephemeral), (0, 0));
        drop(queue);
        drop(fresh);
    }
}
