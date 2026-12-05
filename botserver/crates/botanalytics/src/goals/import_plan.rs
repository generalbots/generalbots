//! Goals import planner (#3214).
//!
//! Turning a parsed document into writes is a pure function: it validates each
//! row, decides `created`/`updated`/`unchanged` by comparing against a snapshot
//! of the stored goals, and resolves owners, parents and key results. The
//! handler only loads the snapshot, calls this, and — unless it is a dry run —
//! hands `plan.writes` to `import_apply.rs`.
//!
//! A row with an error is reported and skipped; every valid row of the same
//! file is still planned, and a dry run never produces a write.

use super::import_model::{
    grade_changed, key_result_changed, objective_changed, CheckInMatch, ImportWrite,
    ObjectiveMatch, ResolvedCheckIn, ResolvedGrade, ResolvedKeyResult, ResolvedObjective,
};
use super::import_parse::{normalise_key_text, objective_source_key};
use super::import_plan_links::{resolve_parent, unique_title_ids};
use super::import_plan_rows::{prepare_row, PreparedCheckIn, PreparedRow};
use super::import_types::{
    ImportFormat, ImportReport, ImportRowReport, ImportSummary, ParsedDocument,
};
use super::*;
use std::collections::HashMap;

/// One row's verdict plus the ids/counts it produced.
pub(crate) struct PlannedRow {
    pub row: usize,
    pub objective: String,
    pub period: Option<String>,
    pub action: String,
    pub objective_id: Option<Uuid>,
    pub errors: Vec<String>,
    pub key_results_created: usize,
    pub key_results_updated: usize,
    pub check_ins_created: usize,
}

/// Everything an import decided. `writes` is empty for a dry run, so a caller
/// cannot commit by accident.
pub(crate) struct ImportPlan {
    pub rows: Vec<PlannedRow>,
    pub writes: Vec<ImportWrite>,
    pub summary: ImportSummary,
    pub dry_run: bool,
}

impl ImportPlan {
    pub(crate) fn report(&self, batch_id: Option<Uuid>, format: ImportFormat) -> ImportReport {
        ImportReport {
            batch_id,
            undo_token: batch_id,
            dry_run: self.dry_run,
            format: format.as_str().to_string(),
            summary: self.summary.clone(),
            rows: self
                .rows
                .iter()
                .map(|row| ImportRowReport {
                    row: row.row,
                    objective: row.objective.clone(),
                    period: row.period.clone(),
                    action: row.action.clone(),
                    objective_id: row.objective_id,
                    errors: row.errors.clone(),
                    key_results_created: row.key_results_created,
                    key_results_updated: row.key_results_updated,
                    check_ins_created: row.check_ins_created,
                })
                .collect(),
        }
    }
}

/// Ids recorded by a batch that still exist — the only rows an undo deletes,
/// so a later hand-made objective is never touched by an old import token.
pub(crate) fn undo_targets(created: &[Uuid], present: &[Uuid]) -> Vec<Uuid> {
    created
        .iter()
        .copied()
        .filter(|id| present.contains(id))
        .collect()
}

/// Whether a stored check-in is the same history row as the imported one
/// (#3255). With an instant, both the value and the instant must match; a row
/// without one is identified by its value alone.
fn history_contains(stored: &[CheckInMatch], prepared: &PreparedCheckIn) -> bool {
    stored.iter().any(|existing| {
        (existing.new_value - prepared.new_value).abs() < 1e-9
            && (!prepared.created_at_provided || existing.created_at == prepared.created_at)
    })
}

/// The check-ins this import must write: every history row of a new key
/// result, and only the unseen history rows of an existing one. The legacy
/// single `check_in` (`advance_current`) keeps its documented meaning — it is
/// recorded when the key result is created, never on an update.
fn planned_check_ins<'a>(
    prepared: &'a [PreparedCheckIn],
    existing: Option<&[CheckInMatch]>,
) -> Vec<&'a PreparedCheckIn> {
    match existing {
        None => prepared.iter().collect(),
        Some(stored) => prepared
            .iter()
            .filter(|check_in| !check_in.advance_current && !history_contains(stored, check_in))
            .collect(),
    }
}

/// Report a row that failed validation without planning any write for it.
fn failed_row(row: &PreparedRow) -> PlannedRow {
    PlannedRow {
        row: row.row,
        objective: row.title.clone(),
        period: if row.period.is_empty() {
            None
        } else {
            Some(row.period.clone())
        },
        action: "error".to_string(),
        objective_id: None,
        errors: row.errors.clone(),
        key_results_created: 0,
        key_results_updated: 0,
        check_ins_created: 0,
    }
}

pub(crate) fn plan_import(
    document: &ParsedDocument,
    existing: &[ObjectiveMatch],
    owners: &HashMap<String, Uuid>,
    default_owner: Uuid,
    is_admin: bool,
    dry_run: bool,
) -> ImportPlan {
    let mut issues_by_row: HashMap<usize, Vec<String>> = HashMap::new();
    for issue in &document.issues {
        issues_by_row
            .entry(issue.row)
            .or_default()
            .push(issue.message.clone());
    }
    let rows: Vec<PreparedRow> = document
        .objectives
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let row = input.row.unwrap_or(index + 1).max(1);
            let issues = issues_by_row.remove(&row).unwrap_or_default();
            prepare_row(
                input,
                row,
                existing,
                owners,
                default_owner,
                is_admin,
                issues,
            )
        })
        .collect();

    let mut content_ids: HashMap<String, Uuid> = HashMap::new();
    let mut external_ids: HashMap<String, Uuid> = HashMap::new();
    for row in rows.iter().filter(|row| row.errors.is_empty()) {
        if !row.period.is_empty() {
            content_ids.insert(objective_source_key(None, &row.title, &row.period), row.id);
        }
        if let Some(external_id) = row.external_id.as_deref() {
            external_ids.insert(normalise_key_text(external_id), row.id);
        }
    }
    let title_ids = unique_title_ids(&rows, existing);
    let existing_ids: Vec<Uuid> = existing.iter().map(|stored| stored.id).collect();

    let mut writes: Vec<ImportWrite> = Vec::new();
    let mut planned: Vec<PlannedRow> = Vec::with_capacity(rows.len());
    for row in rows {
        if !row.errors.is_empty() {
            planned.push(failed_row(&row));
            continue;
        }
        let parent_raw = row.parent_ref.clone();
        let parent_id = match parent_raw.as_deref() {
            Some(raw) => match resolve_parent(
                raw,
                &row.period,
                &content_ids,
                &external_ids,
                &title_ids,
                &existing_ids,
            ) {
                Ok(id) if id == row.id => {
                    let mut row = row;
                    row.errors
                        .push("an objective cannot be its own parent".to_string());
                    planned.push(failed_row(&row));
                    continue;
                }
                Ok(id) => Some(id),
                Err(message) => {
                    let mut row = row;
                    row.errors.push(message);
                    planned.push(failed_row(&row));
                    continue;
                }
            },
            None => None,
        };
        let objective = ResolvedObjective {
            id: row.id,
            title: row.title.clone(),
            description: row.description.clone(),
            period: row.period.clone(),
            // #3255 — an imported export keeps the stored grading window;
            // a hand-written row still derives it from the period.
            period_start: row.period_start,
            period_end: row.period_end,
            owner_id: row.owner_id,
            parent_id,
            status: row.status.clone(),
            visibility: row.visibility.clone(),
            weight: row.weight,
            external_id: row.external_id.clone(),
        };
        let mut key_results_created = 0;
        let mut key_results_updated = 0;
        let mut check_ins_created = 0;
        for key_result in &row.key_results {
            let resolved = ResolvedKeyResult {
                id: key_result.id,
                objective_id: row.id,
                title: key_result.title.clone(),
                description: key_result.description.clone(),
                metric_type: key_result.metric_type.clone(),
                start_value: key_result.start_value,
                target_value: key_result.target_value,
                current_value: key_result.current_value,
                unit: key_result.unit.clone(),
                weight: key_result.weight,
                due_date: key_result.due_date,
                status: key_result.status.clone(),
                scoring_type: key_result.scoring_type.clone(),
                external_id: key_result.external_id.clone(),
            };
            match &key_result.existing {
                None => {
                    key_results_created += 1;
                    if !dry_run {
                        writes.push(ImportWrite::CreateKeyResult(resolved));
                    }
                }
                Some(stored) => {
                    if key_result_changed(&resolved, stored) {
                        key_results_updated += 1;
                        if !dry_run {
                            writes.push(ImportWrite::UpdateKeyResult(resolved));
                        }
                    }
                }
            }
            let history = planned_check_ins(
                &key_result.check_ins,
                key_result
                    .existing
                    .as_ref()
                    .map(|stored| stored.check_ins.as_slice()),
            );
            check_ins_created += history.len();
            if !dry_run {
                for check_in in history {
                    writes.push(ImportWrite::CreateCheckIn(ResolvedCheckIn {
                        id: Uuid::new_v4(),
                        key_result_id: key_result.id,
                        objective_id: row.id,
                        previous_value: check_in.previous_value.or(if check_in.advance_current {
                            Some(key_result.start_value)
                        } else {
                            None
                        }),
                        new_value: check_in.new_value,
                        note: check_in.note.clone(),
                        confidence: check_in.confidence.clone(),
                        blockers: check_in.blockers.clone(),
                        source: check_in.source.clone(),
                        created_at: check_in.created_at,
                        advance_current: check_in.advance_current,
                    }));
                }
            }
        }
        let override_present = row.score_override.is_some() || row.status_override.is_some();
        let override_changed = override_present
            && match &row.existing {
                Some(stored) => {
                    grade_changed(row.score_override, row.status_override.as_deref(), stored)
                }
                None => true,
            };
        if override_changed && !dry_run {
            writes.push(ImportWrite::SaveGrade(ResolvedGrade {
                objective_id: row.id,
                period: row.period.clone(),
                score_override: row.score_override.map(f64::from),
                status_override: row.status_override.clone(),
            }));
        }
        let (action, objective_id) = match &row.existing {
            None => {
                if !dry_run {
                    writes.push(ImportWrite::CreateObjective(objective));
                }
                // A dry run has not created the row, so it must not advertise
                // an id that does not exist yet.
                ("created", if dry_run { None } else { Some(row.id) })
            }
            Some(stored) if objective_changed(&objective, stored) => {
                if !dry_run {
                    writes.push(ImportWrite::UpdateObjective(objective));
                }
                ("updated", Some(row.id))
            }
            Some(_) => ("unchanged", Some(row.id)),
        };
        planned.push(PlannedRow {
            row: row.row,
            objective: row.title.clone(),
            period: Some(row.period.clone()),
            action: action.to_string(),
            objective_id,
            errors: Vec::new(),
            key_results_created,
            key_results_updated,
            check_ins_created,
        });
    }

    let mut summary = ImportSummary::default();
    for row in &planned {
        match row.action.as_str() {
            "created" => summary.created += 1,
            "updated" => summary.updated += 1,
            "unchanged" => summary.unchanged += 1,
            _ => summary.errors += 1,
        }
        summary.key_results_created += row.key_results_created;
        summary.key_results_updated += row.key_results_updated;
        summary.check_ins_created += row.check_ins_created;
    }
    if !dry_run {
        summary.writes = writes.len();
    }
    ImportPlan {
        rows: planned,
        writes,
        summary,
        dry_run,
    }
}
