//! Target-change events for the Weekly Review (#4280).
//!
//! A target revision is its own event, never folded into a check-in or a
//! silent definition edit. Reason and evidence obey the same permitted-viewer
//! rule as the key-result commitment read.

use super::model::*;
use super::store::*;
use super::types::*;
use super::super::*;
use std::collections::HashMap;
use diesel::sql_types::{Array, Bool, Nullable, Text, Uuid as SqlUuid};

const EVENT_IDS_SQL: &str = "SELECT r.id AS id \
    FROM okr_commitment_revisions r \
    JOIN okr_key_results k ON k.id = r.key_result_id \
      AND k.org_id = r.org_id AND k.branch_id = r.branch_id \
    JOIN okr_objectives o ON o.id = k.objective_id \
      AND o.org_id = r.org_id AND o.branch_id = r.branch_id \
    WHERE r.org_id = $1 AND r.branch_id = $2 AND o.archived_at IS NULL \
      AND ($3::boolean OR o.owner_id = ANY($4::uuid[]) \
           OR lower(o.visibility) = 'organization' \
           OR (lower(o.visibility) <> 'private' AND ( \
               (o.team_id IS NULL AND (o.department_id IS NULL OR o.department_id = ANY($5::uuid[]))) \
               OR o.team_id = ANY($5::uuid[]) \
           ))) \
      AND ($6::text IS NULL OR o.period = $6) \
      AND ($7::uuid IS NULL OR k.owner_id = $7 OR o.owner_id = $7) \
      AND ($8::uuid IS NULL OR o.department_id = $8 OR o.team_id = $8) \
    ORDER BY COALESCE(r.approved_at, r.rejected_at, r.proposed_at) DESC, r.revision DESC \
    LIMIT 100";

#[derive(Debug, diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub(crate) fn load_target_change_events(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor: &ActorScope,
    viewer_ids: &[Uuid],
    filters: &super::super::review_types::ReviewFilters,
) -> Result<Vec<TargetChangeEvent>, GoalsError> {
    let readable_units = actor.readable_units();
    let rows = diesel::sql_query(EVENT_IDS_SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Bool, _>(actor.is_admin)
        .bind::<Array<SqlUuid>, _>(viewer_ids.to_vec())
        .bind::<Array<SqlUuid>, _>(readable_units)
        .bind::<Nullable<Text>, _>(filters.period.clone())
        .bind::<Nullable<SqlUuid>, _>(filters.owner)
        .bind::<Nullable<SqlUuid>, _>(filters.team)
        .load::<IdRow>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ordered_ids: Vec<Uuid> = rows.into_iter().map(|row| row.id).collect();
    let records = okr_commitment_revisions::table
        .filter(okr_commitment_revisions::id.eq_any(&ordered_ids))
        .load::<CommitmentRevisionRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let record_by_id: HashMap<Uuid, CommitmentRevisionRecord> = records
        .into_iter()
        .map(|record| (record.id, record))
        .collect();
    let mut key_result_ids: Vec<Uuid> = record_by_id
        .values()
        .map(|record| record.key_result_id)
        .collect();
    key_result_ids.sort_unstable();
    key_result_ids.dedup();
    if key_result_ids.is_empty() {
        return Ok(Vec::new());
    }
    let key_results = okr_key_results::table
        .filter(okr_key_results::id.eq_any(&key_result_ids))
        .load::<KeyResultRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let key_result_map: HashMap<Uuid, KeyResultRecord> = key_results
        .into_iter()
        .map(|record| (record.id, record))
        .collect();
    let mut objective_ids: Vec<Uuid> = key_result_map
        .values()
        .map(|record| record.objective_id)
        .collect();
    objective_ids.sort_unstable();
    objective_ids.dedup();
    let objectives = okr_objectives::table
        .filter(okr_objectives::id.eq_any(&objective_ids))
        .load::<ObjectiveRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let objective_map: HashMap<Uuid, ObjectiveRecord> = objectives
        .into_iter()
        .map(|record| (record.id, record))
        .collect();
    let all_revisions = okr_commitment_revisions::table
        .filter(okr_commitment_revisions::key_result_id.eq_any(&key_result_ids))
        .order(okr_commitment_revisions::revision.asc())
        .load::<CommitmentRevisionRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    let mut revisions_by_key_result: HashMap<Uuid, Vec<CommitmentRevisionRecord>> = HashMap::new();
    for record in all_revisions {
        revisions_by_key_result
            .entry(record.key_result_id)
            .or_default()
            .push(record);
    }
    let mut events = Vec::new();
    for id in ordered_ids {
        let Some(record) = record_by_id.get(&id) else {
            continue;
        };
        let Some(key_result) = key_result_map.get(&record.key_result_id) else {
            continue;
        };
        let Some(objective) = objective_map.get(&key_result.objective_id) else {
            continue;
        };
        let definition = revision_definition(record);
        let previous = revisions_by_key_result
            .get(&record.key_result_id)
            .and_then(|list| {
                list.iter()
                    .filter(|item| item.revision < record.revision && item.status == "approved")
                    .max_by_key(|item| item.revision)
            })
            .map(revision_definition);
        let (target_changed, changed_fields, previous_target, previous_deadline) = match previous {
            Some(before) => (
                target_changed(&before, &definition),
                changed_fields(&before, &definition),
                Some(before.target_value),
                before.deadline,
            ),
            None => (false, Vec::new(), None, None),
        };
        let sensitive = can_view_sensitive(actor, objective, key_result, record);
        events.push(TargetChangeEvent {
            key_result_id: record.key_result_id,
            objective_id: objective.id,
            objective_title: objective.title.clone(),
            key_result_title: key_result.title.clone(),
            revision: record.revision,
            status: record.status.clone(),
            target_changed,
            changed_fields,
            previous_target,
            new_target: definition.target_value,
            previous_deadline,
            new_deadline: definition.deadline,
            reason: if sensitive {
                record.reason.clone()
            } else {
                None
            },
            evidence: if sensitive {
                record.evidence.clone()
            } else {
                None
            },
            sensitive_restricted: !sensitive,
            decided_at: record
                .approved_at
                .or(record.rejected_at)
                .or(Some(record.proposed_at)),
            effective_at: record.effective_at,
        });
    }
    Ok(events)
}
