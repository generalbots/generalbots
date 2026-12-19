//! Approval preview of a proposed commitment revision (#4280).
//!
//! Loads the current objective grade, the affected parent rollup, due dates,
//! linked project/milestone records and the reporting impact. Nothing here
//! writes: the same pure preview is stored on the revision and recomputed for
//! reads, so a pending revision never moves the active score.

use super::model::*;
use super::store::*;
use super::types::*;
use super::super::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};

#[derive(Debug, diesel::QueryableByName)]
struct LinkRow {
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    title: String,
}

const MILESTONE_LINKS_SQL: &str = "SELECT DISTINCT kind, id, title FROM ( \
        SELECT source_kind AS kind, source_id AS id, source_title AS title \
          FROM entity_links \
         WHERE org_id = $1 AND target_kind = 'goal' AND target_id = $2 \
        UNION ALL \
        SELECT target_kind, target_id, target_title \
          FROM entity_links \
         WHERE org_id = $1 AND source_kind = 'goal' AND source_id = $2 \
        UNION ALL \
        SELECT source_kind, source_id, source_title \
          FROM entity_links \
         WHERE org_id = $1 AND target_kind = 'key_result' AND target_id = $3 \
        UNION ALL \
        SELECT target_kind, target_id, target_title \
          FROM entity_links \
         WHERE org_id = $1 AND source_kind = 'key_result' AND source_id = $3 \
    ) links \
    WHERE kind IN ('project', 'task', 'milestone', 'document', 'sheet') \
    ORDER BY kind, id LIMIT 100";

const LINKED_MILESTONES_SQL: &str = "SELECT 'milestone' AS kind, l.milestone_id::text AS id, \
        COALESCE(l.acceptance_criteria, l.measurement_mode::text, 'milestone') AS title \
    FROM goal_milestone_links l \
    WHERE l.org_id = $1 AND l.key_result_id = $2 AND l.active = TRUE \
    ORDER BY id LIMIT 50";

pub(crate) fn load_milestone_links(
    conn: &mut PgConnection,
    org_id: Uuid,
    objective_id: Uuid,
    key_result_id: Uuid,
) -> Result<Vec<MilestoneLinkPreview>, GoalsError> {
    let objective = objective_id.to_string();
    let key_result = key_result_id.to_string();
    let rows = diesel::sql_query(MILESTONE_LINKS_SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<Text, _>(objective)
        .bind::<Text, _>(key_result)
        .load::<LinkRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let mut links: Vec<MilestoneLinkPreview> = rows
        .into_iter()
        .map(|row| MilestoneLinkPreview {
            kind: row.kind,
            id: row.id,
            title: row.title,
        })
        .collect();
    match diesel::sql_query(LINKED_MILESTONES_SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(key_result_id)
        .load::<LinkRow>(conn)
    {
        Ok(rows) => {
            links.extend(rows.into_iter().map(|row| MilestoneLinkPreview {
                kind: row.kind,
                id: row.id,
                title: row.title,
            }));
        }
        Err(error) => {
            log::warn!("goals commitments: milestone link preview unavailable: {error}");
        }
    }
    Ok(links)
}

fn weighted_progress(children: &[(Uuid, f32, f32)], replacement_id: Uuid, replacement: f32) -> Option<f32> {
    let mut weighted = 0.0_f64;
    let mut total = 0.0_f64;
    for (id, progress, weight) in children {
        let progress = if *id == replacement_id {
            replacement
        } else {
            *progress
        };
        let weight = if *weight > 0.0 { f64::from(*weight) } else { 1.0 };
        weighted += f64::from(progress) * weight;
        total += weight;
    }
    if total <= 0.0 {
        None
    } else {
        Some((weighted / total) as f32)
    }
}

fn parent_rollup(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective: &ObjectiveRecord,
    before_score: f32,
    after_score: f32,
) -> Result<Option<ParentRollupPreview>, GoalsError> {
    let Some(parent_id) = objective.parent_id else {
        return Ok(None);
    };
    let parent = okr_objectives::table
        .find(parent_id)
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .first::<ObjectiveRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let Some(parent) = parent else {
        return Ok(None);
    };
    let children = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::parent_id.eq(parent.id))
        .load::<ObjectiveRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let tuples: Vec<(Uuid, f32, f32)> = children
        .into_iter()
        .map(|child| {
            (
                child.id,
                child.progress.to_f32().unwrap_or(0.0),
                decimal_f32(&child.weight),
            )
        })
        .collect();
    let before_progress = weighted_progress(&tuples, objective.id, before_score * 100.0);
    let after_progress = weighted_progress(&tuples, objective.id, after_score * 100.0);
    let (Some(before_progress), Some(after_progress)) = (before_progress, after_progress) else {
        return Ok(None);
    };
    Ok(Some(ParentRollupPreview {
        parent_id: parent.id,
        parent_title: parent.title,
        before_score: round_score(f64::from(before_progress) / 100.0),
        after_score: round_score(f64::from(after_progress) / 100.0),
        before_progress,
        after_progress,
    }))
}

pub(crate) fn compute_preview(
    conn: &mut PgConnection,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
    original: Option<&CommitmentDefinition>,
    approved: Option<&CommitmentDefinition>,
    proposed: &CommitmentDefinition,
    today: NaiveDate,
) -> Result<CommitmentPreview, GoalsError> {
    let key_results = super::super::grade_store::load_objective_key_results(
        conn,
        objective.org_id,
        objective.branch_id,
        objective.id,
    )?;
    let grade = super::super::grade_store::load_grade(
        conn,
        objective.org_id,
        objective.branch_id,
        objective.id,
        &objective.period,
    )?;
    let before_view =
        super::super::grade_store::grade_view(objective, &key_results, grade.as_ref(), today);
    let proposed_key_result = apply_definition_to_record(key_result, proposed);
    let proposed_results: Vec<KeyResultRecord> = key_results
        .iter()
        .map(|item| {
            if item.id == key_result.id {
                proposed_key_result.clone()
            } else {
                item.clone()
            }
        })
        .collect();
    let after_view = super::super::grade_store::grade_view(
        objective,
        &proposed_results,
        grade.as_ref(),
        today,
    );
    let current_value = decimal_f64(&key_result.current_value);
    let (original_score, approved_score, proposed_score, measurement_improvement, _) =
        definition_scores(
            original,
            approved,
            Some(proposed),
            current_value,
            None,
        );
    let target_change_effect =
        round_effect(f64::from(proposed_score) - f64::from(approved_score));
    let parent = parent_rollup(
        conn,
        objective.org_id,
        objective.branch_id,
        objective,
        before_view.score,
        after_view.score,
    )?;
    let milestone_links = load_milestone_links(
        conn,
        objective.org_id,
        objective.id,
        key_result.id,
    )?;
    let manual_override = grade.as_ref().and_then(|record| record.score_override());
    let manual_status_override = grade
        .as_ref()
        .map(|record| record.status_override.is_some())
        .unwrap_or(false);
    let pinned_grade = grade.as_ref().and_then(|record| record.pinned_grade());
    let period_closed = super::super::grade_status::period_ended(objective.period_end, today);
    let reporting_impact = ReportingImpact {
        period: objective.period.clone(),
        period_closed,
        grade_before: before_view.score,
        grade_after: after_view.score,
        historical_grade: before_view.grade,
        pinned_grade,
        manual_override,
        manual_override_reason: grade.as_ref().and_then(|record| record.override_reason.clone()),
        manual_override_preserved: manual_override.is_some() || manual_status_override,
        historical_report_preserved: true,
    };
    let due_dates = DueDateImpact {
        current_due_date: key_result.due_date,
        proposed_due_date: proposed.deadline,
        changed: key_result.due_date != proposed.deadline,
        milestone_links: milestone_links.clone(),
    };
    Ok(CommitmentPreview {
        original_definition: original.cloned(),
        approved_definition: approved.cloned(),
        proposed_definition: proposed.clone(),
        original_score,
        approved_score,
        proposed_score,
        target_change_effect,
        measurement_improvement,
        grade_under_original: before_view.score,
        grade_under_proposed: after_view.score,
        derived_under_original: before_view.derived_score,
        derived_under_proposed: after_view.derived_score,
        parent_rollup: parent,
        due_dates,
        milestone_links,
        reporting_impact,
    })
}
