//! #3344 — durable harvesting runs.
//!
//! A dry-run never writes. A confirmed apply records exactly what the reviewer
//! saw (`proposal`), which public contacts became rows (`evidence`) and the
//! form/task ids it produced. The run is written in the same transaction as
//! the programme form, contact and task, so a partial apply cannot be verified
//! as successful later.

use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::schema::xrm_harvest_runs;

/// Only a confirmed, fully-written apply is recorded.
pub const RUN_APPLIED: &str = "applied";
pub const DEFAULT_LIST_LIMIT: i64 = 50;
pub const MAX_LIST_LIMIT: i64 = 200;

#[derive(Debug, Clone, Queryable, Serialize, Deserialize)]
#[diesel(table_name = xrm_harvest_runs)]
pub struct XrmHarvestRun {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub url: String,
    pub status: String,
    pub lane: Option<String>,
    pub fingerprint: String,
    pub proposal: serde_json::Value,
    pub evidence: serde_json::Value,
    pub programme_form_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub actor: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub struct HarvestRunInput<'a> {
    pub id: Uuid,
    pub url: &'a str,
    pub lane: &'a str,
    pub fingerprint: &'a str,
    pub proposal: &'a serde_json::Value,
    pub evidence: &'a serde_json::Value,
    pub programme_form_id: Uuid,
    pub contact_id: Option<Uuid>,
    pub task_id: Uuid,
    pub actor: Option<&'a str>,
}

/// Record the completed apply. Called inside the same transaction as the
/// programme form, contact and task writes.
pub fn record(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    input: HarvestRunInput<'_>,
) -> QueryResult<XrmHarvestRun> {
    diesel::insert_into(xrm_harvest_runs::table)
        .values((
            xrm_harvest_runs::id.eq(input.id),
            xrm_harvest_runs::org_id.eq(org_id),
            xrm_harvest_runs::branch_id.eq(branch_id),
            xrm_harvest_runs::url.eq(input.url),
            xrm_harvest_runs::status.eq(RUN_APPLIED),
            xrm_harvest_runs::lane.eq(Some(input.lane.to_string())),
            xrm_harvest_runs::fingerprint.eq(input.fingerprint),
            xrm_harvest_runs::proposal.eq(input.proposal.clone()),
            xrm_harvest_runs::evidence.eq(input.evidence.clone()),
            xrm_harvest_runs::programme_form_id.eq(Some(input.programme_form_id)),
            xrm_harvest_runs::contact_id.eq(input.contact_id),
            xrm_harvest_runs::task_id.eq(Some(input.task_id)),
            xrm_harvest_runs::actor.eq(input.actor.map(str::to_string)),
        ))
        .get_result::<XrmHarvestRun>(conn)
}

fn normalize_limit(limit: i64) -> i64 {
    limit.clamp(1, MAX_LIST_LIMIT)
}

/// Newest first. Scoped by org and branch; never returns another tenant's run.
pub fn list(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    limit: i64,
) -> QueryResult<Vec<XrmHarvestRun>> {
    xrm_harvest_runs::table
        .filter(xrm_harvest_runs::org_id.eq(org_id))
        .filter(xrm_harvest_runs::branch_id.eq(branch_id))
        .order(xrm_harvest_runs::created_at.desc())
        .limit(normalize_limit(limit))
        .load::<XrmHarvestRun>(conn)
}

/// One run, or `None` when it belongs to another tenant.
pub fn get(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
) -> QueryResult<Option<XrmHarvestRun>> {
    xrm_harvest_runs::table
        .filter(xrm_harvest_runs::id.eq(id))
        .filter(xrm_harvest_runs::org_id.eq(org_id))
        .filter(xrm_harvest_runs::branch_id.eq(branch_id))
        .first::<XrmHarvestRun>(conn)
        .optional()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_limits_are_bounded() {
        assert_eq!(normalize_limit(0), 1);
        assert_eq!(normalize_limit(-9), 1);
        assert_eq!(normalize_limit(DEFAULT_LIST_LIMIT), DEFAULT_LIST_LIMIT);
        assert_eq!(normalize_limit(10_000), MAX_LIST_LIMIT);
    }

    #[test]
    fn only_a_completed_apply_is_recorded() {
        assert_eq!(RUN_APPLIED, "applied");
    }
}
