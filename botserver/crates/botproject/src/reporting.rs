//! #4279 — reproducible earned-value reporting snapshots and permission-checked
//! performance-measure publications for Goals.
//!
//! A snapshot is pure over the project revision, status/reporting date,
//! approved baseline revision, currency and method, so exporting it again for
//! the same inputs reproduces the same `snapshot_id` and figures. Publishing a
//! measure stores the figure with that revision and reporting date on the
//! project; a later baseline or actuals change never rewrites it.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::tracking::EarnedValueReport;

pub const PERFORMANCE_MEASURES: &[&str] = &[
    "bac", "pv", "ev", "ac", "sv", "cv", "spi", "cpi", "eac", "etc", "vac",
];

/// One explicitly selected performance measure captured in a reporting
/// snapshot. Undefined derived measures keep the reason instead of inventing a
/// number.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReportedPerformanceMeasure {
    pub measure: String,
    pub label: String,
    pub value: Option<f64>,
    pub unit: String,
    pub reason: Option<String>,
}

/// Reproducible reporting snapshot: inputs (project revision, reporting date,
/// approved baseline revision, currency, method) plus the full earned-value
/// report and the selected measures.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportingSnapshot {
    pub snapshot_id: String,
    pub project_id: Uuid,
    pub project_name: String,
    pub project_revision: u64,
    pub reporting_date: NaiveDate,
    pub status_date: Option<NaiveDate>,
    pub baseline_slot: u8,
    pub baseline_slot_name: String,
    pub baseline_revision: Option<u32>,
    pub baseline_approved_by: Option<String>,
    pub baseline_approved_at: Option<DateTime<Utc>>,
    pub currency: String,
    pub method: String,
    pub selected_measures: Vec<String>,
    pub measures: Vec<ReportedPerformanceMeasure>,
    pub report: EarnedValueReport,
}

/// A performance measure published to Goals. The project revision and
/// reporting date are stored with the value so historical publications remain
/// readable after the baseline or status date changes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublishedPerformanceMeasure {
    pub publication_id: Uuid,
    pub snapshot_id: String,
    pub project_id: Uuid,
    pub project_revision: u64,
    pub reporting_date: NaiveDate,
    pub baseline_slot: u8,
    pub baseline_revision: Option<u32>,
    pub method: String,
    pub currency: String,
    pub measure: String,
    pub value: f64,
    pub unit: String,
    pub goal_key_result_id: Option<Uuid>,
    pub published_by: Option<Uuid>,
    pub published_at: DateTime<Utc>,
}

/// Canonicalize a selected measure name. Rejects anything that is not an
/// explicit earned-value performance measure.
pub fn normalize_measure(raw: &str) -> Result<String, String> {
    let lowered = raw.trim().to_ascii_lowercase().replace('-', "_").replace(' ', "_");
    let canonical = match lowered.as_str() {
        "bac" | "budget_at_completion" => "bac",
        "pv" | "planned_value" => "pv",
        "ev" | "earned_value" => "ev",
        "ac" | "actual_cost" => "ac",
        "sv" | "schedule_variance" => "sv",
        "cv" | "cost_variance" => "cv",
        "spi" | "schedule_performance_index" => "spi",
        "cpi" | "cost_performance_index" => "cpi",
        "eac" | "estimate_at_completion" => "eac",
        "etc" | "estimate_to_complete" => "etc",
        "vac" | "variance_at_completion" => "vac",
        _ => {
            return Err(format!(
                "Unknown earned-value performance measure '{raw}'. Choose from: {}.",
                PERFORMANCE_MEASURES.join(", ")
            ));
        }
    };
    Ok(canonical.to_string())
}

/// Parse a comma-separated `measures=` query value. Empty means all standard
/// measures for a snapshot export; callers that publish to Goals require an
/// explicitly selected, non-empty list.
pub fn parse_measure_selection(raw: Option<&str>) -> Result<Vec<String>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let measure = normalize_measure(trimmed)?;
        if !out.contains(&measure) {
            out.push(measure);
        }
    }
    Ok(out)
}

fn measure_label(measure: &str) -> &'static str {
    match measure {
        "bac" => "Budget at completion",
        "pv" => "Planned value",
        "ev" => "Earned value",
        "ac" => "Actual cost",
        "sv" => "Schedule variance (cost units)",
        "cv" => "Cost variance",
        "spi" => "Schedule performance index",
        "cpi" => "Cost performance index",
        "eac" => "Estimate at completion (constant CPI)",
        "etc" => "Estimate to complete",
        "vac" => "Variance at completion",
        _ => "Performance measure",
    }
}

fn measure_unit(measure: &str, currency: &str) -> String {
    match measure {
        "spi" | "cpi" => "ratio".to_string(),
        _ => currency.to_string(),
    }
}

fn report_measure(report: &EarnedValueReport, measure: &str) -> ReportedPerformanceMeasure {
    let totals = &report.totals;
    let (value, reason) = match measure {
        "bac" => (Some(totals.budget_at_completion), None),
        "pv" => (Some(totals.planned_value), None),
        "ev" => (Some(totals.earned_value), None),
        "ac" => (Some(totals.actual_cost), None),
        "sv" => (Some(totals.schedule_variance), None),
        "cv" => (Some(totals.cost_variance), None),
        "spi" => (totals.spi.value, totals.spi.reason.clone()),
        "cpi" => (totals.cpi.value, totals.cpi.reason.clone()),
        "eac" => (totals.eac.value, totals.eac.reason.clone()),
        "etc" => (totals.etc.value, totals.etc.reason.clone()),
        "vac" => (totals.vac.value, totals.vac.reason.clone()),
        _ => (None, Some("Unknown performance measure".to_string())),
    };
    let value = value.filter(|number| number.is_finite());
    let reason = if value.is_none() {
        reason.or_else(|| Some("Result is not a finite number".to_string()))
    } else {
        None
    };
    ReportedPerformanceMeasure {
        measure: measure.to_string(),
        label: measure_label(measure).to_string(),
        value,
        unit: measure_unit(measure, &report.currency),
        reason,
    }
}

/// Stable id derived only from the snapshot inputs; exporting the same
/// revision/status/baseline/method twice yields the same id.
pub fn snapshot_id(report: &EarnedValueReport) -> String {
    let baseline = report
        .baseline_revision
        .map(|revision| format!("r{revision}"))
        .unwrap_or_else(|| "none".to_string());
    format!(
        "evm:{}:project-r{}:{}:slot{}:baseline-{}:{}:{}",
        report.project_id,
        report.project_revision,
        report.reporting_date,
        report.baseline_slot,
        baseline,
        report.method,
        report.currency
    )
}

/// Build the reproducible snapshot for an earned-value report.
pub fn build_reporting_snapshot(
    project: &crate::Project,
    report: &EarnedValueReport,
    selected_measures: &[String],
) -> Result<ReportingSnapshot, String> {
    let mut selected = Vec::new();
    if selected_measures.is_empty() {
        selected.extend(PERFORMANCE_MEASURES.iter().map(|value| (*value).to_string()));
    } else {
        for raw in selected_measures {
            let measure = normalize_measure(raw)?;
            if !selected.contains(&measure) {
                selected.push(measure);
            }
        }
    }
    let measures = selected
        .iter()
        .map(|measure| report_measure(report, measure))
        .collect::<Vec<_>>();
    Ok(ReportingSnapshot {
        snapshot_id: snapshot_id(report),
        project_id: project.id,
        project_name: project.name.clone(),
        project_revision: report.project_revision,
        reporting_date: report.reporting_date,
        status_date: report.status_date,
        baseline_slot: report.baseline_slot,
        baseline_slot_name: report.baseline_slot_name.clone(),
        baseline_revision: report.baseline_revision,
        baseline_approved_by: report.baseline_approved_by.clone(),
        baseline_approved_at: report.baseline_approved_at,
        currency: report.currency.clone(),
        method: report.method.clone(),
        selected_measures: selected,
        measures,
        report: report.clone(),
    })
}

/// Export the snapshot as stable pretty JSON (deterministic field order).
pub fn export_reporting_snapshot_json(snapshot: &ReportingSnapshot) -> Result<String, String> {
    serde_json::to_string_pretty(snapshot)
        .map_err(|error| format!("Could not serialize the reporting snapshot: {error}"))
}

/// Publish explicitly selected, defined performance measures to Goals. The
/// caller must have already checked cost visibility and write permission. Each
/// publication records the project revision, reporting date, approved baseline
/// revision and value it was computed from and is never rewritten by a later
/// baseline change.
pub fn publish_performance_measures(
    project: &mut crate::Project,
    report: &EarnedValueReport,
    selected_measures: &[String],
    goal_key_result_id: Option<Uuid>,
    published_by: Option<Uuid>,
    published_at: DateTime<Utc>,
) -> Result<Vec<PublishedPerformanceMeasure>, String> {
    if selected_measures.is_empty() {
        return Err("Select at least one performance measure to publish to Goals.".to_string());
    }
    let snapshot = build_reporting_snapshot(project, report, selected_measures)?;
    let mut published = Vec::new();
    for measure in &snapshot.measures {
        let Some(value) = measure.value.filter(|value| value.is_finite()) else {
            return Err(format!(
                "Measure {} is undefined: {}",
                measure.measure,
                measure
                    .reason
                    .clone()
                    .unwrap_or_else(|| "no numeric value".to_string())
            ));
        };
        published.push(PublishedPerformanceMeasure {
            publication_id: Uuid::new_v4(),
            snapshot_id: snapshot.snapshot_id.clone(),
            project_id: project.id,
            project_revision: report.project_revision,
            reporting_date: report.reporting_date,
            baseline_slot: report.baseline_slot,
            baseline_revision: report.baseline_revision,
            method: report.method.clone(),
            currency: report.currency.clone(),
            measure: measure.measure.clone(),
            value,
            unit: measure.unit.clone(),
            goal_key_result_id,
            published_by,
            published_at,
        });
    }
    project.reporting_publications.extend(published.iter().cloned());
    Ok(published)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_names_normalize_and_unknown_ones_are_rejected() {
        assert_eq!(normalize_measure("SPI"), Ok("spi".to_string()));
        assert_eq!(
            normalize_measure("schedule_variance"),
            Ok("sv".to_string())
        );
        assert!(normalize_measure("anything").is_err());
    }

    #[test]
    fn query_selection_is_explicit_and_deduplicated() {
        let parsed = parse_measure_selection(Some("cpi, ev,CPI"));
        assert_eq!(
            parsed,
            Ok(vec!["cpi".to_string(), "ev".to_string()])
        );
        assert!(parse_measure_selection(Some("bogus")).is_err());
    }
}
