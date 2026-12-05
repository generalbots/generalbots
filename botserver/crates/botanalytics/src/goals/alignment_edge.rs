//! Alignment edge guard for the objective tree (#3220, #3251).
//!
//! Split out of `alignment.rs` when the hierarchy rules landed: the read side
//! (recursive CTE, batched owner/key-result reads, nesting) and the write-side
//! edge guard are different concerns, and this keeps both files small.
//!
//! Every insert/update that carries a `parent_id` goes through
//! [`ensure_parent_assignment`]: it refuses an out-of-workspace parent, an
//! archived parent (#3249), a self/cycle edge (#3220) and — since #3251 — an
//! illegal cross-level/cross-unit edge (`422 illegal_hierarchy`). When the
//! child already exists, [`ensure_child_alignment`] re-checks its current edge
//! after a level/unit change, and [`ensure_children_alignment`] does the same
//! for every active child of a parent whose level/unit changed.

use super::hierarchy::{
    check_alignment, HierarchyTarget, REASON_PARENT_WORKSPACE, REASON_SELF_PARENT,
};
use super::*;
use diesel::sql_types::{BigInt, Uuid as SqlUuid};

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
struct CycleRow {
    #[diesel(sql_type = BigInt)]
    hits: i64,
}

/// The parent side of an alignment edge, as the rules need it.
struct ParentScope {
    level: String,
    department_id: Option<Uuid>,
    team_id: Option<Uuid>,
    owner_id: Uuid,
    archived_at: Option<DateTime<Utc>>,
}

fn load_parent_scope(
    conn: &mut PgConnection,
    parent_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<ParentScope, GoalsError> {
    let parent = okr_objectives::table
        .find(parent_id)
        .select((
            okr_objectives::org_id,
            okr_objectives::branch_id,
            okr_objectives::archived_at,
            okr_objectives::level,
            okr_objectives::department_id,
            okr_objectives::team_id,
            okr_objectives::owner_id,
        ))
        .first::<(
            Uuid,
            Uuid,
            Option<DateTime<Utc>>,
            String,
            Option<Uuid>,
            Option<Uuid>,
            Uuid,
        )>(conn)
        .optional()
        .map_err(|e| GoalsError::Database(e.to_string()))?;

    let (parent_org, parent_branch, archived_at, level, department_id, team_id, owner_id) =
        match parent {
            Some(row) => row,
            None => {
                return Err(GoalsError::NotFound(
                    "parent objective not found".to_string(),
                ))
            }
        };

    if parent_org != org_id || parent_branch != branch_id {
        return Err(GoalsError::IllegalHierarchy {
            reason: REASON_PARENT_WORKSPACE,
            objective_id: None,
            parent_id: Some(parent_id),
        });
    }

    Ok(ParentScope {
        level,
        department_id,
        team_id,
        owner_id,
        archived_at,
    })
}

/// Reject a parent assignment that is not a legal edge of the alignment tree.
///
/// Called before every insert/update that carries a `parent_id`, so
/// "A → B → A" fails with a 400 instead of being stored and hanging a later
/// read, and #3251 refuses an illegal cross-level/cross-unit edge with the
/// typed `422 illegal_hierarchy` instead of silently accepting it.
pub(crate) fn ensure_parent_assignment(
    conn: &mut PgConnection,
    parent_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    child: &HierarchyTarget,
) -> Result<(), GoalsError> {
    if parent_id == child.id {
        return Err(GoalsError::IllegalHierarchy {
            reason: REASON_SELF_PARENT,
            objective_id: Some(child.id),
            parent_id: Some(parent_id),
        });
    }

    let parent = load_parent_scope(conn, parent_id, org_id, branch_id)?;
    // #3249 — an archived objective is read-only and cannot gain an active
    // child by a re-parent either; the rule is level-independent.
    if parent.archived_at.is_some() {
        return Err(GoalsError::ArchivedParent {
            objective_id: child.id,
            parent_id,
        });
    }
    check_alignment(&parent_target(parent_id, &parent), child)?;

    let cycle = diesel::sql_query(ALIGNMENT_CYCLE_SQL)
        .bind::<SqlUuid, _>(parent_id)
        .bind::<SqlUuid, _>(child.id)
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

/// Re-check an existing edge after the child changed level or unit. The
/// archived-parent rule is deliberately not repeated here: editing a live child
/// whose parent was archived later is allowed, gaining a new parent is not.
pub(crate) fn ensure_child_alignment(
    conn: &mut PgConnection,
    parent_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    child: &HierarchyTarget,
) -> Result<(), GoalsError> {
    let parent = load_parent_scope(conn, parent_id, org_id, branch_id)?;
    check_alignment(&parent_target(parent_id, &parent), child)
}

/// Re-check every active child after the parent changed level or unit: a
/// company objective with department children that is demoted to a team cannot
/// keep those edges. One batched read, no per-child query.
pub(crate) fn ensure_children_alignment(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    parent: &HierarchyTarget,
) -> Result<(), GoalsError> {
    let children = okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::parent_id.eq(parent.id))
        .filter(okr_objectives::archived_at.is_null())
        .select((
            okr_objectives::id,
            okr_objectives::level,
            okr_objectives::department_id,
            okr_objectives::team_id,
            okr_objectives::owner_id,
        ))
        .load::<(Uuid, String, Option<Uuid>, Option<Uuid>, Uuid)>(conn)
        .map_err(|e| GoalsError::Database(e.to_string()))?;

    for (id, level, department_id, team_id, owner_id) in children {
        let child = HierarchyTarget::new(
            id,
            HierarchyLevel::from_db(&level),
            department_id,
            team_id,
            owner_id,
        );
        check_alignment(parent, &child)?;
    }
    Ok(())
}

fn parent_target(parent_id: Uuid, parent: &ParentScope) -> HierarchyTarget {
    HierarchyTarget::new(
        parent_id,
        HierarchyLevel::from_db(&parent.level),
        parent.department_id,
        parent.team_id,
        parent.owner_id,
    )
}
