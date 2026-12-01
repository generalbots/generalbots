//! Parallel sub-agent bookkeeping (#1694).
//!
//! A parent run can split its task into focused sub-agents. Each sub-agent is
//! a row in `subagent_runs` with its own status and result; this module owns
//! the progress arithmetic and the request validation so both are covered by
//! executed tests instead of only living in the HTTP handler.
//!
//! #3089 adds the named-agent layer on top of the same bus: a named agent of
//! the roster becomes one fan-out task (`named_task`), and a group room turn
//! is published on the run bus thread of the room (`publish_room_turn`), so an
//! ephemeral sub-agent and a persistent named agent share one execution path
//! and one progress vocabulary (`turn_statuses`, `room_progress`).

use crate::core::bot::runs::agent_progress;
use crate::core::bot::runs::rooms::{GroupRoom, RoomTurn};
use crate::core::bot::runs::roster::NamedAgent;
use serde_json::{json, Value};

/// Hard bound on sub-agents per request (cost and fan-out control).
pub const MAX_SUBAGENTS: usize = 8;

/// Longest title a named-agent fan-out task may carry.
pub const MAX_TASK_TITLE_LEN: usize = 120;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub total: u64,
    pub pending: u64,
    pub running: u64,
    pub succeeded: u64,
    pub failed: u64,
}

impl Progress {
    /// Percent of sub-agents that reached a terminal state.
    #[must_use]
    pub fn percent_done(&self) -> u8 {
        if self.total == 0 {
            return 100;
        }
        let done = self.succeeded.saturating_add(self.failed);
        let percent = done.saturating_mul(100) / self.total;
        u8::try_from(percent.min(100)).unwrap_or(100)
    }

    /// Overall state of the fan-out: failed > running > pending > succeeded.
    #[must_use]
    pub fn overall(&self) -> &'static str {
        if self.total == 0 {
            return "succeeded";
        }
        if self.running > 0 {
            return "running";
        }
        if self.pending > 0 {
            return "pending";
        }
        if self.failed > 0 {
            return "failed";
        }
        "succeeded"
    }
}

/// Summarizes status strings from `subagent_runs`.
#[must_use]
pub fn summarize(statuses: &[&str]) -> Progress {
    let mut progress = Progress {
        total: statuses.len() as u64,
        ..Progress::default()
    };
    for status in statuses {
        match *status {
            "running" => progress.running += 1,
            "succeeded" | "completed" => progress.succeeded += 1,
            "failed" | "error" => progress.failed += 1,
            _ => progress.pending += 1,
        }
    }
    progress
}

/// Validates a fan-out request: 1..=MAX tasks, each with a title and prompt.
pub fn validate_tasks(tasks: &[(String, String)]) -> Result<(), String> {
    if tasks.is_empty() {
        return Err("at least one sub-agent task is required".to_string());
    }
    if tasks.len() > MAX_SUBAGENTS {
        return Err(format!("at most {MAX_SUBAGENTS} sub-agents per request"));
    }
    for (index, (title, prompt)) in tasks.iter().enumerate() {
        if title.trim().is_empty() {
            return Err(format!("tasks[{index}].title is empty"));
        }
        if prompt.trim().is_empty() {
            return Err(format!("tasks[{index}].prompt is empty"));
        }
    }
    Ok(())
}

fn truncate(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    let mut cut: String = value.chars().take(limit).collect();
    cut.push_str("...");
    cut
}

/// The `(title, prompt)` pair the existing fan-out accepts for one named
/// agent. The role, the model, the own memory and the skills travel with the
/// instruction, so the sub-agent answers as that named agent instead of as an
/// anonymous worker.
#[must_use]
pub fn named_task(agent: &NamedAgent, instruction: &str) -> (String, String) {
    let name = agent.name.trim();
    let title = truncate(
        &format!("{} ({})", agent.title.trim(), name),
        MAX_TASK_TITLE_LEN,
    );
    let mut prompt = format!("You are {name}, {}.", agent.title.trim());
    let model = agent.model.trim();
    if !model.is_empty() {
        prompt.push_str(&format!("\nYour model for this part: {model}."));
    }
    let memory = agent.memory.trim();
    if !memory.is_empty() {
        prompt.push_str(&format!("\nYour memory:\n{memory}"));
    }
    let skills: Vec<&str> = agent
        .skills
        .iter()
        .map(String::as_str)
        .filter(|skill| !skill.trim().is_empty())
        .collect();
    if !skills.is_empty() {
        prompt.push_str(&format!("\nYour skills: {}", skills.join(", ")));
    }
    prompt.push_str(&format!(
        "\nWork only on the part below and answer only your part, concisely.\n\nTask:\n{}",
        instruction.trim()
    ));
    (title, prompt)
}

/// Status labels of a room's turns, in order; feeds [`summarize`] so a group
/// room and a fan-out report progress the same way.
#[must_use]
pub fn turn_statuses(room: &GroupRoom) -> Vec<&'static str> {
    room.turns
        .iter()
        .map(|turn| agent_progress::status_label(turn.status))
        .collect()
}

/// One snapshot of a group room: phase, per-agent progress, overall progress.
#[must_use]
pub fn room_progress(room: &GroupRoom) -> agent_progress::RoomProgress {
    agent_progress::snapshot(room)
}

/// Publishes one attributed turn on the run bus thread of the room, so every
/// socket subscribed to the room sees who spoke, in order. Returns how many
/// subscribers received it: `0` means the frame is only in the durable log.
pub fn publish_room_turn(room: &GroupRoom, turn: &RoomTurn) -> usize {
    crate::core::bot::runs::bus::bus().publish(
        &room.thread_id,
        json!({
            "type": "CUSTOM",
            "data": {
                "name": "gb.agent_room",
                "payload": {
                    "room_id": room.id,
                    "seq": turn.seq,
                    "attribution": turn.attribution.label(),
                    "agent_id": turn.agent_id,
                    "agent_name": turn.agent_name,
                    "status": agent_progress::status_label(turn.status),
                    "mentions": turn.mentions,
                    "unresolved": turn.unresolved,
                    "handoff": turn.handoff,
                    "text": turn.text,
                },
            },
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(title: &str, prompt: &str) -> (String, String) {
        (title.to_string(), prompt.to_string())
    }

    #[test]
    fn empty_requests_are_rejected() {
        assert!(validate_tasks(&[]).is_err());
    }

    #[test]
    fn requests_are_bounded_and_require_content() {
        let too_many: Vec<(String, String)> = (0..=MAX_SUBAGENTS)
            .map(|index| task(&format!("t{index}"), "p"))
            .collect();
        assert!(validate_tasks(&too_many).is_err());
        assert!(validate_tasks(&[task("", "p")]).is_err());
        assert!(validate_tasks(&[task("t", "   ")]).is_err());
        assert!(validate_tasks(&[task("t", "p")]).is_ok());
    }

    #[test]
    fn progress_counts_each_state() {
        let progress = summarize(&["pending", "running", "succeeded", "failed", "others"]);
        assert_eq!(progress.total, 5);
        assert_eq!(progress.pending, 2);
        assert_eq!(progress.running, 1);
        assert_eq!(progress.succeeded, 1);
        assert_eq!(progress.failed, 1);
    }

    #[test]
    fn percent_and_overall_follow_terminal_states() {
        let mut progress = summarize(&["running", "pending"]);
        assert_eq!(progress.percent_done(), 0);
        assert_eq!(progress.overall(), "running");
        progress = summarize(&["succeeded", "failed"]);
        assert_eq!(progress.percent_done(), 100);
        assert_eq!(progress.overall(), "failed");
        progress = summarize(&["succeeded", "succeeded"]);
        assert_eq!(progress.percent_done(), 100);
        assert_eq!(progress.overall(), "succeeded");
        assert_eq!(Progress::default().overall(), "succeeded");
    }

    #[test]
    fn a_named_agent_carries_its_role_model_memory_and_skills() {
        let agent = NamedAgent::new("ana", "Writer")
            .with_model("own-model")
            .with_memory("prefers short answers")
            .with_skills(&["drafting", "editing"]);
        let (title, prompt) = named_task(&agent, "  draft the release notes  ");
        assert_eq!(title, "Writer (ana)");
        assert!(prompt.contains("You are ana, Writer."));
        assert!(prompt.contains("Your model for this part: own-model."));
        assert!(prompt.contains("Your memory:\nprefers short answers"));
        assert!(prompt.contains("Your skills: drafting, editing"));
        assert!(prompt.contains("Task:\ndraft the release notes"));
        assert!(validate_tasks(&[(title, prompt)]).is_ok());

        let bare = named_task(&NamedAgent::new("bruno", "Reviewer"), "check");
        assert!(!bare.1.contains("Your memory"));
        assert!(!bare.1.contains("Your skills"));
        let long = NamedAgent::new("carla", "A title far longer than the bound of a task title")
            .with_model("m");
        let (title, _) = named_task(&long, "check");
        assert!(title.chars().count() <= MAX_TASK_TITLE_LEN + 3);
    }

    #[test]
    fn a_room_reports_progress_and_publishes_attributed_turns() {
        use crate::core::bot::runs::bus;
        use crate::core::bot::runs::room_turns::begin_turn;
        use crate::core::bot::runs::rooms::{open, Attribution};
        use crate::core::bot::runs::roster_registry::RosterRegistry;
        use uuid::Uuid;

        let registry = RosterRegistry::new();
        let bot = Uuid::new_v4();
        let ana = registry
            .upsert(&bot, &NamedAgent::new("ana", "Writer"))
            .expect("stored");
        let bruno = registry
            .upsert(&bot, &NamedAgent::new("bruno", "Reviewer"))
            .expect("stored");
        let mut room = open(bot, "launch", "Launch", &[ana, bruno], 1_000).expect("room");
        let agent_id = room.members[0].agent_id.clone();
        let turn = begin_turn(
            &mut room,
            Attribution::Agent,
            Some(&agent_id),
            "drafted",
            2_000,
        )
        .expect("turn");

        let statuses = turn_statuses(&room);
        assert_eq!(statuses, vec!["running"]);
        let progress = summarize(&statuses);
        assert_eq!(progress.overall(), "running");
        let snapshot = room_progress(&room);
        assert_eq!(snapshot.agents.len(), 2);
        assert_eq!(snapshot.agents[0].running, 1);

        let (last, mut receiver) = bus::bus().subscribe(&room.thread_id);
        assert_eq!(last, 0);
        assert_eq!(publish_room_turn(&room, &turn), 1);
        let frame = receiver.try_recv().expect("frame delivered");
        assert_eq!(frame["data"]["name"], "gb.agent_room");
        assert_eq!(frame["data"]["payload"]["agent_name"], "ana");
        assert_eq!(frame["data"]["payload"]["seq"], 1);
    }
}
