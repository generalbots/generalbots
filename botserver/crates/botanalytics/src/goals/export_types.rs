//! Goals export contract (#3255).
//!
//! `GET /api/goals/export` answers one of two documents over the same data:
//!
//! * **JSON** — the round-trip format. [`GoalsExport`] is a stable envelope
//!   (`schema_version`, `exported_at`, `scope`) whose `objectives` array is
//!   exactly what the #3214 importer reads back: `external_id`, `title`,
//!   `period`, `owner`, `parent` (the parent's `external_id`) and nested
//!   `key_results`, each with its full `check_ins` history. The extra grading
//!   fields (`score`, `score_source`, `pace`, `grade`, `score_override`,
//!   `status_override`) are written so a round trip reproduces the numbers;
//!   the importer ignores the ones it cannot store and re-derives the rest.
//! * **CSV** — **one flat file with a `type` column** (`objective`,
//!   `key_result`, `check_in`, `alignment`), documented in `export_csv.rs`.
//!   It is the spreadsheet/review format; JSON is the only format the
//!   importer round-trips losslessly (CSV carries no check-in history).
//!
//! Nothing here touches a database: [`GoalsExportQuery`] and the scope rules
//! are pure, so the shape can be tested offline.

use super::*;

/// Current envelope schema. Bumped only for a breaking shape change; the
/// importer reads the `objectives` array, not this number.
pub const GOALS_EXPORT_SCHEMA_VERSION: u32 = 1;

/// `?format=` of the export request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportFormat {
    Csv,
    Json,
}

impl ExportFormat {
    /// Default is JSON: it is the lossless, importable document.
    pub(crate) fn from_query(raw: Option<&str>) -> Result<Self, GoalsError> {
        match raw.map(str::trim).filter(|raw| !raw.is_empty()) {
            None => Ok(Self::Json),
            Some(raw) => match raw.to_ascii_lowercase().as_str() {
                "json" => Ok(Self::Json),
                "csv" => Ok(Self::Csv),
                other => Err(GoalsError::Validation(format!(
                    "unsupported export format \"{other}\": expected csv or json"
                ))),
            },
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }

    pub(crate) fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Json => "application/json; charset=utf-8",
        }
    }

    /// `X-Goals-Export-Shape`: makes the chosen document shape explicit in the
    /// response headers, so a client never has to guess how the file is built.
    pub(crate) fn shape_header(self) -> &'static str {
        match self {
            Self::Csv => "flat-csv-type-column",
            Self::Json => "json-envelope",
        }
    }
}

/// `GET /api/goals/export?format=csv|json&period=&include_archived=&scope=`.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct GoalsExportQuery {
    /// `csv` or `json`; absent means `json`.
    pub format: Option<String>,
    /// Canonical period (`q4-2026`) or its legacy alias (`Q4`). Absent exports
    /// every period.
    pub period: Option<String>,
    #[serde(default, alias = "includeArchived")]
    pub include_archived: Option<bool>,
    /// `visible` (default) or `organization` (admin only).
    pub scope: Option<String>,
}

/// Which objectives an export may contain.
///
/// * [`ExportScope::Visible`] — the same rule as the goals list: everything in
///   the caller's org/branch whose visibility is `team`/`organization`, plus
///   the caller's own `private` objectives. Another user's private objective
///   never appears.
/// * [`ExportScope::Organization`] — every objective in the org/branch,
///   including other users' private ones. Only an org admin may ask for it;
///   the refusal is the typed `export_forbidden` code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExportScope {
    Visible,
    Organization,
}

impl ExportScope {
    pub(crate) fn from_query(raw: Option<&str>, is_admin: bool) -> Result<Self, GoalsError> {
        let label = raw.map(str::trim).filter(|raw| !raw.is_empty());
        match label.map(|raw| raw.to_ascii_lowercase()) {
            None => Ok(Self::Visible),
            Some(label) if matches!(label.as_str(), "visible" | "mine" | "own") => {
                Ok(Self::Visible)
            }
            Some(label) if matches!(label.as_str(), "organization" | "org" | "all") => {
                if is_admin {
                    Ok(Self::Organization)
                } else {
                    Err(GoalsError::ExportForbidden {
                        scope: "organization".to_string(),
                    })
                }
            }
            Some(other) => Err(GoalsError::Validation(format!(
                "unsupported export scope \"{other}\": expected visible or organization"
            ))),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::Organization => "organization",
        }
    }
}

/// Who produced the file and what it covers. The org/branch pair is the
/// tenant boundary: a reader can prove the document belongs to one workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportScopeInfo {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    /// `visible` or `organization`.
    pub visibility: String,
    /// The requested period, canonicalized when it parsed.
    pub period: Option<String>,
    pub include_archived: bool,
    pub viewer_id: Uuid,
}

/// Row counters, so a diff can notice a truncated file without walking it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportCounts {
    pub objectives: usize,
    pub key_results: usize,
    pub check_ins: usize,
    pub alignment_edges: usize,
    pub archived_objectives: usize,
}

/// The whole JSON document (`schema_version` 1).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalsExport {
    pub schema_version: u32,
    pub exported_at: DateTime<Utc>,
    pub scope: ExportScopeInfo,
    pub counts: ExportCounts,
    pub objectives: Vec<ExportedObjective>,
    /// Flat `child → parent` edges; the same edge is also on the objective as
    /// `parent` so one array is enough for an importer.
    pub alignment: Vec<ExportAlignmentEdge>,
    /// Effective grading per objective, including the manual overrides.
    pub scores: Vec<ExportScore>,
}

/// One objective plus everything it owns.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedObjective {
    /// Stable import key. It doubles as the alignment reference: a child's
    /// `parent` is its parent's `external_id`.
    pub external_id: String,
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    /// Owner identifier already shown by the app: username, else e-mail.
    pub owner: Option<String>,
    /// Parent `external_id`; `None` for a root objective.
    pub parent: Option<String>,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    /// Stored lifecycle label (`draft`, `active`, `completed`, …).
    pub status: String,
    pub visibility: String,
    pub weight: f64,
    pub tags: Vec<String>,
    /// Stored 0–100 progress (the last published score in percent).
    pub progress: f32,
    /// Effective 0–1 score (derived weighted mean or manual override).
    pub score: f32,
    pub score_source: String,
    /// Effective badge the API publishes (`on_track`, `at_risk`, …).
    pub effective_status: String,
    pub status_source: String,
    pub pace: Option<f32>,
    pub grade: Option<f32>,
    /// Manual score override; present only when `score_source` is `manual`.
    pub score_override: Option<f32>,
    /// Manual status override; present only when `status_source` is `manual`.
    pub status_override: Option<String>,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub key_results: Vec<ExportedKeyResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedKeyResult {
    pub external_id: String,
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub metric_type: String,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub unit: Option<String>,
    pub weight: f64,
    pub due_date: Option<NaiveDate>,
    pub status: String,
    pub scoring_type: String,
    /// 0–1 score of this key result alone.
    pub score: f32,
    /// Full history, oldest first.
    pub check_ins: Vec<ExportedCheckIn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedCheckIn {
    pub id: Uuid,
    pub previous_value: Option<f64>,
    pub new_value: f64,
    pub note: Option<String>,
    pub confidence: Option<String>,
    pub blockers: Option<String>,
    /// `manual`, `import`, `auto` or `demo`.
    pub source: String,
    pub created_at: DateTime<Utc>,
    /// #4280 — approved commitment revision that scored this reading.
    #[serde(default)]
    pub commitment_revision: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportAlignmentEdge {
    pub objective_id: Uuid,
    pub parent_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportScore {
    pub objective_id: Uuid,
    pub score: f32,
    pub score_source: String,
    /// Effective badge, not the stored lifecycle column.
    pub status: String,
    pub status_source: String,
    pub pace: Option<f32>,
    pub grade: Option<f32>,
}
