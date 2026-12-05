//! Objective alignment tree (#3220).
//!
//! `get_alignment` used to load only the objectives with `parent_id IS NULL` and
//! return each one with `children: vec![]`, so a cascaded
//! company → department → team hierarchy reached the client flattened to its
//! roots. The tree is now fetched with a recursive CTE over
//! `okr_objectives.parent_id` — the single-parent model the write path already
//! maintains (`create_objective`, `list_objectives?parent_id=`) — and every
//! parent's progress is the weighted average of its children.
//!
//! `okr_alignments` (the many-to-many alignment model) was dropped in #3231:
//! nothing read it, and `okr_objectives.parent_id` is the single alignment
//! model. Migration `6.9.14-drop-okr-alignments` is the one that removes it.

use super::alignment_tree::build_alignment_forest;
use super::*;
use crate::schema::users;
use diesel::sql_types::{BigInt, Integer, Uuid as SqlUuid};
use std::collections::{HashMap, HashSet};

/// Whole forest for one org/branch, ordered by depth so every root precedes its
/// descendants.
///
/// `path` holds the ids already visited on this branch of the recursion, so a
/// row whose `parent_id` points back into its own ancestry (`A -> B -> A`) is
/// visited once and never again: the query stops instead of looping. `depth`
/// and the `depth < 64` cap are a second guard for corrupted data. Rows whose
/// parent lives in another workspace are treated as roots, so an objective can
/// never disappear from the tree.
pub(crate) const ALIGNMENT_TREE_SQL: &str = r#"
WITH RECURSIVE alignment_tree (id, depth, path) AS (
    SELECT objective.id, 0, ARRAY[objective.id]
    FROM okr_objectives objective
    WHERE objective.org_id = $1
      AND objective.branch_id = $2
      AND objective.archived_at IS NULL
      AND (
        objective.parent_id IS NULL
        OR NOT EXISTS (
            SELECT 1 FROM okr_objectives parent
            WHERE parent.id = objective.parent_id
              AND parent.org_id = $1
              AND parent.branch_id = $2
              AND parent.archived_at IS NULL
        )
      )
  UNION ALL
    SELECT child.id, branch.depth + 1, branch.path || child.id
    FROM okr_objectives child
    JOIN alignment_tree branch ON child.parent_id = branch.id
    WHERE child.org_id = $1
      AND child.branch_id = $2
      AND child.archived_at IS NULL
      AND NOT (child.id = ANY(branch.path))
      AND branch.depth < 64
)
SELECT id, depth FROM alignment_tree ORDER BY depth, id
"#;

/// Counts how often `$2` appears among the ancestors of `$1` (itself included).
/// Used at write time: the edge child → parent is a cycle exactly when the child
/// is already an ancestor of the prospective parent. The `path` guard and the
/// `depth` cap keep the walk finite even when the stored rows already contain a
/// loop.
pub(crate) const ALIGNMENT_CYCLE_SQL: &str = r#"
WITH RECURSIVE ancestors (id, parent_id, depth, path) AS (
    SELECT objective.id, objective.parent_id, 0, ARRAY[objective.id]
    FROM okr_objectives objective
    WHERE objective.id = $1
  UNION ALL
    SELECT parent.id, parent.parent_id, branch.depth + 1, branch.path || parent.id
    FROM okr_objectives parent
    JOIN ancestors branch ON parent.id = branch.parent_id
    WHERE branch.depth < 256
      AND NOT (parent.id = ANY(branch.path))
)
SELECT COUNT(*) AS hits FROM ancestors WHERE id = $2
"#;

#[derive(QueryableByName)]
struct AlignmentRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Integer)]
    depth: i32,
}

#[derive(QueryableByName)]
struct CycleRow {
    #[diesel(sql_type = BigInt)]
    hits: i64,
}

pub async fn get_alignment(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
) -> Result<Json<Vec<AlignmentNode>>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();

    let forest = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        load_alignment_tree(&mut conn, org_id, branch_id)
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    Ok(Json(forest))
}

/// Fetch the forest (recursive CTE), attach key results and owner names in two
/// batched queries, then nest + roll up in [`build_alignment_forest`].
pub(crate) fn load_alignment_tree(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<AlignmentNode>, GoalsError> {
    let rows: Vec<AlignmentRow> = diesel::sql_query(ALIGNMENT_TREE_SQL)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .load(conn)
        .map_err(|e| GoalsError::Database(e.to_string()))?;

    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();

    let deepest = rows.iter().map(|row| row.depth).max().unwrap_or(0);
    if deepest >= 63 {
        log::warn!(
            "alignment tree for branch {branch_id} reached the depth cap ({deepest}); deeper objectives are omitted"
        );
    }

    let records = okr_objectives::table
        .filter(okr_objectives::id.eq_any(ids.clone()))
        .load::<ObjectiveRecord>(conn)
        .map_err(|e| GoalsError::Database(e.to_string()))?;

    let key_result_records = okr_key_results::table
        .filter(okr_key_results::objective_id.eq_any(ids))
        .order(okr_key_results::created_at.asc())
        .load::<KeyResultRecord>(conn)
        .map_err(|e| GoalsError::Database(e.to_string()))?;

    let mut key_results_by_objective: HashMap<Uuid, Vec<KeyResult>> = HashMap::new();
    for record in key_result_records {
        let objective_id = record.objective_id;
        key_results_by_objective
            .entry(objective_id)
            .or_default()
            .push(record_to_key_result(record));
    }

    let owner_names = load_owner_names(conn, &records);

    let mut by_id: HashMap<Uuid, ObjectiveRecord> = records
        .into_iter()
        .map(|record| (record.id, record))
        .collect();

    // `rows` is ordered by depth, so children are inserted after their parent
    // and the forest keeps a stable, hierarchy-first order.
    let seeds: Vec<AlignmentNode> = rows
        .iter()
        .filter_map(|row| by_id.remove(&row.id))
        .map(|record| {
            let mut objective = record_to_objective(record);
            objective.owner_name = owner_names.get(&objective.owner_id).cloned();
            let objective_id = objective.id;
            AlignmentNode {
                key_results: key_results_by_objective
                    .remove(&objective_id)
                    .unwrap_or_default(),
                objective,
                children: Vec::new(),
            }
        })
        .collect();

    Ok(build_alignment_forest(seeds))
}

fn load_owner_names(conn: &mut PgConnection, records: &[ObjectiveRecord]) -> HashMap<Uuid, String> {
    let owner_ids: Vec<Uuid> = records
        .iter()
        .map(|record| record.owner_id)
        .collect::<HashSet<Uuid>>()
        .into_iter()
        .collect();

    match users::table
        .filter(users::id.eq_any(owner_ids))
        .select((users::id, users::username, users::email))
        .load::<(Uuid, String, String)>(conn)
    {
        Ok(rows) => rows
            .into_iter()
            .map(|(id, username, email)| {
                let name = if username.trim().is_empty() {
                    email
                } else {
                    username
                };
                (id, name)
            })
            .collect(),
        Err(error) => {
            log::warn!("alignment owner name query failed: {error}");
            HashMap::new()
        }
    }
}

/// Reject a parent assignment that is not a legal edge of the alignment tree.
///
/// Called before every insert/update that carries a `parent_id`, so
/// "A → B → A" fails with a 400 instead of being stored and hanging a later
/// read.
pub(crate) fn ensure_parent_assignment(
    conn: &mut PgConnection,
    parent_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    child_id: Uuid,
) -> Result<(), GoalsError> {
    if parent_id == child_id {
        return Err(GoalsError::Validation(
            "an objective cannot be its own parent".to_string(),
        ));
    }

    let parent = okr_objectives::table
        .find(parent_id)
        .select((
            okr_objectives::org_id,
            okr_objectives::branch_id,
            okr_objectives::archived_at,
        ))
        .first::<(Uuid, Uuid, Option<DateTime<Utc>>)>(conn)
        .optional()
        .map_err(|e| GoalsError::Database(e.to_string()))?;

    let (parent_org, parent_branch, parent_archived) = match parent {
        Some(row) => row,
        None => {
            return Err(GoalsError::NotFound(
                "parent objective not found".to_string(),
            ))
        }
    };

    if parent_org != org_id || parent_branch != branch_id {
        return Err(GoalsError::Validation(
            "parent objective belongs to another workspace".to_string(),
        ));
    }
    // #3249 — an archived objective is read-only and cannot gain an active
    // child by a re-parent either.
    if parent_archived.is_some() {
        return Err(GoalsError::ArchivedParent {
            objective_id: child_id,
            parent_id,
        });
    }

    let cycle = diesel::sql_query(ALIGNMENT_CYCLE_SQL)
        .bind::<SqlUuid, _>(parent_id)
        .bind::<SqlUuid, _>(child_id)
        .get_result::<CycleRow>(conn)
        .map_err(|e| GoalsError::Database(e.to_string()))?
        .hits
        > 0;

    if cycle {
        return Err(GoalsError::Validation(
            "objective alignment would create a cycle".to_string(),
        ));
    }

    Ok(())
}
