//! Group rooms of named agents (#3089): the room and its membership.
//!
//! Two or more named agents coordinate in one visible conversation. This module
//! owns the room as data — its members, its transcript container and the
//! membership rules; `room_turns` owns the turn lifecycle (who speaks, who
//! finishes, escalation) and `agent_log` owns the durable frames that keep a
//! room and its transcript across a restart.
//!
//! A member is never deleted from the transcript: purging an agent only turns
//! `active` false, so every turn it authored stays attributed and readable.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::roster::{self, NamedAgent};
use super::roster_registry::RosterRegistry;

/// Members one room may hold.
pub const MAX_MEMBERS: usize = 8;
/// Turns one room keeps in memory; older turns stay in the durable log.
pub const MAX_TURNS: usize = 200;
/// Longest room name.
pub const MAX_ROOM_NAME_LEN: usize = 80;
/// Longest room id (the handle of the room thread).
pub const MAX_ROOM_ID_LEN: usize = 64;

/// Who authored a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attribution {
    /// A named agent of the room.
    Agent,
    /// The human participant.
    Human,
    /// The room itself: a notice, an escalation, a report.
    Room,
}

impl Attribution {
    /// The label the timeline and the frames carry.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Human => "human",
            Self::Room => "room",
        }
    }
}

/// Lifecycle of one room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomPhase {
    /// Idle: the room accepts the next task.
    Open,
    /// Agents are working.
    Running,
    /// The human was pulled in; no agent speaks until the human answers.
    Escalated,
    /// The room is over. History is kept.
    Closed,
}

impl RoomPhase {
    /// The label the timeline and the frames carry.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Running => "running",
            Self::Escalated => "escalated",
            Self::Closed => "closed",
        }
    }
}

/// Outcome of one turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStatus {
    /// Accepted, not started.
    Pending,
    /// The agent is answering.
    Running,
    /// The agent answered.
    Succeeded,
    /// The agent failed.
    Failed,
}

impl TurnStatus {
    /// True once no further transition is accepted.
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed)
    }
}

/// One member of a room. A purged member keeps its row so the transcript stays
/// readable: only `active` turns false.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomMember {
    pub agent_id: String,
    /// The normalized `@name` handle.
    pub name: String,
    pub title: String,
    pub model: String,
    /// Position in the round robin.
    pub order: usize,
    pub active: bool,
}

/// One turn of the room transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomTurn {
    /// Dense per room, starting at 1.
    pub seq: u64,
    pub attribution: Attribution,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_name: Option<String>,
    pub status: TurnStatus,
    pub text: String,
    /// Handles this turn names that are members of the room (`user` included).
    #[serde(default)]
    pub mentions: Vec<String>,
    /// Handles this turn names that are nobody in this room.
    #[serde(default)]
    pub unresolved: Vec<String>,
    /// The member this turn hands the floor to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<String>,
    pub created_ms: i64,
}

/// One group room and its transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupRoom {
    pub id: String,
    pub bot_id: Uuid,
    pub name: String,
    /// Canonical thread of the room: the run bus key and the durable log key.
    pub thread_id: String,
    pub members: Vec<RoomMember>,
    pub turns: Vec<RoomTurn>,
    pub phase: RoomPhase,
    /// Round-robin position, always normalized against the active members.
    pub cursor: usize,
    pub next_seq: u64,
    pub created_ms: i64,
    /// Why the room escalated, while it waits for the human.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation: Option<String>,
}

/// What removing one agent did to a room.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeReport {
    /// A membership row was deactivated.
    pub member_removed: bool,
    /// Turns that keep their attribution to the removed agent.
    pub turns_kept: u64,
}

/// The canonical thread of one room.
#[must_use]
pub fn room_thread(room_id: &str) -> String {
    format!("agent-room:{}", room_id.trim())
}

fn is_room_id_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'
}

/// The members that may still take the floor, in room order.
pub fn active(room: &GroupRoom) -> impl Iterator<Item = &RoomMember> + '_ {
    room.members.iter().filter(|member| member.active)
}

/// Appends one turn, keeping the in-memory transcript bounded. The oldest turns
/// dropped here stay in the durable log.
pub fn push_turn(room: &mut GroupRoom, turn: RoomTurn) {
    room.next_seq = room.next_seq.max(turn.seq.saturating_add(1));
    room.turns.push(turn);
    if room.turns.len() > MAX_TURNS {
        room.turns.remove(0);
    }
}

/// Moves the round-robin cursor past the member that just spoke.
pub fn advance_cursor(room: &mut GroupRoom, turn: &RoomTurn) {
    let total = active(room).count();
    if total == 0 {
        return;
    }
    let spoken = turn
        .agent_name
        .as_deref()
        .and_then(|name| active(room).position(|member| member.name == name));
    room.cursor = match spoken {
        Some(index) => (index + 1) % total,
        None => room.cursor % total,
    };
}

/// Opens a room around already-resolved named agents. The room is pure data:
/// the caller keeps the roster as the authority and passes the agents it wants
/// in the room, in order.
pub fn open(
    bot_id: Uuid,
    room_id: &str,
    name: &str,
    agents: &[NamedAgent],
    now_ms: i64,
) -> Result<GroupRoom, String> {
    let room_id = room_id.trim();
    if room_id.is_empty() {
        return Err("a room needs an id".to_string());
    }
    if room_id.chars().count() > MAX_ROOM_ID_LEN {
        return Err(format!(
            "a room id holds at most {MAX_ROOM_ID_LEN} characters"
        ));
    }
    if !room_id.chars().all(is_room_id_char) {
        return Err("a room id uses letters, digits, '-' and '_' only".to_string());
    }
    let name = name.trim();
    if name.is_empty() {
        return Err("a room needs a name".to_string());
    }
    if name.chars().count() > MAX_ROOM_NAME_LEN {
        return Err(format!(
            "a room name holds at most {MAX_ROOM_NAME_LEN} characters"
        ));
    }
    if !(2..=MAX_MEMBERS).contains(&agents.len()) {
        return Err(format!(
            "a group room needs 2 to {MAX_MEMBERS} named agents"
        ));
    }
    let mut members: Vec<RoomMember> = Vec::with_capacity(agents.len());
    for (order, agent) in agents.iter().enumerate() {
        roster::validate(agent)?;
        if agent.id.trim().is_empty() {
            return Err("a room is opened with agents that already have an id".to_string());
        }
        let handle = agent.normalized_name();
        if members
            .iter()
            .any(|member| member.name == handle || member.agent_id == agent.id)
        {
            return Err(format!(
                "agent {} appears twice in this room",
                agent.name.trim()
            ));
        }
        members.push(RoomMember {
            agent_id: agent.id.clone(),
            name: handle,
            title: agent.title.trim().to_string(),
            model: agent.model.trim().to_string(),
            order,
            active: true,
        });
    }
    Ok(GroupRoom {
        id: room_id.to_string(),
        bot_id,
        name: name.to_string(),
        thread_id: room_thread(room_id),
        members,
        turns: Vec::new(),
        phase: RoomPhase::Open,
        cursor: 0,
        next_seq: 1,
        created_ms: now_ms,
        escalation: None,
    })
}

/// One member by agent id.
#[must_use]
pub fn member<'a>(room: &'a GroupRoom, agent_id: &str) -> Option<&'a RoomMember> {
    room.members.iter().find(|entry| entry.agent_id == agent_id)
}

/// Opens a room from the roster of one bot, in the order the caller listed the
/// agents. An id that is not in the roster is refused instead of opening a
/// room with a placeholder member.
pub fn open_from_roster(
    registry: &RosterRegistry,
    bot_id: Uuid,
    room_id: &str,
    name: &str,
    agent_ids: &[&str],
    now_ms: i64,
) -> Result<GroupRoom, String> {
    let agents = registry.by_ids(bot_id, agent_ids);
    if agents.len() != agent_ids.len() {
        return Err("every room member must be an agent of this roster".to_string());
    }
    open(bot_id, room_id, name, &agents, now_ms)
}

/// Adds one named agent to a room, re-activating a purged member. Rejected
/// when the room is full or another member already owns the handle.
pub fn add_member(room: &mut GroupRoom, agent: &NamedAgent) -> Result<String, String> {
    roster::validate(agent)?;
    if agent.id.trim().is_empty() {
        return Err("a member needs an id before it joins a room".to_string());
    }
    let handle = agent.normalized_name();
    if room
        .members
        .iter()
        .any(|member| member.name == handle && member.agent_id != agent.id)
    {
        return Err(format!(
            "another member of this room is already named {handle}"
        ));
    }
    let title = agent.title.trim().to_string();
    let model = agent.model.trim().to_string();
    if let Some(member) = room
        .members
        .iter_mut()
        .find(|member| member.agent_id == agent.id)
    {
        member.active = true;
        member.title = title;
        member.model = model;
        return Ok(member.agent_id.clone());
    }
    if active(room).count() >= MAX_MEMBERS {
        return Err(format!(
            "a group room holds at most {MAX_MEMBERS} named agents"
        ));
    }
    let order = room.members.len();
    room.members.push(RoomMember {
        agent_id: agent.id.clone(),
        name: handle,
        title,
        model,
        order,
        active: true,
    });
    Ok(agent.id.clone())
}

/// Removes one agent from the room membership and reports what survived. The
/// transcript keeps every turn of that agent, still attributed to its name, so
/// deleting an agent leaves no active membership row and no orphan: the room
/// history stays readable.
pub fn purge_agent(room: &mut GroupRoom, agent_id: &str) -> PurgeReport {
    let turns_kept = room
        .turns
        .iter()
        .filter(|turn| turn.agent_id.as_deref() == Some(agent_id))
        .count();
    let mut member_removed = false;
    for member in &mut room.members {
        if member.agent_id == agent_id {
            member.active = false;
            member_removed = true;
        }
    }
    if member_removed && active(room).count() == 0 && room.phase == RoomPhase::Running {
        room.phase = RoomPhase::Escalated;
        room.escalation = Some("no named agent is left in this room".to_string());
    }
    PurgeReport {
        member_removed,
        turns_kept: turns_kept as u64,
    }
}

#[cfg(test)]
#[path = "rooms_tests.rs"]
mod tests;
