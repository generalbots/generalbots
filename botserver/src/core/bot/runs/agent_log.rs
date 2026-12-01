//! Durable frames for named agents and group rooms (#3089).
//!
//! The roster and every room live in the existing append-only run log
//! (`run_events`) as `CUSTOM` frames on their own canonical thread, so a
//! restart replays exactly the same roster and the same transcript without a
//! new table. Sequence numbers stay dense per thread (`store::last_seq` + 1)
//! and `event_id` is derived from (thread, seq, name), which makes a replayed
//! frame a duplicate the existing unique constraint drops.
//!
//! The frames are product frames (`gb.*`), so a standard AG-UI client ignores
//! them instead of failing to parse the stream. A frame that cannot be read is
//! skipped and logged: the fold never fails the whole roster or room.

use diesel::prelude::*;
use serde_json::{Map, Value};
use uuid::Uuid;

use botevents::{Envelope, EventSource, EventType};

use super::rooms::{self, GroupRoom, RoomTurn};
use super::roster::{self, NamedAgent};
use super::store;

/// Frame name of every roster change.
pub const ROSTER_FRAME: &str = "gb.agent_roster";
/// Frame name of every room change.
pub const ROOM_FRAME: &str = "gb.agent_room";
/// Creates or updates one agent.
pub const ACTION_UPSERT: &str = "upsert";
/// Deletes one agent.
pub const ACTION_DELETE: &str = "delete";
/// Opens a room with its members.
pub const ACTION_OPEN: &str = "open";
/// Appends one turn.
pub const ACTION_TURN: &str = "turn";
/// Adds (or re-activates) one member.
pub const ACTION_MEMBER: &str = "member";
/// Removes one member, keeping its history.
pub const ACTION_PURGE: &str = "purge";
/// Stops scheduling agents and waits for the human.
pub const ACTION_ESCALATED: &str = "escalated";
/// Ends the room, keeping its history.
pub const ACTION_CLOSED: &str = "closed";

/// Builds one `CUSTOM` envelope. `run_id` repeats the thread id: a roster or
/// room frame belongs to its own thread, never to a chat run.
#[must_use]
pub fn envelope(thread_id: &str, name: &str, payload: Value, seq: u64) -> Envelope {
    Envelope {
        v: botevents::envelope::ENVELOPE_VERSION,
        event_type: EventType::Custom,
        thread_id: thread_id.to_string(),
        run_id: thread_id.to_string(),
        parent_run_id: None,
        seq,
        event_id: format!("{thread_id}:{seq}:{name}"),
        ts: chrono::Utc::now(),
        source: EventSource::System,
        data: serde_json::json!({ "name": name, "payload": payload }),
    }
}

/// The `payload` object of one frame, or JSON null when it carries none.
#[must_use]
pub fn payload_of(frame: &Envelope) -> Value {
    frame.data.get("payload").cloned().unwrap_or(Value::Null)
}

/// Appends one frame to the durable log and returns the sequence it took. The
/// in-process sequencer is told about it so the next emitted event of the same
/// thread cannot reuse the number (#1701 durability).
pub fn append_frame(
    conn: &mut PgConnection,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    thread_id: &str,
    name: &str,
    payload: Value,
) -> Result<u64, String> {
    let seq = store::last_seq(conn, bot_id, thread_id)?.saturating_add(1);
    let envelope = envelope(thread_id, name, payload, seq);
    store::append(conn, &envelope, bot_id, user_id, None)?;
    crate::core::bot::pipeline::event_sink::observe_persisted_seq(thread_id, seq);
    Ok(seq)
}

/// Every frame of one thread, ordered by sequence.
pub fn load_frames(
    conn: &mut PgConnection,
    bot_id: Uuid,
    thread_id: &str,
) -> Result<Vec<Envelope>, String> {
    store::load_thread(conn, bot_id, thread_id, 0)
}

/// Records one roster change.
pub fn persist_agent(
    conn: &mut PgConnection,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    action: &str,
    agent: &NamedAgent,
) -> Result<u64, String> {
    let payload = serde_json::json!({
        "action": action,
        "agent": agent,
        "agent_id": agent.id,
    });
    append_frame(
        conn,
        bot_id,
        user_id,
        &roster::roster_thread(bot_id),
        ROSTER_FRAME,
        payload,
    )
}

/// Records one room change. `action` picks the fold step, `extra` carries the
/// step payload.
pub fn persist_room(
    conn: &mut PgConnection,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    room: &GroupRoom,
    action: &str,
    extra: Value,
) -> Result<u64, String> {
    let mut payload = match extra.as_object() {
        Some(map) => map.clone(),
        None => Map::new(),
    };
    payload.insert("action".to_string(), Value::String(action.to_string()));
    payload.insert("room_id".to_string(), Value::String(room.id.clone()));
    append_frame(
        conn,
        bot_id,
        user_id,
        &room.thread_id,
        ROOM_FRAME,
        Value::Object(payload),
    )
}

/// Records the opening of a room, members included.
pub fn persist_room_open(
    conn: &mut PgConnection,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    room: &GroupRoom,
) -> Result<u64, String> {
    persist_room(
        conn,
        bot_id,
        user_id,
        room,
        ACTION_OPEN,
        serde_json::json!({ "room": room }),
    )
}

/// Records one attributed turn.
pub fn persist_turn(
    conn: &mut PgConnection,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    room: &GroupRoom,
    turn: &RoomTurn,
) -> Result<u64, String> {
    persist_room(
        conn,
        bot_id,
        user_id,
        room,
        ACTION_TURN,
        serde_json::json!({ "turn": turn }),
    )
}

/// Records that one agent left the room membership.
pub fn persist_purge(
    conn: &mut PgConnection,
    bot_id: Uuid,
    user_id: Option<Uuid>,
    room: &GroupRoom,
    agent_id: &str,
) -> Result<u64, String> {
    persist_room(
        conn,
        bot_id,
        user_id,
        room,
        ACTION_PURGE,
        serde_json::json!({ "agent_id": agent_id }),
    )
}

/// Folds roster frames back into a roster, ordered by handle. Frames are
/// applied in sequence order; a delete of an unknown id is a no-op, which
/// keeps the fold idempotent.
#[must_use]
pub fn fold_roster(frames: &[Envelope]) -> Vec<NamedAgent> {
    let mut agents: Vec<NamedAgent> = Vec::new();
    for frame in frames {
        if frame.custom_name() != Some(ROSTER_FRAME) {
            continue;
        }
        let payload = payload_of(frame);
        let action = payload
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_else(Default::default);
        match action {
            ACTION_UPSERT => {
                let stored = payload.get("agent").cloned().unwrap_or(Value::Null);
                match serde_json::from_value::<NamedAgent>(stored) {
                    Ok(agent) => match agents.iter().position(|entry| entry.id == agent.id) {
                        Some(index) => agents[index] = agent,
                        None => agents.push(agent),
                    },
                    Err(error) => log::warn!("roster frame skipped: {error}"),
                }
            }
            ACTION_DELETE => {
                if let Some(agent_id) = payload.get("agent_id").and_then(Value::as_str) {
                    agents.retain(|agent| agent.id != agent_id);
                }
            }
            _ => {}
        }
    }
    agents.sort_by(|left, right| left.normalized_name().cmp(&right.normalized_name()));
    agents
}

/// Folds the frames of one room back into the room, transcript included, so a
/// reload shows the same conversation with the same attribution.
#[must_use]
pub fn fold_room(room_id: &str, frames: &[Envelope]) -> Option<GroupRoom> {
    let mut room: Option<GroupRoom> = None;
    for frame in frames {
        if frame.custom_name() != Some(ROOM_FRAME) {
            continue;
        }
        let payload = payload_of(frame);
        if payload.get("room_id").and_then(Value::as_str) != Some(room_id) {
            continue;
        }
        let action = payload
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_else(Default::default);
        match action {
            ACTION_OPEN => {
                let opened = payload.get("room").cloned().unwrap_or(Value::Null);
                match serde_json::from_value::<GroupRoom>(opened) {
                    Ok(opened) => room = Some(opened),
                    Err(error) => log::warn!("room frame skipped: {error}"),
                }
            }
            ACTION_TURN => {
                let stored = payload.get("turn").cloned().unwrap_or(Value::Null);
                match serde_json::from_value::<RoomTurn>(stored) {
                    Ok(turn) => {
                        if let Some(room) = room.as_mut() {
                            rooms::push_turn(room, turn);
                        }
                    }
                    Err(error) => log::warn!("room turn frame skipped: {error}"),
                }
            }
            ACTION_MEMBER => {
                let stored = payload.get("agent").cloned().unwrap_or(Value::Null);
                match serde_json::from_value::<NamedAgent>(stored) {
                    Ok(agent) => {
                        if let Some(room) = room.as_mut() {
                            if let Err(error) = rooms::add_member(room, &agent) {
                                log::warn!("room member frame skipped: {error}");
                            }
                        }
                    }
                    Err(error) => log::warn!("room member frame skipped: {error}"),
                }
            }
            ACTION_PURGE => {
                if let (Some(room), Some(agent_id)) = (
                    room.as_mut(),
                    payload.get("agent_id").and_then(Value::as_str),
                ) {
                    rooms::purge_agent(room, agent_id);
                }
            }
            ACTION_ESCALATED => {
                if let Some(room) = room.as_mut() {
                    let reason = payload.get("reason").and_then(Value::as_str);
                    room.phase = rooms::RoomPhase::Escalated;
                    room.escalation = Some(reason.unwrap_or_else(Default::default).to_string());
                }
            }
            ACTION_CLOSED => {
                if let Some(room) = room.as_mut() {
                    room.phase = rooms::RoomPhase::Closed;
                }
            }
            _ => {}
        }
    }
    let mut room = room?;
    room.next_seq = room
        .turns
        .last()
        .map_or(1, |turn| turn.seq.saturating_add(1));
    room.cursor = room.cursor.min(room.members.len().max(1) - 1);
    Some(room)
}

/// Reads one roster back from the durable log.
pub fn load_roster(conn: &mut PgConnection, bot_id: Uuid) -> Result<Vec<NamedAgent>, String> {
    let thread = roster::roster_thread(bot_id);
    let frames = load_frames(conn, bot_id, &thread)?;
    Ok(fold_roster(&frames))
}

/// Reads one room back from the durable log, transcript included.
pub fn load_room(
    conn: &mut PgConnection,
    bot_id: Uuid,
    room_id: &str,
) -> Result<Option<GroupRoom>, String> {
    let thread = rooms::room_thread(room_id);
    let frames = load_frames(conn, bot_id, &thread)?;
    Ok(fold_room(room_id, &frames))
}

#[cfg(test)]
#[path = "agent_log_tests.rs"]
mod tests;
