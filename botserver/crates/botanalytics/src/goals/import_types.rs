//! Goals import contract (#3214).
//!
//! The shapes here are shared by the three halves of the feature: the parser
//! (`import_parse.rs`) turns a CSV or JSON document into [`ImportObjectiveInput`]
//! rows, the planner (`import_plan.rs`) decides what each row would do, and the
//! handlers (`import.rs`) report that decision and, on commit, hand the planned
//! writes to `import_apply.rs`. Nothing in this file touches a database.
//!
//! Rows carry no prose of their own: `action` is a machine label
//! (`created`/`updated`/`unchanged`/`error`) and `errors` are English sentences
//! assembled by the parser/planner, so a client can localize the table without
//! the server shipping translated strings.

use super::*;

/// Wire format of the imported document. Decided from the request body /
/// `format` field so a paste of either kind works through one endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportFormat {
    Csv,
    Json,
    /// A spreadsheet export (`.xlsx`, `.xls`, `.ods`) or a CSV exported from a
    /// sheet. The workbook is read with the product's `calamine` engine and
    /// rendered as CSV, so its columns map exactly like a CSV paste.
    Sheet,
}

impl ImportFormat {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            "sheet" | "xlsx" | "xls" | "xlsm" | "ods" | "spreadsheet" => Some(Self::Sheet),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Sheet => "sheet",
        }
    }

    /// The format a binary body is recognised as, from its file signature.
    /// `None` means the body is text and the caller must fall back to the
    /// content type / first character.
    pub(crate) fn from_magic(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"\xd0\xcf\x11\xe0") {
            Some(Self::Sheet)
        } else {
            None
        }
    }

    /// `text/csv`, `application/json`, the `+json`/`+csv` suffixes a file
    /// picker may send, and the spreadsheet media types.
    pub(crate) fn from_content_type(value: Option<&str>) -> Option<Self> {
        let value = value?.to_ascii_lowercase();
        if value.contains("json") {
            Some(Self::Json)
        } else if value.contains("csv") {
            Some(Self::Csv)
        } else if value.contains("spreadsheet")
            || value.contains("ms-excel")
            || value.contains("xlsx")
            || value.contains("ods")
        {
            Some(Self::Sheet)
        } else {
            None
        }
    }
}

/// `POST /api/goals/import?dry_run=false&format=csv`. `dry_run` defaults to
/// `true`: an import is a review step until the caller explicitly commits.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct GoalsImportQuery {
    pub dry_run: Option<bool>,
    pub format: Option<String>,
    /// Worksheet name when the document is a multi-sheet workbook; absent
    /// means the first visible worksheet.
    #[serde(default)]
    pub worksheet: Option<String>,
}

/// One objective row of the input document. A CSV row is one objective plus at
/// most one key result; a JSON entry may nest any number of key results.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ImportObjectiveInput {
    /// Stable client-side key. When present it wins over title+period as the
    /// idempotency key, so a rename does not create a second objective.
    #[serde(default, alias = "externalId", alias = "objective_external_id")]
    pub external_id: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Raw period text; normalized to the canonical `q2-2026` form by the
    /// planner. An unparseable value is a row error, never a silent default.
    #[serde(default)]
    pub period: String,
    /// Email or username of the owner; empty means "the caller".
    #[serde(default, alias = "owner_email", alias = "ownerEmail")]
    pub owner: Option<String>,
    /// Parent external id or parent title (alignment, #3220).
    #[serde(default, alias = "parent_id", alias = "parentId")]
    pub parent: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub visibility: Option<String>,
    #[serde(default)]
    pub weight: Option<f64>,
    /// Explicit period bounds (#3255). An export carries the stored bounds so a
    /// round trip keeps the same grading window; absent means "derive them from
    /// the period".
    #[serde(default, alias = "periodStart")]
    pub period_start: Option<NaiveDate>,
    #[serde(default, alias = "periodEnd")]
    pub period_end: Option<NaiveDate>,
    /// 0–1 manual score override (#3255), stored in `okr_objective_grades`.
    #[serde(default, alias = "scoreOverride")]
    pub score_override: Option<f64>,
    /// Manual status override label (#3255), stored beside the score override.
    #[serde(default, alias = "statusOverride")]
    pub status_override: Option<String>,
    #[serde(default, alias = "key_results", alias = "keyResults")]
    pub key_results: Vec<ImportKeyResultInput>,
    /// 1-based source line/entry, filled by the parser.
    #[serde(default)]
    pub row: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ImportKeyResultInput {
    #[serde(default, alias = "externalId", alias = "kr_external_id")]
    pub external_id: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, alias = "metricType", alias = "metric")]
    pub metric_type: Option<String>,
    #[serde(default, alias = "startValue", alias = "start")]
    pub start_value: Option<f64>,
    #[serde(default, alias = "targetValue", alias = "target")]
    pub target_value: Option<f64>,
    #[serde(default, alias = "currentValue", alias = "current")]
    pub current_value: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub weight: Option<f64>,
    #[serde(default, alias = "dueDate", alias = "due")]
    pub due_date: Option<NaiveDate>,
    /// Stored key-result status label (#3255). Absent keeps `not_started`.
    #[serde(default)]
    pub status: Option<String>,
    /// Score model (#3255): `linear`, `percentage`, `inverse` or `binary`.
    /// Absent keeps `linear`, the value the writer has always used.
    #[serde(default, alias = "scoringType")]
    pub scoring_type: Option<String>,
    /// Initial check-in recorded only when the key result is first created, so
    /// a re-import never duplicates progress history.
    #[serde(default, alias = "checkin", alias = "check_in")]
    pub check_in: Option<ImportCheckInInput>,
    /// Full check-in history (#3255), oldest first. Wins over the single
    /// `check_in` when both are present. A row whose `(new_value, created_at)`
    /// pair is already stored for the matched key result is skipped, so
    /// re-importing the same export writes no duplicates.
    #[serde(default, alias = "checkIns", alias = "history")]
    pub check_ins: Vec<ImportCheckInInput>,
    #[serde(default)]
    pub row: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ImportCheckInInput {
    #[serde(default, alias = "newValue", alias = "value")]
    pub new_value: Option<f64>,
    /// Value before the check-in (#3255); absent derives it from the start
    /// value of a brand-new key result.
    #[serde(default, alias = "previousValue")]
    pub previous_value: Option<f64>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub confidence: Option<String>,
    #[serde(default)]
    pub blockers: Option<String>,
    /// `manual`, `import`, `auto` or `demo`. Absent means `import`.
    #[serde(default)]
    pub source: Option<String>,
    /// When the check-in happened (#3255). Absent means "now".
    #[serde(default, alias = "createdAt", alias = "at")]
    pub created_at: Option<DateTime<Utc>>,
}

/// A row-level problem produced by the parser (before any planning).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParseIssue {
    /// Row of the objective the problem belongs to.
    pub row: usize,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ParsedDocument {
    pub objectives: Vec<ImportObjectiveInput>,
    pub issues: Vec<ParseIssue>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ImportSummary {
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub errors: usize,
    pub key_results_created: usize,
    pub key_results_updated: usize,
    pub check_ins_created: usize,
    /// Writes the request performed; always zero for a dry run.
    pub writes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportRowReport {
    pub row: usize,
    pub objective: String,
    pub period: Option<String>,
    /// `created`, `updated`, `unchanged` or `error`.
    pub action: String,
    pub objective_id: Option<Uuid>,
    pub errors: Vec<String>,
    pub key_results_created: usize,
    pub key_results_updated: usize,
    pub check_ins_created: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    /// Present only when rows were committed; the dry-run report has no batch.
    pub batch_id: Option<Uuid>,
    /// Token for `POST /api/goals/import/undo`; equals `batch_id`.
    pub undo_token: Option<Uuid>,
    pub dry_run: bool,
    pub format: String,
    pub summary: ImportSummary,
    pub rows: Vec<ImportRowReport>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UndoImportRequest {
    #[serde(alias = "batch_id", alias = "batchId")]
    pub undo_token: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct UndoReport {
    pub batch_id: Uuid,
    pub deleted_objectives: usize,
    pub deleted_key_results: usize,
    pub deleted_check_ins: usize,
    /// Objectives recorded by the batch that no longer exist (already deleted
    /// or undone), so the caller can tell a partial undo from a full one.
    pub missing_objectives: Vec<Uuid>,
}
