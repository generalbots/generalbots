//! Reversible objective lifecycle (#3249).
//!
//! Archiving used to be a `DELETE`, which took the key results, check-ins,
//! comments and stored grades with it. The lifecycle is now a single nullable
//! column — `okr_objectives.archived_at` — and this module is its only writer:
//!
//! * [`archive_objective`] sets the timestamp. It refuses when an **active**
//!   child still aligns to the objective (that would leave an active objective
//!   under an archived parent) and when the caller is neither the owner nor an
//!   admin. Repeating it is a no-op, not an error.
//! * [`restore_objective`] clears the timestamp and re-checks the mirror rule:
//!   a child cannot come back while its parent is archived.
//! * [`ensure_objective_writable`] is the read-only gate every write path calls
//!   (objective edit, key result create/update/delete, check-in, grade).
//!
//! Nothing is ever deleted or re-created, so a restore returns the objective
//! with its key results, check-ins, alignment edge and grade exactly as they
//! were. The decision rules are pure functions ([`decide_archive`],
//! [`decide_restore`], [`list_scope`]) so they are tested without a database.

use super::activity::{
    insert_activity, objective_activity_value, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::*;

/// Machine code of a successful archive that changed the row.
pub(crate) const CODE_ARCHIVED: &str = "archived";
/// Machine code of an idempotent archive repeat.
pub(crate) const CODE_ALREADY_ARCHIVED: &str = "already_archived";
/// Machine code of a successful restore that changed the row.
pub(crate) const CODE_RESTORED: &str = "restored";
/// Machine code of an idempotent restore repeat.
pub(crate) const CODE_NOT_ARCHIVED: &str = "not_archived";

/// What the archive endpoint publishes. `changed` tells an idempotent repeat
/// (`false`) apart from a real transition, and the two counters prove that the
/// children travelled with the objective and were not deleted.
#[derive(Debug, Clone, Serialize)]
pub struct ArchiveOutcome {
    pub objective_id: Uuid,
    pub code: &'static str,
    pub archived: bool,
    pub changed: bool,
    pub archived_at: Option<DateTime<Utc>>,
    /// Key results still attached to the objective.
    pub key_result_count: i64,
    /// Check-ins still attached to those key results.
    pub check_in_count: i64,
    /// The objective as the rest of the API publishes it.
    pub objective: Objective,
}

/// The decision for an archive request, before any write happens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArchiveDecision {
    /// Clear the row: set `archived_at`.
    Apply,
    /// Already archived — answer the current state, write nothing.
    AlreadyArchived,
    /// An active child still aligns here; the ids are the refusal payload.
    BlockedByActiveChildren(Vec<Uuid>),
}

/// The decision for a restore request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RestoreDecision {
    /// Clear the row: unset `archived_at`.
    Apply,
    /// Not archived — answer the current state, write nothing.
    NotArchived,
    /// The parent is archived; restoring would recreate the illegal state.
    BlockedByArchivedParent(Uuid),
}

/// Which rows a list request returns (#3249).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListScope {
    /// The default: live objectives only.
    Active,
    /// `include_archived=true`: both, so an "all" view still works.
    All,
    /// `archived_only=true`: the Archived view.
    Archived,
}

impl ListScope {
    pub(crate) fn from_query(include_archived: bool, archived_only: bool) -> Self {
        match (archived_only, include_archived) {
            (true, _) => Self::Archived,
            (false, true) => Self::All,
            (false, false) => Self::Active,
        }
    }

    /// Final gate applied to every loaded row, after the SQL narrowed the page.
    pub(crate) fn contains(self, archived_at: Option<DateTime<Utc>>) -> bool {
        match self {
            Self::Active => archived_at.is_none(),
            Self::All => true,
            Self::Archived => archived_at.is_some(),
        }
    }
}

/// Decide an archive request. A live objective with active children is refused;
/// an archived one is a repeat. An archived objective with active children can
/// only exist from legacy data, but the repeat wins — there is nothing to do.
pub(crate) fn decide_archive(
    archived_at: Option<DateTime<Utc>>,
    active_children: &[Uuid],
) -> ArchiveDecision {
    if archived_at.is_some() {
        return ArchiveDecision::AlreadyArchived;
    }
    if !active_children.is_empty() {
        let mut children = active_children.to_vec();
        children.sort_unstable();
        children.dedup();
        return ArchiveDecision::BlockedByActiveChildren(children);
    }
    ArchiveDecision::Apply
}

/// Decide a restore request. A parent still in the archive blocks the child.
pub(crate) fn decide_restore(
    archived_at: Option<DateTime<Utc>>,
    archived_parent: Option<Uuid>,
) -> RestoreDecision {
    if archived_at.is_none() {
        return RestoreDecision::NotArchived;
    }
    match archived_parent {
        Some(parent_id) => RestoreDecision::BlockedByArchivedParent(parent_id),
        None => RestoreDecision::Apply,
    }
}

/// The read-only gate. Every write path on an objective (or on a key result it
/// owns) calls this so an archived row answers `409 archived_read_only` instead
/// of silently changing.
pub(crate) fn ensure_writable(
    objective_id: Uuid,
    archived_at: Option<DateTime<Utc>>,
) -> Result<(), GoalsError> {
    match archived_at {
        Some(_) => Err(GoalsError::ArchivedReadOnly { objective_id }),
        None => Ok(()),
    }
}

/// Owner-or-admin rule for archive and restore. The refusal is typed so the
/// client can say "only the owner can archive this" without server prose. Kept
/// for the pure lifecycle tests; the handler uses the unit-aware
/// [`super::org_unit_rules::can_edit_objective`] (#3251).
#[cfg(test)]
pub(crate) fn ensure_can_manage(
    objective_id: Uuid,
    owner_id: Uuid,
    actor_id: Uuid,
    is_admin: bool,
) -> Result<(), GoalsError> {
    if is_admin || owner_id == actor_id {
        return Ok(());
    }
    Err(GoalsError::NotOwner { objective_id })
}

/// Active children of an objective: aligned to it and not archived.
fn active_children(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<Vec<Uuid>, GoalsError> {
    okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(okr_objectives::parent_id.eq(objective_id))
        .filter(okr_objectives::archived_at.is_null())
        .select(okr_objectives::id)
        .load::<Uuid>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

fn load_scoped(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<ObjectiveRecord, GoalsError> {
    okr_objectives::table
        .find(objective_id)
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .first::<ObjectiveRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))
}

/// Key results and check-ins still attached. Both counts are read in the same
/// transaction as the transition, so the answer is the state it produced.
fn attached_counts(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<(i64, i64), GoalsError> {
    let key_result_ids: Vec<Uuid> = okr_key_results::table
        .filter(okr_key_results::org_id.eq(org_id))
        .filter(okr_key_results::branch_id.eq(branch_id))
        .filter(okr_key_results::objective_id.eq(objective_id))
        .select(okr_key_results::id)
        .load(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    if key_result_ids.is_empty() {
        return Ok((0, 0));
    }
    let check_ins: i64 = okr_checkins::table
        .filter(okr_checkins::key_result_id.eq_any(&key_result_ids))
        .count()
        .get_result(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok((key_result_ids.len() as i64, check_ins))
}

fn outcome(
    conn: &mut PgConnection,
    record: ObjectiveRecord,
    code: &'static str,
    changed: bool,
) -> Result<ArchiveOutcome, GoalsError> {
    let (key_result_count, check_in_count) =
        attached_counts(conn, record.org_id, record.branch_id, record.id)?;
    let objective_id = record.id;
    let archived_at = record.archived_at;
    Ok(ArchiveOutcome {
        objective_id,
        code,
        archived: archived_at.is_some(),
        changed,
        archived_at,
        key_result_count,
        check_in_count,
        objective: record_to_objective(record),
    })
}

/// `POST /api/goals/objectives/:id/archive`
pub async fn archive_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
) -> Result<Json<ArchiveOutcome>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);

    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
        conn.transaction::<ArchiveOutcome, GoalsError, _>(|conn| {
            let record = load_scoped(conn, org_id, branch_id, objective_id)?;
            // #3251 — a unit lead may archive inside their subtree; an owner
            // keeps the pre-hierarchy grant; a company objective stays admin.
            super::org_unit_rules::can_edit_objective(&scope, &record)?;
            let children = active_children(conn, org_id, branch_id, objective_id)?;
            match decide_archive(record.archived_at, &children) {
                ArchiveDecision::AlreadyArchived => {
                    return outcome(conn, record, CODE_ALREADY_ARCHIVED, false)
                }
                ArchiveDecision::BlockedByActiveChildren(children) => {
                    return Err(GoalsError::ActiveChildren {
                        objective_id,
                        children,
                    })
                }
                ArchiveDecision::Apply => {}
            }

            let now = Utc::now();
            diesel::update(okr_objectives::table.find(objective_id))
                .set((
                    okr_objectives::archived_at.eq(Some(now)),
                    okr_objectives::updated_at.eq(now),
                ))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;

            let mut record = record;
            record.archived_at = Some(now);
            record.updated_at = now;
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, record.bot_id, branch_id, actor_id),
                    OkrActivityType::ObjectiveArchived,
                )
                .objective(objective_id)
                .old_value(serde_json::json!({ "archived_at": null }))
                .new_value(objective_activity_value(&record))
                .metadata(serde_json::json!({ "title": record.title })),
            )?;
            outcome(conn, record, CODE_ARCHIVED, true)
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!(
        "Archived objective: {objective_id} (changed={})",
        outcome.changed
    );
    Ok(Json(outcome))
}

/// `POST /api/goals/objectives/:id/restore`
pub async fn restore_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
) -> Result<Json<ArchiveOutcome>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);

    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
        conn.transaction::<ArchiveOutcome, GoalsError, _>(|conn| {
            let record = load_scoped(conn, org_id, branch_id, objective_id)?;
            super::org_unit_rules::can_edit_objective(&scope, &record)?;

            let archived_parent = match record.parent_id {
                Some(parent_id) => {
                    let parent_archived = okr_objectives::table
                        .find(parent_id)
                        .filter(okr_objectives::org_id.eq(org_id))
                        .filter(okr_objectives::branch_id.eq(branch_id))
                        .select(okr_objectives::archived_at)
                        .first::<Option<DateTime<Utc>>>(conn)
                        .optional()
                        .map_err(|error| GoalsError::Database(error.to_string()))?
                        .flatten()
                        .is_some();
                    parent_archived.then_some(parent_id)
                }
                None => None,
            };

            match decide_restore(record.archived_at, archived_parent) {
                RestoreDecision::NotArchived => {
                    return outcome(conn, record, CODE_NOT_ARCHIVED, false)
                }
                RestoreDecision::BlockedByArchivedParent(parent_id) => {
                    return Err(GoalsError::ArchivedParent {
                        objective_id,
                        parent_id,
                    })
                }
                RestoreDecision::Apply => {}
            }

            let now = Utc::now();
            diesel::update(okr_objectives::table.find(objective_id))
                .set((
                    okr_objectives::archived_at.eq(None::<DateTime<Utc>>),
                    okr_objectives::updated_at.eq(now),
                ))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;

            let mut record = record;
            record.archived_at = None;
            record.updated_at = now;
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, record.bot_id, branch_id, actor_id),
                    OkrActivityType::ObjectiveRestored,
                )
                .objective(objective_id)
                .old_value(serde_json::json!({ "archived": true }))
                .new_value(objective_activity_value(&record))
                .metadata(serde_json::json!({ "title": record.title })),
            )?;
            outcome(conn, record, CODE_RESTORED, true)
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!(
        "Restored objective: {objective_id} (changed={})",
        outcome.changed
    );
    Ok(Json(outcome))
}

/// Load the archive timestamp of an objective inside a write transaction.
/// Returns `NotFound` when the objective is outside the caller's scope, so a
/// write cannot reach another workspace's objective either.
pub(crate) fn writable_objective(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Uuid,
) -> Result<(), GoalsError> {
    let archived_at = okr_objectives::table
        .find(objective_id)
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .select(okr_objectives::archived_at)
        .first::<Option<DateTime<Utc>>>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
    ensure_writable(objective_id, archived_at)
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod archive_tests;
