//! The XRM task queue. "Needs you" is the `human_review` + `form` queue.
//!
//! Creation is idempotent by `(org, branch, task_key)`, so a repeated handoff
//! or hunt never duplicates work. Claim/done/block are branch-scoped.

use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::schema::xrm_tasks;

pub const TASK_TYPES: &[&str] = &["hunt", "form", "human_review", "submit", "verify"];
pub const OPEN_STATUSES: &[&str] = &["open", "blocked"];

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = xrm_tasks)]
pub struct XrmTask {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub task_key: String,
    pub task_type: String,
    pub title: String,
    pub lane: Option<String>,
    pub priority: i32,
    pub status: String,
    pub owner_id: Option<Uuid>,
    pub blocker: Option<String>,
    pub reason: Option<String>,
    pub payload: serde_json::Value,
    pub evidence: serde_json::Value,
    pub form_id: Option<Uuid>,
    pub browser_session_id: Option<String>,
    pub due_at: Option<chrono::DateTime<chrono::Utc>>,
    pub scheduled_for: Option<chrono::DateTime<chrono::Utc>>,
    pub last_run_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone)]
pub struct TaskInput {
    pub task_key: String,
    pub task_type: String,
    pub title: String,
    pub lane: Option<String>,
    pub priority: i32,
    pub status: String,
    pub owner_id: Option<Uuid>,
    pub blocker: Option<String>,
    pub reason: Option<String>,
    pub payload: serde_json::Value,
    pub evidence: serde_json::Value,
    pub form_id: Option<Uuid>,
    pub browser_session_id: Option<String>,
    pub due_at: Option<chrono::DateTime<chrono::Utc>>,
    pub scheduled_for: Option<chrono::DateTime<chrono::Utc>>,
}

impl TaskInput {
    pub fn new(task_key: impl Into<String>, task_type: &str, title: impl Into<String>) -> Self {
        Self {
            task_key: task_key.into(),
            task_type: task_type.to_string(),
            title: title.into(),
            lane: None,
            priority: 0,
            status: "open".to_string(),
            owner_id: None,
            blocker: None,
            reason: None,
            payload: serde_json::json!({}),
            evidence: serde_json::json!({}),
            form_id: None,
            browser_session_id: None,
            due_at: None,
            scheduled_for: None,
        }
    }
}

pub fn is_valid_task_type(value: &str) -> bool {
    TASK_TYPES.contains(&value)
}

fn find_by_key(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    task_key: &str,
) -> QueryResult<Option<XrmTask>> {
    xrm_tasks::table
        .filter(xrm_tasks::org_id.eq(org_id))
        .filter(xrm_tasks::branch_id.eq(branch_id))
        .filter(xrm_tasks::task_key.eq(task_key))
        .first::<XrmTask>(conn)
        .optional()
}

/// Idempotent create. Returns the existing row when the key already exists.
pub fn create(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    input: TaskInput,
) -> QueryResult<XrmTask> {
    if let Some(existing) = find_by_key(conn, org_id, branch_id, &input.task_key)? {
        return Ok(existing);
    }
    let now = chrono::Utc::now();
    let row = XrmTask {
        id: Uuid::new_v4(),
        org_id,
        branch_id,
        task_key: input.task_key.clone(),
        task_type: input.task_type,
        title: input.title,
        lane: input.lane,
        priority: input.priority,
        status: input.status,
        owner_id: input.owner_id,
        blocker: input.blocker,
        reason: input.reason,
        payload: input.payload,
        evidence: input.evidence,
        form_id: input.form_id,
        browser_session_id: input.browser_session_id,
        due_at: input.due_at,
        scheduled_for: input.scheduled_for,
        last_run_at: None,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_tasks::table)
        .values(&row)
        .on_conflict_do_nothing()
        .execute(conn)?;
    if let Some(existing) = find_by_key(conn, org_id, branch_id, &input.task_key)? {
        return Ok(existing);
    }
    Err(diesel::result::Error::NotFound)
}

/// Branch-scoped task list, newest/highest priority first.
/// Branch-scoped fetch used by the autopilot step runner.
pub fn get(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
) -> QueryResult<XrmTask> {
    get_scoped(conn, org_id, branch_id, id)
}

pub fn list(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    task_type: Option<&str>,
    status: Option<&str>,
) -> QueryResult<Vec<XrmTask>> {
    let mut query = xrm_tasks::table
        .filter(xrm_tasks::org_id.eq(org_id))
        .filter(xrm_tasks::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(task_type) = task_type.filter(|value| !value.trim().is_empty()) {
        query = query.filter(xrm_tasks::task_type.eq(task_type));
    }
    if let Some(status) = status.filter(|value| !value.trim().is_empty()) {
        query = query.filter(xrm_tasks::status.eq(status));
    }
    query
        .order((xrm_tasks::priority.desc(), xrm_tasks::created_at.desc()))
        .limit(200)
        .load::<XrmTask>(conn)
}

fn get_scoped(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
) -> QueryResult<XrmTask> {
    xrm_tasks::table
        .filter(xrm_tasks::id.eq(id))
        .filter(xrm_tasks::org_id.eq(org_id))
        .filter(xrm_tasks::branch_id.eq(branch_id))
        .first::<XrmTask>(conn)
}

/// Claim an open task for the user, optionally recording the Browser session.
pub fn claim(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
    browser_session_id: Option<&str>,
) -> QueryResult<XrmTask> {
    let now = chrono::Utc::now();
    diesel::update(
        xrm_tasks::table
            .filter(xrm_tasks::id.eq(id))
            .filter(xrm_tasks::org_id.eq(org_id))
            .filter(xrm_tasks::branch_id.eq(branch_id)),
    )
    .set((
        xrm_tasks::status.eq("in_progress"),
        xrm_tasks::last_run_at.eq(Some(now)),
        xrm_tasks::updated_at.eq(now),
        xrm_tasks::browser_session_id.eq(browser_session_id.map(str::to_string)),
    ))
    .execute(conn)?;
    get_scoped(conn, org_id, branch_id, id)
}

pub fn done(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
    evidence: Option<serde_json::Value>,
) -> QueryResult<XrmTask> {
    let now = chrono::Utc::now();
    let scoped = xrm_tasks::table
        .filter(xrm_tasks::id.eq(id))
        .filter(xrm_tasks::org_id.eq(org_id))
        .filter(xrm_tasks::branch_id.eq(branch_id));
    match evidence {
        Some(evidence) => {
            diesel::update(scoped)
                .set((
                    xrm_tasks::status.eq("done"),
                    xrm_tasks::updated_at.eq(now),
                    xrm_tasks::evidence.eq(evidence),
                ))
                .execute(conn)?;
        }
        None => {
            diesel::update(scoped)
                .set((xrm_tasks::status.eq("done"), xrm_tasks::updated_at.eq(now)))
                .execute(conn)?;
        }
    }
    get_scoped(conn, org_id, branch_id, id)
}

pub fn block(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    id: Uuid,
    blocker: &str,
    reason: Option<&str>,
) -> QueryResult<XrmTask> {
    let now = chrono::Utc::now();
    diesel::update(
        xrm_tasks::table
            .filter(xrm_tasks::id.eq(id))
            .filter(xrm_tasks::org_id.eq(org_id))
            .filter(xrm_tasks::branch_id.eq(branch_id)),
    )
    .set((
        xrm_tasks::status.eq("blocked"),
        xrm_tasks::blocker.eq(blocker),
        xrm_tasks::reason.eq(reason.map(str::to_string)),
        xrm_tasks::updated_at.eq(now),
    ))
    .execute(conn)?;
    get_scoped(conn, org_id, branch_id, id)
}

/// Dry-run tick: claim exactly one open task and record claim evidence.
/// No network, no page interaction — safe for tests and scheduled dry runs.
pub fn tick(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> QueryResult<Option<XrmTask>> {
    let candidate = xrm_tasks::table
        .filter(xrm_tasks::org_id.eq(org_id))
        .filter(xrm_tasks::branch_id.eq(branch_id))
        .filter(xrm_tasks::task_type.eq_any(["form", "hunt"]))
        .filter(xrm_tasks::status.eq("open"))
        .order((xrm_tasks::priority.desc(), xrm_tasks::created_at.asc()))
        .first::<XrmTask>(conn)
        .optional()?;
    let Some(task) = candidate else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    let evidence = serde_json::json!({
        "tick": "autopilot",
        "claimed_at": now.to_rfc3339()
    });
    diesel::update(xrm_tasks::table.filter(xrm_tasks::id.eq(task.id)))
        .set((
            xrm_tasks::status.eq("in_progress"),
            xrm_tasks::last_run_at.eq(Some(now)),
            xrm_tasks::evidence.eq(evidence),
            xrm_tasks::updated_at.eq(now),
        ))
        .execute(conn)?;
    Ok(Some(get_scoped(conn, org_id, branch_id, task.id)?))
}

/// Explicit name used by the autopilot scheduler/docs for the dry-run tick.
pub fn xrm_tick(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> QueryResult<Option<XrmTask>> {
    tick(conn, org_id, branch_id)
}
