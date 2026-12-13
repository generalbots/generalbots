//! Data model for the translation workspace (#3096).
//!
//! A document or a chat turn becomes a *draft*: the source is split into
//! segments, each segment carries its own target text, and an approval
//! snapshots every segment into a numbered version that stays restorable.
//! Declaring every persisted shape here keeps the handlers, the engine and the
//! store from drifting on a field name.

use serde::{Deserialize, Serialize};

pub use super::glossary::{GlossaryDifference, GlossaryTerm};
pub use super::job::JobMode;
pub use super::strategy::Strategy;

/// Longest source text one draft accepts, in characters.
pub const MAX_SOURCE_CHARS: usize = 40_000;

/// Most segments one draft may carry.
pub const MAX_SEGMENTS: usize = 400;

/// Longest title kept with a draft.
pub const MAX_TITLE_CHARS: usize = 120;

/// Segment states, persisted verbatim so the UI renders them without a map.
pub mod status {
    pub const PENDING: &str = "pending";
    pub const TRANSLATED: &str = "translated";
    pub const EDITED: &str = "edited";
}

/// Run states, persisted verbatim in `translation_jobs.state`. This axis is
/// independent of `status` above: `status` belongs to the reviewer (`draft` or
/// `approved`) while this one says what the engine is doing with the job.
pub mod run_state {
    pub const QUEUED: &str = "queued";
    pub const RUNNING: &str = "running";
    pub const DONE: &str = "done";
    pub const FAILED: &str = "failed";
    pub const CANCELLED: &str = "cancelled";

    /// Every state, so a client can render the whole lifecycle.
    pub const ALL: &[&str] = &[QUEUED, RUNNING, DONE, FAILED, CANCELLED];
}

/// One segment: the source slice and the translation under review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub id: String,
    pub position: i32,
    pub source: String,
    pub target: String,
    pub status: String,
    /// Glossary terms this segment honoured, so the reviewer sees the proof.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub glossary_hits: Vec<String>,
    /// Terms the segment still has to honour, with the exact target form the
    /// glossary requires (#3544). Derived on read, never stored: a difference
    /// disappears as soon as the text or the glossary changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub glossary_differences: Vec<GlossaryDifference>,
}

/// The working draft, with its segments in reading order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub title: String,
    pub bot_id: String,
    pub source_language: String,
    pub target_language: String,
    #[serde(default)]
    pub strategy: Strategy,
    pub status: String,
    /// Glossaries this draft enforces, remembered so a later run still honours
    /// them without the client repeating the list.
    #[serde(default)]
    pub glossary_ids: Vec<String>,
    /// Version currently loaded in the workspace.
    pub version: i32,
    pub segments: Vec<Segment>,
    /// Accumulated cost of every model call this draft caused.
    pub cost_micro: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// Row for the draft list: no segments, only what a list needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftSummary {
    pub id: String,
    pub title: String,
    pub source_language: String,
    pub target_language: String,
    pub strategy: Strategy,
    pub status: String,
    pub version: i32,
    pub segment_count: i32,
    pub cost_micro: i64,
    pub updated_at: String,
}

/// One approved snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub version: i32,
    pub note: String,
    pub segment_count: i32,
    /// Version this snapshot was restored from, when it was a restore.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restored_from: Option<i32>,
    pub created_at: String,
}

/// An approved snapshot with its segments, for review and restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionDetail {
    #[serde(flatten)]
    pub version: Version,
    pub segments: Vec<Segment>,
}

/// A named glossary with the terms a reviewer uploaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Glossary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub terms: Vec<GlossaryTerm>,
    pub updated_at: String,
}

/// Budget report for the caller: the cap, today's spend and what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetReport {
    /// Per-run cap in micro-USD; zero means unlimited.
    pub cap_micro: i64,
    /// Spend charged to the caller today.
    pub spent_micro: i64,
    pub remaining_micro: i64,
    pub cap_reached: bool,
}

/// Why a run stopped without a result: the typed reason a client branches on
/// plus the workspace's own explanation. A provider's message never lands here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobFailure {
    pub reason: String,
    pub message: String,
}

/// One job as the status endpoint reports it: what the engine is doing, what it
/// spent and which terminal state it reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRun {
    pub id: String,
    /// One of `run_state::ALL`.
    pub state: String,
    pub mode: JobMode,
    pub source_language: String,
    pub target_language: String,
    /// Present only when the run failed or was cancelled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<JobFailure>,
    pub cost_micro: i64,
    pub segment_count: i32,
    pub translated_count: i32,
    /// Glossary terms the finished segments honoured, once each.
    pub glossary_applied: Vec<String>,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    pub updated_at: String,
}
