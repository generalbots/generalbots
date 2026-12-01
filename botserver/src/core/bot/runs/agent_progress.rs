//! Per-agent progress inside a group room (#3089).
//!
//! The room state machine (`rooms`) says who speaks next; this module turns a
//! room into the numbers a timeline shows: how many turns each named agent
//! took, how many are still running, how far each one is, and where the room
//! stands overall. The overall arithmetic is the shared one the sub-agent
//! fan-out already uses, so a room and a fan-out report the same vocabulary.

use super::rooms::{Attribution, GroupRoom, RoomMember, RoomPhase, RoomTurn, TurnStatus};
use super::subagents::{summarize, Progress};

/// The status label the shared progress arithmetic understands.
#[must_use]
pub fn status_label(status: TurnStatus) -> &'static str {
    match status {
        TurnStatus::Pending => "pending",
        TurnStatus::Running => "running",
        TurnStatus::Succeeded => "succeeded",
        TurnStatus::Failed => "failed",
    }
}

/// Progress of one member of the room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProgress {
    pub agent_id: String,
    /// The `@name` handle.
    pub name: String,
    pub title: String,
    pub model: String,
    /// False once the agent was deleted and purged from the room.
    pub active: bool,
    /// Turns this agent authored.
    pub turns: u64,
    pub running: u64,
    pub succeeded: u64,
    pub failed: u64,
    /// Status of the newest turn of this agent.
    pub last_status: Option<&'static str>,
    pub last_seq: Option<u64>,
    /// Whole percent of finished turns; `0` before the first turn.
    pub percent_done: u8,
}

/// One row of the room timeline: a finished part stays reviewable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEntry {
    pub seq: u64,
    pub attribution: &'static str,
    pub agent_name: Option<String>,
    pub status: &'static str,
    pub mentions: Vec<String>,
    pub unresolved: Vec<String>,
    pub handoff: Option<String>,
    pub text: String,
}

/// One snapshot of a room: phase, per-agent progress, overall progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomProgress {
    pub room_id: String,
    pub phase: RoomPhase,
    /// Why the room escalated, while it waits for the human.
    pub escalation: Option<String>,
    pub agents: Vec<AgentProgress>,
    pub progress: Progress,
}

fn finished(turns: u64, succeeded: u64, failed: u64) -> u8 {
    if turns == 0 {
        return 0;
    }
    let done = succeeded.saturating_add(failed).saturating_mul(100) / turns;
    u8::try_from(done.min(100)).unwrap_or(100)
}

fn progress_for(room: &GroupRoom, member: &RoomMember) -> AgentProgress {
    let agent_id = member.agent_id.as_str();
    let turns: Vec<&RoomTurn> = room
        .turns
        .iter()
        .filter(|turn| {
            turn.attribution == Attribution::Agent && turn.agent_id.as_deref() == Some(agent_id)
        })
        .collect();
    let mut entry = AgentProgress {
        agent_id: member.agent_id.clone(),
        name: member.name.clone(),
        title: member.title.clone(),
        model: member.model.clone(),
        active: member.active,
        turns: turns.len() as u64,
        running: 0,
        succeeded: 0,
        failed: 0,
        last_status: None,
        last_seq: None,
        percent_done: 0,
    };
    for turn in &turns {
        match turn.status {
            TurnStatus::Pending | TurnStatus::Running => entry.running += 1,
            TurnStatus::Succeeded => entry.succeeded += 1,
            TurnStatus::Failed => entry.failed += 1,
        }
        entry.last_status = Some(status_label(turn.status));
        entry.last_seq = Some(turn.seq);
    }
    entry.percent_done = finished(entry.turns, entry.succeeded, entry.failed);
    entry
}

/// Progress of every member, in room order.
#[must_use]
pub fn agent_progress(room: &GroupRoom) -> Vec<AgentProgress> {
    room.members
        .iter()
        .map(|member| progress_for(room, member))
        .collect()
}

/// The room timeline, oldest turn first. Text is carried verbatim: a finished
/// part must stay readable without another query.
#[must_use]
pub fn timeline(room: &GroupRoom) -> Vec<TimelineEntry> {
    room.turns
        .iter()
        .map(|turn| TimelineEntry {
            seq: turn.seq,
            attribution: turn.attribution.label(),
            agent_name: turn.agent_name.clone(),
            status: status_label(turn.status),
            mentions: turn.mentions.clone(),
            unresolved: turn.unresolved.clone(),
            handoff: turn.handoff.clone(),
            text: turn.text.clone(),
        })
        .collect()
}

/// One snapshot of the room for a client or an admin view.
#[must_use]
pub fn snapshot(room: &GroupRoom) -> RoomProgress {
    let statuses: Vec<&'static str> = room
        .turns
        .iter()
        .map(|turn| status_label(turn.status))
        .collect();
    RoomProgress {
        room_id: room.id.clone(),
        phase: room.phase,
        escalation: room.escalation.clone(),
        agents: agent_progress(room),
        progress: summarize(&statuses),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::bot::runs::room_turns::{begin_turn, finish_turn};
    use crate::core::bot::runs::rooms::open;
    use crate::core::bot::runs::roster::NamedAgent;
    use crate::core::bot::runs::roster_registry::RosterRegistry;
    use uuid::Uuid;

    fn stored(name: &str, title: &str) -> NamedAgent {
        let registry = RosterRegistry::new();
        registry
            .upsert(&Uuid::nil(), &NamedAgent::new(name, title))
            .expect("stored")
    }

    fn room() -> GroupRoom {
        let agents = vec![stored("ana", "Writer"), stored("bruno", "Reviewer")];
        open(Uuid::nil(), "launch", "Launch", &agents, 1_000).expect("room")
    }

    #[test]
    fn status_labels_feed_the_shared_progress() {
        assert_eq!(status_label(TurnStatus::Running), "running");
        assert_eq!(status_label(TurnStatus::Succeeded), "succeeded");
        let progress = summarize(&[status_label(TurnStatus::Running), "pending"]);
        assert_eq!(progress.running, 1);
        assert_eq!(progress.pending, 1);
        assert_eq!(progress.percent_done(), 0);
        assert_eq!(progress.overall(), "running");
    }

    #[test]
    fn an_agent_with_no_turn_has_zero_progress() {
        let room = room();
        let agents = agent_progress(&room);
        assert_eq!(agents.len(), 2);
        assert_eq!(agents[0].turns, 0);
        assert_eq!(agents[0].percent_done, 0);
        assert_eq!(agents[0].last_status, None);
        assert_eq!(agents[0].last_seq, None);
    }

    #[test]
    fn per_agent_progress_follows_the_turns_of_that_agent() {
        let mut room = room();
        let ana = room.members[0].agent_id.clone();
        let bruno = room.members[1].agent_id.clone();
        begin_turn(&mut room, Attribution::Agent, Some(&ana), "draft", 1_500).expect("turn");
        finish_turn(&mut room, 1, TurnStatus::Failed).expect("finished");
        begin_turn(
            &mut room,
            Attribution::Agent,
            Some(&ana),
            "draft again",
            1_600,
        )
        .expect("turn");
        begin_turn(&mut room, Attribution::Agent, Some(&bruno), "review", 1_700).expect("turn");

        let agents = agent_progress(&room);
        let ana_progress = agents
            .iter()
            .find(|entry| entry.agent_id == ana)
            .expect("ana progress");
        assert_eq!(ana_progress.turns, 2);
        assert_eq!(ana_progress.failed, 1);
        assert_eq!(ana_progress.running, 1);
        assert_eq!(ana_progress.percent_done, 50);
        assert_eq!(ana_progress.last_status, Some("running"));
        assert_eq!(ana_progress.last_seq, Some(2));

        let bruno_progress = agents
            .iter()
            .find(|entry| entry.agent_id == bruno)
            .expect("bruno progress");
        assert_eq!(bruno_progress.turns, 1);
        assert_eq!(bruno_progress.percent_done, 0);
    }

    #[test]
    fn a_room_snapshot_reports_the_phase_and_the_overall_progress() {
        let mut room = room();
        let ana = room.members[0].agent_id.clone();
        begin_turn(&mut room, Attribution::Agent, Some(&ana), "draft", 1_500).expect("turn");
        let running = snapshot(&room);
        assert_eq!(running.phase, RoomPhase::Running);
        assert_eq!(running.progress.running, 1);
        assert_eq!(running.progress.overall(), "running");
        assert_eq!(running.progress.percent_done(), 0);

        finish_turn(&mut room, 1, TurnStatus::Succeeded).expect("finished");
        let done = snapshot(&room);
        assert_eq!(done.phase, RoomPhase::Open);
        assert_eq!(done.progress.overall(), "succeeded");
        assert_eq!(done.progress.percent_done(), 100);
    }

    #[test]
    fn the_timeline_keeps_attribution_and_handoffs() {
        let mut room = room();
        let ana = room.members[0].agent_id.clone();
        begin_turn(&mut room, Attribution::Human, None, "please draft", 1_100).expect("turn");
        begin_turn(
            &mut room,
            Attribution::Agent,
            Some(&ana),
            "drafted, @bruno review",
            1_200,
        )
        .expect("turn");
        let timeline = timeline(&room);
        assert_eq!(timeline.len(), 2);
        assert_eq!(timeline[0].attribution, "human");
        assert_eq!(timeline[1].attribution, "agent");
        assert_eq!(timeline[1].agent_name.as_deref(), Some("ana"));
        assert_eq!(timeline[1].handoff.as_deref(), Some("bruno"));
        assert_eq!(timeline[1].status, "running");
    }
}
