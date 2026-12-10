//! Live metric sources for key results (#3216) — descriptor, validation and
//! the pure bookkeeping behind `source_status`.
//!
//! A key result's `current_value` used to move only when a human filed a
//! check-in. A business metric (MRR, churn, ticket backlog) is a query, so a
//! key result can now carry a *source*: the SQL that produces its value.
//!
//! The goals schema has no `source_type`/`source_config` columns, and adding
//! them would be a migration plus a `botschema` change (Diesel ownership rule,
//! #1497). The descriptor is therefore stored the same way the import keeps
//! `external_id` (`import_apply.rs`): one `okr_activity_log` row per
//! configuration change (`key_result_source_configured`), and one per sync
//! attempt (`key_result_source_synced`). The latest row wins. Reads and writes
//! live in `metric_source_store.rs`; execution is in `metric_source_run.rs`.
//!
//! Safety is enforced at three levels: the expression must pass
//! [`validate_sql_expression`], every top-level relation must exist and pass
//! the shared `sql_guard`, and the query runs inside `SET TRANSACTION READ
//! ONLY` with statement/lock timeouts and a one-row cap.
//!
//! A failing source never touches `current_value`: [`value_after_attempt`]
//! keeps the last good number and the failure is reported as a status.

use super::activity_read::ActivityEntry;
use super::*;

/// Longest accepted SQL expression. Anything longer is not a business metric.
pub(crate) const MAX_EXPRESSION_CHARS: usize = 2_000;
/// A source row wider than this is refused instead of guessed at.
pub(crate) const MAX_SOURCE_COLUMNS: usize = 64;
/// Refresh cadence used when a caller does not pick one.
pub(crate) const DEFAULT_REFRESH_SECONDS: i64 = 300;
/// Lower bound for a refresh cadence.
pub(crate) const MIN_REFRESH_SECONDS: i64 = 30;
/// Upper bound for a refresh cadence (one day).
pub(crate) const MAX_REFRESH_SECONDS: i64 = 86_400;
/// A source is `stale` when nothing has been attempted for this long.
pub(crate) const MIN_STALE_SECONDS: i64 = 120;
/// Sync rows read back per key result to rebuild the status.
pub(crate) const SYNC_HISTORY_LIMIT: i64 = 20;

/// How a key result gets its `current_value`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// A human files check-ins; no query runs.
    Manual,
    /// A single read-only SQL `SELECT` against the bot database.
    Sql,
    /// A cell/range of a sheet (Sheet app id or Drive path), resolved through
    /// the host live-source provider.
    Sheet,
    /// An entry of the api command catalog, executed through the host
    /// live-source provider.
    ApiCommand,
}

impl SourceKind {
    /// Source kinds this build can resolve. SQL runs in-process against the bot
    /// database; a sheet and a catalogued API command are resolved through the
    /// live-source provider the host installs (`metric_source_live.rs`).
    pub(crate) fn is_resolvable(self) -> bool {
        matches!(
            self,
            Self::Manual | Self::Sql | Self::Sheet | Self::ApiCommand
        )
    }
}

/// The persisted descriptor. `expression` carries no credentials; a source that
/// needs a secret must read the bot configuration, never inline a key (#3216).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricSource {
    pub kind: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    #[serde(default)]
    pub refresh_seconds: i64,
}

impl MetricSource {
    pub(crate) fn manual() -> Self {
        Self {
            kind: SourceKind::Manual,
            expression: None,
            refresh_seconds: DEFAULT_REFRESH_SECONDS,
        }
    }
}

/// Freshness of the last sync, independent of the stored value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Ok,
    Failed,
    Stale,
}

/// Machine codes for a source that could not produce a value. The UI localizes
/// them; no database text and no expression is echoed to a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceError {
    ExpressionEmpty,
    ExpressionTooLong,
    NotSelect,
    SingleStatementOnly,
    UnbalancedParentheses,
    ForbiddenToken,
    ForbiddenTable,
    InlineSecret,
    UnsupportedKind,
    QueryFailed,
    NoRows,
    NotNumeric,
    TooManyColumns,
    OutOfRange,
    /// A sheet/API source was configured but this process has no provider for
    /// it (for example a build without the sheet feature).
    ProviderUnavailable,
    /// The selector or command expression is not in the documented shape.
    InvalidSelector,
    /// The provider did not answer inside the bounded timeout.
    Timeout,
    /// A sheet workbook could not be read (missing, foreign key, parse error).
    SheetUnreadable,
    /// The command ran but answered with an error instead of a value.
    CommandFailed,
}

impl SourceError {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ExpressionEmpty => "source_expression_empty",
            Self::ExpressionTooLong => "source_expression_too_long",
            Self::NotSelect => "source_not_a_select",
            Self::SingleStatementOnly => "source_single_statement_only",
            Self::UnbalancedParentheses => "source_unbalanced_parentheses",
            Self::ForbiddenToken => "source_forbidden_token",
            Self::ForbiddenTable => "source_forbidden_table",
            Self::InlineSecret => "source_inline_secret",
            Self::UnsupportedKind => "source_kind_unsupported",
            Self::QueryFailed => "source_query_failed",
            Self::NoRows => "source_no_rows",
            Self::NotNumeric => "source_value_not_numeric",
            Self::TooManyColumns => "source_too_many_columns",
            Self::OutOfRange => "source_value_out_of_range",
            Self::ProviderUnavailable => "source_provider_unavailable",
            Self::InvalidSelector => "source_selector_invalid",
            Self::Timeout => "source_timeout",
            Self::SheetUnreadable => "source_sheet_unreadable",
            Self::CommandFailed => "source_command_failed",
        }
    }
}

/// Statements and helpers a metric must never reach: they write, take locks,
/// reach the filesystem or expose credentials.
const FORBIDDEN_TOKENS: &[&str] = &[
    "insert",
    "update",
    "delete",
    "merge",
    "truncate",
    "drop",
    "alter",
    "create",
    "grant",
    "revoke",
    "copy",
    "call",
    "execute",
    "prepare",
    "deallocate",
    "vacuum",
    "analyze",
    "reindex",
    "cluster",
    "refresh",
    "discard",
    "listen",
    "notify",
    "load",
    "begin",
    "commit",
    "rollback",
    "savepoint",
    "lock",
    "into",
    "pg_sleep",
    "set_config",
    "pg_read_file",
    "pg_read_binary_file",
    "pg_write_file",
    "pg_ls_dir",
    "pg_stat_file",
    "pg_terminate_backend",
    "pg_cancel_backend",
    "dblink",
    "lo_import",
    "lo_export",
];

/// Schemas and relations outside the bot's business data.
const FORBIDDEN_TABLES: &[&str] = &[
    "pg_shadow",
    "pg_authid",
    "pg_roles",
    "pg_settings",
    "pg_stat_activity",
    "pg_catalog",
    "information_schema",
    "vault",
];

/// `key=value` shapes that would put a credential into `source_config`.
pub(crate) const INLINE_SECRET_MARKERS: &[&str] = &[
    "password=",
    "password =",
    "api_key=",
    "api_key =",
    "apikey=",
    "secret=",
    "secret =",
    "token=",
    "token =",
    "bearer ",
];

/// One sync attempt, newest first when read back from the audit log.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SyncAttempt {
    pub at: DateTime<Utc>,
    pub success: bool,
    pub value: Option<f64>,
    pub error: Option<String>,
}

/// What the attempts add up to: the latest value the source produced plus why
/// the most recent attempt failed, if it did.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SyncSummary {
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub last_success_at: Option<DateTime<Utc>>,
    pub last_value: Option<f64>,
    pub last_error: Option<String>,
}

/// What a client reads. `source` is `None` for a manual key result.
#[derive(Debug, Clone, Serialize)]
pub struct MetricSourceState {
    pub source: Option<MetricSource>,
    pub status: SourceStatus,
    pub current_value: f64,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub last_checked_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
}

/// Detail response: the key result, how it is fed, and how it is pacing.
#[derive(Debug, Clone, Serialize)]
pub struct KeyResultDetail {
    #[serde(flatten)]
    pub entity: KeyResult,
    pub source: MetricSourceState,
    pub pace: Option<super::metric_pace::Pace>,
    pub recent_activity: Vec<ActivityEntry>,
}

/// Validate and normalise a descriptor coming from a request.
pub(crate) fn normalize_source(
    kind: SourceKind,
    expression: Option<String>,
    refresh_seconds: Option<i64>,
) -> Result<MetricSource, SourceError> {
    if !kind.is_resolvable() {
        return Err(SourceError::UnsupportedKind);
    }
    let expression = match kind {
        SourceKind::Sql => {
            let raw = expression.ok_or(SourceError::ExpressionEmpty)?;
            Some(validate_sql_expression(&raw)?)
        }
        SourceKind::Sheet => {
            let raw = expression.ok_or(SourceError::ExpressionEmpty)?;
            Some(super::metric_source_selector::validate_sheet_selector(
                &raw,
            )?)
        }
        SourceKind::ApiCommand => {
            let raw = expression.ok_or(SourceError::ExpressionEmpty)?;
            Some(
                super::metric_source_selector::validate_api_command_expression(&raw)?,
            )
        }
        SourceKind::Manual => None,
    };
    Ok(MetricSource {
        kind,
        expression,
        refresh_seconds: refresh_seconds
            .unwrap_or(DEFAULT_REFRESH_SECONDS)
            .clamp(MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS),
    })
}

/// A metric expression is a single read-only `SELECT` over business data.
pub(crate) fn validate_sql_expression(raw: &str) -> Result<String, SourceError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SourceError::ExpressionEmpty);
    }
    if trimmed.chars().count() > MAX_EXPRESSION_CHARS {
        return Err(SourceError::ExpressionTooLong);
    }
    if trimmed.contains(';') || trimmed.contains("--") || trimmed.contains("/*") {
        return Err(SourceError::SingleStatementOnly);
    }
    if !parentheses_balanced(trimmed) {
        return Err(SourceError::UnbalancedParentheses);
    }
    let lowered = trimmed.to_ascii_lowercase();
    let head: String = lowered
        .chars()
        .take_while(|character| character.is_ascii_alphabetic())
        .collect();
    if head != "select" {
        return Err(SourceError::NotSelect);
    }
    if INLINE_SECRET_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
    {
        return Err(SourceError::InlineSecret);
    }
    for token in lowered
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .filter(|token| !token.is_empty())
    {
        if FORBIDDEN_TOKENS.contains(&token) {
            return Err(SourceError::ForbiddenToken);
        }
        if FORBIDDEN_TABLES.contains(&token) {
            return Err(SourceError::ForbiddenTable);
        }
    }
    Ok(trimmed.to_string())
}

fn parentheses_balanced(sql: &str) -> bool {
    let mut depth: i32 = 0;
    for character in sql.chars() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

/// PostgreSQL returns the scalar as text; a metric must be a finite number.
pub(crate) fn parse_scalar_text(raw: Option<&str>) -> Result<f64, SourceError> {
    let text = raw.ok_or(SourceError::NoRows)?;
    let value = match text.trim() {
        "t" | "true" => 1.0,
        "f" | "false" => 0.0,
        candidate => candidate
            .parse::<f64>()
            .map_err(|_| SourceError::NotNumeric)?,
    };
    if !value.is_finite() {
        return Err(SourceError::OutOfRange);
    }
    Ok(value)
}

/// A failed attempt must not move the number a dashboard shows.
pub(crate) fn value_after_attempt(current: f64, result: &Result<f64, SourceError>) -> f64 {
    match result {
        Ok(value) => *value,
        Err(_) => current,
    }
}

/// Status of the source, derived from the attempts only (pure, so the
/// transitions are testable without a database).
pub(crate) fn summarize_sync(attempts: &[SyncAttempt]) -> SyncSummary {
    let mut summary = SyncSummary::default();
    let mut saw_success = false;
    for attempt in attempts {
        if summary.last_attempt_at.is_none() {
            summary.last_attempt_at = Some(attempt.at);
        }
        if attempt.success {
            if !saw_success {
                saw_success = true;
                summary.last_success_at = Some(attempt.at);
                summary.last_value = attempt.value;
            }
        } else if !saw_success && summary.last_error.is_none() {
            summary.last_error = attempt.error.clone();
        }
    }
    summary
}

pub(crate) fn summary_status(
    summary: &SyncSummary,
    refresh_seconds: i64,
    now: DateTime<Utc>,
) -> SourceStatus {
    let stale_after = refresh_seconds.saturating_mul(2).max(MIN_STALE_SECONDS);
    let Some(last_attempt_at) = summary.last_attempt_at else {
        return SourceStatus::Stale;
    };
    if now.signed_duration_since(last_attempt_at).num_seconds() > stale_after {
        return SourceStatus::Stale;
    }
    if summary.last_error.is_some() {
        return SourceStatus::Failed;
    }
    if summary.last_success_at.is_some() {
        return SourceStatus::Ok;
    }
    SourceStatus::Stale
}

#[cfg(test)]
#[path = "metric_source_tests.rs"]
mod metric_source_tests;
