//! Append-only frames of a person's roster (#3089).
//!
//! The roster rides the existing run log (`run_events`): one canonical thread
//! per person, one frame per change, folded on load. Nothing is ever updated in
//! place, so a restart replays exactly the roster the person last saw and the
//! id/creation time of every agent survive, which is what keeps group-chat
//! history attributable.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::agent::NamedAgent;
use super::error::RosterError;
use super::store::Roster;

/// Frame name of every roster change (also the `run_events.event_type`).
pub const ROSTER_FRAME: &str = "gb.agent_roster";

/// Creates or replaces one agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RosterOp {
    Upsert,
    Delete,
}

/// The canonical thread of one person's roster.
#[must_use]
pub fn thread_id(owner: Uuid) -> String {
    format!("agent-roster-user:{owner}")
}

/// Deterministic event id of one frame.
#[must_use]
pub fn frame_id(owner: Uuid, seq: u64) -> String {
    format!("roster:{owner}:{seq}")
}

/// One durable roster change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterFrame {
    /// Dense sequence inside the owner's thread, starting at 1.
    pub seq: u64,
    /// The fold step (`upsert` or `delete`).
    #[serde(rename = "action")]
    pub op: RosterOp,
    /// The agent the step applies to; a delete keeps the last known value so
    /// the fold can drop it by id.
    pub agent: NamedAgent,
}

impl RosterFrame {
    #[must_use]
    pub fn upsert(seq: u64, agent: &NamedAgent) -> Self {
        Self {
            seq,
            op: RosterOp::Upsert,
            agent: agent.clone(),
        }
    }

    #[must_use]
    pub fn delete(seq: u64, agent: &NamedAgent) -> Self {
        Self {
            seq,
            op: RosterOp::Delete,
            agent: agent.clone(),
        }
    }
}

/// Every frame of one person's roster, ordered by sequence.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RosterLog {
    frames: Vec<RosterFrame>,
}

impl RosterLog {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the log from unordered frames: a replay may arrive in any order.
    #[must_use]
    pub fn from_frames(mut frames: Vec<RosterFrame>) -> Self {
        frames.sort_by_key(|frame| frame.seq);
        Self { frames }
    }

    /// Number of recorded changes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Sequence the next appended frame takes.
    #[must_use]
    pub fn next_seq(&self) -> u64 {
        self.frames
            .last()
            .map_or(1, |frame| frame.seq.saturating_add(1))
    }

    /// Records one frame; a sequence already present is a duplicate and is
    /// ignored, so a replayed write is harmless.
    pub fn push(&mut self, frame: RosterFrame) {
        if self.frames.iter().any(|known| known.seq == frame.seq) {
            return;
        }
        self.frames.push(frame);
        self.frames.sort_by_key(|known| known.seq);
    }

    /// Folds the log into the roster of `owner`.
    pub fn fold(&self, owner: Uuid) -> Result<Roster, RosterError> {
        let mut roster = Roster::new(owner);
        for frame in &self.frames {
            roster.apply(frame.op, frame.agent.clone())?;
        }
        Ok(roster)
    }
}
