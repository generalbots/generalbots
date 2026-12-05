//! Objective wire types (#2075, grading in #3248).
//!
//! Kept apart from `goals_types/mod.rs` so the record structs and the value
//! objects each stay small. `ScoreSource`/`StatusSource` are the grading
//! contract: the API always says whether the number or the badge came from the
//! data (`derived`) or from a human decision (`manual`).

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Objective {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub owner_id: Uuid,
    pub owner_name: Option<String>,
    pub parent_id: Option<Uuid>,
    pub title: String,
    pub description: String,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub status: ObjectiveStatus,
    pub progress: f32,
    pub visibility: Visibility,
    pub weight: f32,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// #3249 — `null` while the objective is live, a timestamp once it is
    /// archived. An archived objective still carries every field; the client
    /// shows it in the Archived view and offers restore.
    pub archived_at: Option<DateTime<Utc>>,
    /// #3251 — the hierarchy level of this objective, and the unit it belongs
    /// to (`department_id`/`team_id` are `None` for company and for an
    /// owner-based individual objective).
    pub level: HierarchyLevel,
    pub department_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    /// 0–1 score computed from the key results, or the manual override (#3248).
    pub score: f32,
    /// Where `score` came from.
    pub score_source: ScoreSource,
    /// Where `status` came from.
    pub status_source: StatusSource,
    /// Expected 0–1 score for today; `None` when the period is undefined.
    pub pace: Option<f32>,
    /// 0–1 grade pinned when the period closed; `None` while it is open.
    pub grade: Option<f32>,
}

/// The lifecycle of an objective (#3248).
///
/// `Behind` is the label older rows stored for what the lifecycle now calls
/// `off_track`; both are accepted and the derived writer normalizes to
/// `off_track`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveStatus {
    Draft,
    Active,
    OnTrack,
    AtRisk,
    Behind,
    OffTrack,
    Completed,
    Cancelled,
}

/// Where an objective's 0–1 score came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoreSource {
    /// Weighted mean of the key-result scores, recomputed on every read.
    Derived,
    /// A human replaced the derived number; `override_at` says who and when.
    Manual,
}

/// Where an objective's status came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusSource {
    /// Derived from the score against the pace of the period.
    Derived,
    /// A human set it; the transition was validated and logged.
    Manual,
}
