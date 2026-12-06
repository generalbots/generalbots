//! Pure rules of the goals export (#3255).
//!
//! Split from the handler so the tenant boundary, the visibility rule, the
//! period filter and the archive filter are testable without a database:
//!
//! * [`objective_in_export_scope`] is the only gate a row passes before it can
//!   appear in a file. It checks org/branch equality first — a row from another
//!   tenant can never be exported even if it reaches the query result.
//! * [`owner_identifier`] keeps the owner column to what the app already shows
//!   (username, or the e-mail only when the username is empty). No other
//!   account data is exported.
//! * [`period_matches`] accepts the canonical `q4-2026` and the legacy `Q4`
//!   spelling, the same pair the objectives list matches.

use super::export_types::{ExportScope, ExportScopeInfo};
use super::import_parse::normalise_period;
use super::list_objectives::legacy_period_alias;
use super::*;

/// Whether one stored objective belongs in the exported set. The tenant gate
/// runs first; the visibility gate is the same unit-aware rule the list and the
/// dashboard use (#3251), so an export can never widen what a read shows.
pub(crate) fn objective_in_export_scope(
    record: &ObjectiveRecord,
    scope: ExportScope,
    viewer_ids: &[Uuid],
    period: Option<&str>,
    include_archived: bool,
    org_id: Uuid,
    branch_id: Uuid,
    actor: &ActorScope,
) -> bool {
    // Tenant boundary first: no other org or workspace row is ever exportable.
    if record.org_id != org_id || record.branch_id != branch_id {
        return false;
    }
    if record.archived_at.is_some() && !include_archived {
        return false;
    }
    if let Some(period) = period {
        if !period_matches(&record.period, period) {
            return false;
        }
    }
    match scope {
        // An admin asking for the visible set still sees the same rows as any
        // colleague; only `organization` widens it (and only for an admin).
        ExportScope::Visible => objective_visible_in_scope(
            actor,
            &record.visibility,
            record.owner_id,
            record.department_id,
            record.team_id,
            viewer_ids,
        ),
        ExportScope::Organization => true,
    }
}

/// Canonical or legacy period comparison.
pub(crate) fn period_matches(stored: &str, requested: &str) -> bool {
    let requested = requested.trim();
    if stored.eq_ignore_ascii_case(requested) {
        return true;
    }
    match normalise_period(requested) {
        Ok(canonical) => {
            stored.eq_ignore_ascii_case(&canonical)
                || legacy_period_alias(&canonical)
                    .is_some_and(|legacy| stored.eq_ignore_ascii_case(&legacy))
        }
        // A bare unit (`Q4`) is how the oldest rows spelled the period, so a
        // filter in that spelling still has to find the canonical row.
        Err(_) => {
            legacy_period_alias(stored).is_some_and(|legacy| legacy.eq_ignore_ascii_case(requested))
        }
    }
}

/// Owner identifier exactly as the goals list displays it.
pub(crate) fn owner_identifier(username: &str, email: Option<&str>) -> Option<String> {
    let username = username.trim();
    if !username.is_empty() {
        return Some(username.to_string());
    }
    email
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(str::to_string)
}

/// `attachment` filename. The period is sanitized so a crafted query value can
/// never inject a path or a quote into `Content-Disposition`.
pub(crate) fn export_file_name(scope: &ExportScopeInfo, format: &str) -> String {
    let period = scope
        .period
        .as_deref()
        .map(|period| {
            let cleaned: String = period
                .chars()
                .filter(|character| {
                    character.is_ascii_alphanumeric() || *character == '-' || *character == '_'
                })
                .take(24)
                .collect();
            if cleaned.is_empty() {
                "all".to_string()
            } else {
                cleaned
            }
        })
        .unwrap_or_else(|| "all".to_string());
    let day = scope_dated_stamp();
    format!("goals-{period}-{day}.{format}")
}

/// The export stamp in the filename. Kept apart so tests can assert the shape
/// without depending on the wall clock inside the filename helper.
fn scope_dated_stamp() -> String {
    Utc::now().format("%Y%m%d").to_string()
}
