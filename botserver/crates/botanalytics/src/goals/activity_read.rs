//! OKR activity reads (#3221): the feed API, the entries attached to a detail
//! response, and the visibility rule shared with comments.
//!
//! Split from `activity.rs` (the writer) to keep both files under the 450-line
//! limit. Ordering is `created_at DESC, id DESC`; the id tiebreaker keeps
//! pagination stable when two rows share the transaction timestamp.

use super::*;
use crate::schema::{okr_activity_log, users};
use chrono::DateTime;
use diesel::pg::Pg;
use std::collections::HashMap;

/// Page used when the caller sends no `limit`.
pub(crate) const DEFAULT_ACTIVITY_PAGE: i64 = 20;
/// Hard cap so one request cannot scan the whole audit log.
pub(crate) const MAX_ACTIVITY_PAGE: i64 = 100;
/// Entries attached to an objective/key-result detail response.
pub(crate) const DETAIL_ACTIVITY_ENTRIES: i64 = 5;

/// One entry of the feed. `old_value`/`new_value` are parsed JSON when the
/// stored text is valid, otherwise the raw text is returned as a string.
#[derive(Debug, Clone, Serialize)]
pub struct ActivityEntry {
    pub id: Uuid,
    pub activity_type: String,
    pub user_id: Uuid,
    pub user_name: Option<String>,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub old_value: Option<serde_json::Value>,
    pub new_value: Option<serde_json::Value>,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

/// A detail response with its latest audit entries appended. `flatten` keeps
/// the entity fields at the top level, so existing clients still deserialize
/// the objective/key result unchanged.
#[derive(Debug, Clone, Serialize)]
pub struct WithActivity<T> {
    #[serde(flatten)]
    pub entity: T,
    pub recent_activity: Vec<ActivityEntry>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ActivityQuery {
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// Clamp the requested window: always at least one row, never more than the
/// cap, never a negative offset.
pub(crate) fn page_bounds(limit: Option<i64>, offset: Option<i64>) -> (i64, i64) {
    let limit = limit
        .unwrap_or(DEFAULT_ACTIVITY_PAGE)
        .clamp(1, MAX_ACTIVITY_PAGE);
    let offset = offset.unwrap_or(0).max(0);
    (limit, offset)
}

/// Org/branch-scoped, newest-first base query. Every read in this module starts
/// here, so a request can never reach another branch's audit trail.
pub(crate) fn scoped_activity_query(
    org_id: Uuid,
    branch_id: Uuid,
) -> okr_activity_log::BoxedQuery<'static, Pg> {
    okr_activity_log::table
        .filter(okr_activity_log::org_id.eq(org_id))
        .filter(okr_activity_log::branch_id.eq(branch_id))
        .into_boxed()
        .order(okr_activity_log::created_at.desc())
        .then_order_by(okr_activity_log::id.desc())
}

/// Whether a viewer may read a target's feed/thread. Private objectives are
/// visible only to their owner, including when the viewer is an admin,
/// matching the rule #3037 applied to the objective list; a key result inherits
/// its parent objective's visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivityTarget {
    Objective(Uuid),
    KeyResult(Uuid),
}

/// Visibility rule shared by the objective list (#3037) and both collaboration
/// reads: a private objective belongs to its owner, everything else is
/// branch-readable. Private remains owner-only even for admins. Kept for the
/// legacy rule tests; the unit-aware gate is
/// [`super::objective_visible_in_scope`] (#3251).
#[cfg(test)]
pub(crate) fn visible_to(
    visibility: &str,
    owner_id: Uuid,
    viewer_id: Uuid,
    _is_admin: bool,
) -> bool {
    !visibility.eq_ignore_ascii_case("private") || owner_id == viewer_id
}

fn objective_visible(
    conn: &mut PgConnection,
    objective_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    viewer_id: Uuid,
    is_admin: bool,
) -> Result<bool, GoalsError> {
    let row = okr_objectives::table
        .filter(okr_objectives::id.eq(objective_id))
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .select((
            okr_objectives::visibility,
            okr_objectives::owner_id,
            okr_objectives::department_id,
            okr_objectives::team_id,
        ))
        .first::<(String, Uuid, Option<Uuid>, Option<Uuid>)>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    match row {
        Some((visibility, owner_id, department_id, team_id)) => {
            // #3251 — the sole visibility gate of a single-objective read:
            // private is owner-only, team is the unit subtree, organization is
            // the workspace.
            let scope = super::org_unit_store::load_scope(
                conn,
                org_id,
                branch_id,
                viewer_id,
                &[viewer_id],
                is_admin,
            )?;
            Ok(super::objective_visible_in_scope(
                &scope,
                &visibility,
                owner_id,
                department_id,
                team_id,
                &[viewer_id],
            ))
        }
        None => Ok(false),
    }
}

pub(crate) fn target_visible(
    conn: &mut PgConnection,
    target: ActivityTarget,
    org_id: Uuid,
    branch_id: Uuid,
    viewer_id: Uuid,
    is_admin: bool,
) -> Result<bool, GoalsError> {
    match target {
        ActivityTarget::Objective(objective_id) => {
            objective_visible(conn, objective_id, org_id, branch_id, viewer_id, is_admin)
        }
        ActivityTarget::KeyResult(key_result_id) => {
            let objective_id = okr_key_results::table
                .filter(okr_key_results::id.eq(key_result_id))
                .filter(okr_key_results::org_id.eq(org_id))
                .filter(okr_key_results::branch_id.eq(branch_id))
                .select(okr_key_results::objective_id)
                .first::<Uuid>(conn)
                .optional()
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            match objective_id {
                Some(objective_id) => {
                    objective_visible(conn, objective_id, org_id, branch_id, viewer_id, is_admin)
                }
                None => Ok(false),
            }
        }
    }
}

fn parse_stored_json(raw: Option<String>) -> Option<serde_json::Value> {
    match raw {
        Some(text) => Some(match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => serde_json::Value::String(text),
        }),
        None => None,
    }
}

fn user_names(
    conn: &mut PgConnection,
    records: &[ActivityRecord],
) -> Result<HashMap<Uuid, String>, GoalsError> {
    let mut ids: Vec<Uuid> = records.iter().map(|record| record.user_id).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    users::table
        .filter(users::id.eq_any(ids))
        .select((users::id, users::username))
        .load::<(Uuid, String)>(conn)
        .map(|rows| rows.into_iter().collect())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

fn to_entries(
    conn: &mut PgConnection,
    records: Vec<ActivityRecord>,
) -> Result<Vec<ActivityEntry>, GoalsError> {
    let names = user_names(conn, &records)?;
    Ok(records
        .into_iter()
        .map(|record| ActivityEntry {
            id: record.id,
            activity_type: record.activity_type,
            user_id: record.user_id,
            user_name: names.get(&record.user_id).cloned(),
            objective_id: record.objective_id,
            key_result_id: record.key_result_id,
            old_value: parse_stored_json(record.old_value),
            new_value: parse_stored_json(record.new_value),
            metadata: record.metadata,
            created_at: record.created_at,
        })
        .collect())
}

/// Latest entries for one objective or key result, used by the detail
/// handlers (bounded by [`DETAIL_ACTIVITY_ENTRIES`]).
pub(crate) fn load_recent_activity(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    objective_id: Option<Uuid>,
    key_result_id: Option<Uuid>,
) -> Result<Vec<ActivityEntry>, GoalsError> {
    let mut query = scoped_activity_query(org_id, branch_id);
    if let Some(objective_id) = objective_id {
        query = query.filter(okr_activity_log::objective_id.eq(objective_id));
    }
    if let Some(key_result_id) = key_result_id {
        query = query.filter(okr_activity_log::key_result_id.eq(key_result_id));
    }
    let records = query
        .limit(DETAIL_ACTIVITY_ENTRIES)
        .load::<ActivityRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    to_entries(conn, records)
}

/// `GET /api/goals/activity?objective_id=&key_result_id=&limit=&offset=`
pub async fn list_activity(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<ActivityQuery>,
) -> Result<Json<Vec<ActivityEntry>>, GoalsError> {
    let target = match (query.objective_id, query.key_result_id) {
        (Some(objective_id), _) => ActivityTarget::Objective(objective_id),
        (None, Some(key_result_id)) => ActivityTarget::KeyResult(key_result_id),
        (None, None) => {
            return Err(GoalsError::Validation(
                "objective_id or key_result_id is required".to_string(),
            ))
        }
    };
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let (limit, offset) = page_bounds(query.limit, query.offset);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();

    let entries = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        // A private objective's trail is as private as the objective (#3037).
        if !target_visible(&mut conn, target, org_id, branch_id, viewer_id, is_admin)? {
            return Err(GoalsError::NotFound("Goal not found".to_string()));
        }
        let mut db_query = scoped_activity_query(org_id, branch_id);
        if let Some(objective_id) = query.objective_id {
            db_query = db_query.filter(okr_activity_log::objective_id.eq(objective_id));
        }
        if let Some(key_result_id) = query.key_result_id {
            db_query = db_query.filter(okr_activity_log::key_result_id.eq(key_result_id));
        }
        let records = db_query
            .limit(limit)
            .offset(offset)
            .load::<ActivityRecord>(&mut conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        to_entries(&mut conn, records)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    Ok(Json(entries))
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod activity_tests;
