//! Group rooms of named agents (#3089): the turn lifecycle.
//!
//! Who takes the floor, who finishes a turn, when the human is pulled in and
//! when the room is over. The rules are pure functions over a [`GroupRoom`] so
//! they are covered by executed tests instead of living in the HTTP handler.
//!
//! Speaker selection, in order:
//! 1. the agent the previous turn handed the floor to (`@name`);
//! 2. the first active member the previous turn named;
//! 3. round robin, skipping the member that just spoke.
//!
//! With no active member left the room cannot schedule a turn and escalates to
//! the human instead of stalling.

use super::mention::{self, Named};
use super::rooms::{
    active, advance_cursor, push_turn, Attribution, GroupRoom, RoomPhase, RoomTurn, TurnStatus,
};

/// Longest turn text.
pub const MAX_TURN_LEN: usize = 4_096;

/// The agent that takes the floor next, or `None` when no active member is left
/// (the room escalates to the human instead).
#[must_use]
pub fn next_speaker(room: &GroupRoom) -> Option<String> {
    let total = active(room).count();
    if total == 0 {
        return None;
    }
    if let Some(last) = room.turns.last() {
        if last.attribution == Attribution::Agent {
            if let Some(handoff) = last.handoff.as_deref() {
                if let Some(member) = active(room).find(|member| member.name == handoff) {
                    return Some(member.agent_id.clone());
                }
            }
            for handle in &last.mentions {
                if let Some(member) = active(room).find(|member| &member.name == handle) {
                    return Some(member.agent_id.clone());
                }
            }
        }
    }
    let spoken = room
        .turns
        .last()
        .and_then(|turn| turn.agent_name.as_deref())
        .and_then(|name| active(room).position(|member| member.name == name));
    let start = room.cursor.min(total - 1);
    for offset in 0..total {
        let index = (start + offset) % total;
        if Some(index) != spoken {
            return active(room)
                .nth(index)
                .map(|member| member.agent_id.clone());
        }
    }
    active(room).next().map(|member| member.agent_id.clone())
}

/// Appends one turn and moves the room state machine forward. A human turn
/// reopens an escalated room; an agent turn that names `@user` escalates it;
/// a room turn only records a notice.
pub fn begin_turn(
    room: &mut GroupRoom,
    attribution: Attribution,
    agent_id: Option<&str>,
    text: &str,
    now_ms: i64,
) -> Result<RoomTurn, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("a room turn needs text".to_string());
    }
    if text.chars().count() > MAX_TURN_LEN {
        return Err(format!(
            "a room turn holds at most {MAX_TURN_LEN} characters"
        ));
    }
    if room.phase == RoomPhase::Closed {
        return Err("the room is closed".to_string());
    }
    let (turn_agent_id, turn_agent_name) = match (attribution, agent_id) {
        (Attribution::Agent, Some(id)) => {
            let member = room
                .members
                .iter()
                .find(|member| member.agent_id == id)
                .ok_or_else(|| format!("agent {id} is not a member of this room"))?;
            if room.phase == RoomPhase::Escalated {
                return Err("the room waits for the human before the next agent turn".to_string());
            }
            if !member.active {
                return Err(format!(
                    "agent {} is no longer a member of this room",
                    member.name
                ));
            }
            (Some(id.to_string()), Some(member.name.clone()))
        }
        (Attribution::Agent, None) => {
            return Err("an agent turn names the agent that speaks".to_string());
        }
        (_, Some(_)) => return Err("only an agent turn names a speaker".to_string()),
        (_, None) => (None, None),
    };
    let known: Vec<String> = active(room).map(|member| member.name.clone()).collect();
    let named = mention::classify(&mention::parse_mentions(text), &known);
    let handoff = if attribution == Attribution::Agent {
        named.first_handoff(turn_agent_name.as_deref())
    } else {
        None
    };
    let escalates = named.names_human();
    let turn = RoomTurn {
        seq: room.next_seq,
        attribution,
        agent_id: turn_agent_id,
        agent_name: turn_agent_name.clone(),
        status: if attribution == Attribution::Agent {
            TurnStatus::Running
        } else {
            TurnStatus::Succeeded
        },
        text: text.to_string(),
        mentions: named.resolved,
        unresolved: named.unresolved,
        handoff,
        created_ms: now_ms,
    };
    match attribution {
        Attribution::Agent => {
            room.phase = RoomPhase::Running;
            advance_cursor(room, &turn);
            if escalates {
                room.phase = RoomPhase::Escalated;
                let who = turn_agent_name.unwrap_or_else(|| "the room".to_string());
                room.escalation = Some(format!("{who} asked for @user"));
            }
        }
        Attribution::Human => {
            room.phase = RoomPhase::Open;
            room.escalation = None;
        }
        Attribution::Room => {}
    }
    push_turn(room, turn.clone());
    Ok(turn)
}

/// Closes one agent turn. When every turn of a running room is terminal the
/// room goes back to idle, ready for the next task.
pub fn finish_turn(room: &mut GroupRoom, seq: u64, status: TurnStatus) -> Result<(), String> {
    if !matches!(status, TurnStatus::Succeeded | TurnStatus::Failed) {
        return Err("a turn finishes as succeeded or failed".to_string());
    }
    let index = room
        .turns
        .iter()
        .rposition(|turn| turn.seq == seq)
        .ok_or_else(|| format!("no turn with sequence {seq} in this room"))?;
    if room.turns[index].status.is_terminal() {
        return Err(format!("turn {seq} already finished"));
    }
    room.turns[index].status = status;
    if room.phase == RoomPhase::Running && room.turns.iter().all(|turn| turn.status.is_terminal()) {
        room.phase = RoomPhase::Open;
    }
    Ok(())
}

/// Stops the room scheduling agents and records why.
pub fn escalate(room: &mut GroupRoom, reason: &str, now_ms: i64) -> Result<RoomTurn, String> {
    if room.phase == RoomPhase::Closed {
        return Err("the room is closed".to_string());
    }
    let reason = reason.trim();
    let notice = if reason.is_empty() {
        "the human was asked to take over".to_string()
    } else {
        reason.to_string()
    };
    room.phase = RoomPhase::Escalated;
    room.escalation = Some(notice.clone());
    let turn = RoomTurn {
        seq: room.next_seq,
        attribution: Attribution::Room,
        agent_id: None,
        agent_name: None,
        status: TurnStatus::Succeeded,
        text: notice,
        mentions: Vec::new(),
        unresolved: Vec::new(),
        handoff: None,
        created_ms: now_ms,
    };
    push_turn(room, turn.clone());
    Ok(turn)
}

/// Ends the room. Closing twice is not an error: the room is already over and
/// its history is kept either way.
pub fn close(room: &mut GroupRoom) -> Result<(), String> {
    room.phase = RoomPhase::Closed;
    Ok(())
}

#[cfg(test)]
#[path = "room_turns_tests.rs"]
mod tests;
