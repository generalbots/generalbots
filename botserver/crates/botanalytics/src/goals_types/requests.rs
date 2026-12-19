//! Request and query payloads of the Goals API (#3251 split).
//!
//! Kept together so the record structs, the value objects and the wire
//! requests each stay small. #3251 added `level`/`department_id`/`team_id` to
//! the list query and to both objective writes; `level` stays a `String` so the
//! handler parses it strictly (`422 illegal_hierarchy`) instead of letting
//! serde reject it with opaque prose.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListObjectivesQuery {
    pub owner_id: Option<Uuid>,
    pub status: Option<String>,
    pub period: Option<String>,
    pub parent_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// #3249 — archived objectives are hidden unless this is `true`.
    #[serde(default)]
    pub include_archived: Option<bool>,
    /// #3249 — the Archived view: only archived rows, regardless of the pair.
    #[serde(default)]
    pub archived_only: Option<bool>,
    /// #3251 — filter by hierarchy level (`company`/`department`/`team`/
    /// `individual`). Parsed strictly, so `division` is a typed 422.
    #[serde(default)]
    pub level: Option<String>,
    /// #3251 — objectives belonging to one department.
    #[serde(default)]
    pub department_id: Option<Uuid>,
    /// #3251 — objectives belonging to one team.
    #[serde(default)]
    pub team_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateObjectiveRequest {
    pub title: String,
    pub description: Option<String>,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub parent_id: Option<Uuid>,
    pub visibility: Option<Visibility>,
    /// Share of the parent's progress this objective carries (#3220). Must be
    /// positive; absent means `1`.
    #[serde(default)]
    pub weight: Option<f32>,
    pub tags: Option<Vec<String>>,
    pub owner_id: Option<Uuid>,
    /// #3251 — hierarchy level (`company`/`department`/`team`/`individual`).
    /// Absent means `individual` (the level every pre-hierarchy objective has);
    /// the unit columns must agree with it. Parsed strictly by the handler so
    /// an unknown label is the typed `422 illegal_hierarchy`.
    #[serde(default)]
    pub level: Option<String>,
    /// #3251 — department a `department`/`team` objective belongs to.
    #[serde(default)]
    pub department_id: Option<Uuid>,
    /// #3251 — team a `team` objective belongs to.
    #[serde(default)]
    pub team_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateObjectiveRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<ObjectiveStatus>,
    pub visibility: Option<Visibility>,
    /// Re-parent the objective. Absent leaves the alignment untouched; the
    /// edge is validated against cycles before it is stored (#3220).
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    /// Share of the parent's progress this objective carries (#3220). Must be
    /// positive; absent keeps the stored weight.
    #[serde(default)]
    pub weight: Option<f32>,
    /// Own progress of a leaf objective, 0–100 (#3220). A parent's progress is
    /// recomputed from its children when the alignment tree is read.
    #[serde(default)]
    pub progress: Option<f32>,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub tags: Option<Vec<String>>,
    /// #3251 — change the hierarchy level (`company`/`department`/`team`/
    /// `individual`); absent keeps the stored level.
    #[serde(default)]
    pub level: Option<String>,
    /// #3251 — `Some(Some(id))` sets the department, `Some(None)` (JSON
    /// `null`) clears it, absent keeps it. A level change may need the clear,
    /// because a company objective cannot carry a unit.
    #[serde(default, deserialize_with = "nullable_uuid")]
    pub department_id: Option<Option<Uuid>>,
    /// #3251 — same contract as `department_id`.
    #[serde(default, deserialize_with = "nullable_uuid")]
    pub team_id: Option<Option<Uuid>>,
}

/// Deserializes `null` as `Some(None)` and an id as `Some(Some(id))`, so an
/// update can tell "clear this unit" from "leave it alone". The field's
/// `#[serde(default)]` covers the absent case (`None`).
fn nullable_uuid<'de, D>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<Uuid>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateKeyResultRequest {
    pub title: String,
    pub description: Option<String>,
    pub metric_type: MetricType,
    pub start_value: Option<f64>,
    pub target_value: f64,
    pub unit: Option<String>,
    pub weight: Option<f32>,
    pub due_date: Option<NaiveDate>,
    /// #4271 — authoring mode selected in the key-result form. Absent keeps
    /// the legacy `linear` default for older clients.
    #[serde(default)]
    pub scoring_type: Option<ScoringType>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateKeyResultRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub metric_type: Option<MetricType>,
    #[serde(default)]
    pub start_value: Option<f64>,
    pub target_value: Option<f64>,
    pub current_value: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    pub weight: Option<f32>,
    /// `null` clears the due date, a date sets it, absent leaves it alone.
    #[serde(default, deserialize_with = "nullable_date")]
    pub due_date: Option<Option<NaiveDate>>,
    #[serde(default)]
    pub scoring_type: Option<ScoringType>,
    pub status: Option<KRStatus>,
}

fn nullable_date<'de, D>(deserializer: D) -> Result<Option<Option<NaiveDate>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<NaiveDate>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCheckInRequest {
    pub new_value: f64,
    pub note: Option<String>,
    pub confidence: Option<Confidence>,
    pub blockers: Option<String>,
    /// Optional client key for retrying one logical submission after a lost
    /// response. Distinct later check-ins use a new key even with the same value.
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AISuggestRequest {
    /// Free-text focus of the request ("reduce support first response to 2h").
    /// The endpoint spends LLM tokens, so the text is bounded before it reaches
    /// the prompt (`ai_suggest::prompt::MAX_INTENT_CHARS`).
    #[serde(default, alias = "intent", alias = "prompt")]
    pub context: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub department: Option<String>,
    /// Period the suggestions belong to (`q4-2026`, `current`, a rolling spec).
    /// Absent means the operative period of today.
    #[serde(default)]
    pub period: Option<String>,
    /// Upper bound on returned suggestions; clamped to a bounded server-side
    /// maximum (supports more than three departments in one cascade).
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AISuggestion {
    pub objective: ObjectiveTemplate,
    pub key_results: Vec<KeyResultTemplate>,
    pub rationale: String,
    /// Model id that produced the suggestion (#3252). The old endpoint shipped
    /// a hard-coded template with no provenance; every suggestion now names its
    /// source so a client can show it and never mistakes it for a heuristic.
    #[serde(default)]
    pub source: String,
    /// Server-computed rank score in `0..=1` (fit + novelty + completeness).
    /// The model never invents it, so ordering stays honest across providers.
    #[serde(default)]
    pub confidence: f32,
}
