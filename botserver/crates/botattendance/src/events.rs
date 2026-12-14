//! Live console events.
//!
//! One in-process broadcast bus feeds `/api/attendance/ws`: a queue mutation
//! (join, claim, transfer, reply, resolve) publishes one JSON frame and every
//! connected console receives it. A client that misses the socket falls back to
//! polling the queue endpoint, so the bus never owns queue state.

use serde_json::Value;
use std::sync::OnceLock;
use tokio::sync::broadcast;

/// Frames kept for a slow subscriber before it is told it lagged.
const EVENT_CAPACITY: usize = 256;

static EVENTS: OnceLock<broadcast::Sender<Value>> = OnceLock::new();

fn sender() -> &'static broadcast::Sender<Value> {
    EVENTS.get_or_init(|| {
        let (tx, _rx) = broadcast::channel(EVENT_CAPACITY);
        tx
    })
}

/// Publishes one frame. A bus with no subscriber is not an error.
pub fn publish(event: Value) {
    let tx = sender();
    if let Err(e) = tx.send(event) {
        log::debug!("attendance event dropped (no live console): {e}");
    }
}

/// A receiver for one WebSocket connection.
pub fn subscribe() -> broadcast::Receiver<Value> {
    sender().subscribe()
}

/// Convenience frame: a queue mutation the console must re-read.
pub fn queue_update(session_id: &str) {
    publish(serde_json::json!({
        "type": "queue_update",
        "session_id": session_id,
        "timestamp": chrono::Utc::now().to_rfc3339(),
    }));
}
