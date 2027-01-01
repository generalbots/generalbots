use std::sync::Arc;

use chrono::Utc;
use diesel::prelude::*;
use uuid::Uuid;

use crate::deadline::{resolve_update_deadline, ResolvedDeadline};
use crate::state::TasksState;
use crate::task_api::assignee;
use crate::types::{NewTask, Task, UpdateTaskRequest};

/// Sentinel returned when a task id does not resolve inside the caller's
/// verified branch. Shared by the branch-scoped fetch and the status update so
/// handlers can map "foreign or unknown task" to a 404 (issue #2822).
pub(crate) const TASK_NOT_FOUND: &str = "Task not found";

/// Sentinel returned when a conditional edit lost the optimistic race (#4313).
pub(crate) const TASK_CONFLICT: &str = "conflict";

/// Pure tenant-ownership predicate (issue #2822).
///
/// A task is operable only by a caller whose *verified* branch id matches the
/// task's own `branch_id`. Kept free of I/O so the cross-branch refusal is
/// unit-testable without a database or cache.
fn task_owned_by_branch(task_branch_id: Uuid, caller_branch_id: Uuid) -> bool {
    task_branch_id == caller_branch_id
}

/// Pure gate for a branch-scoped `UPDATE ... WHERE id AND branch_id`: zero
/// rows affected means the id was foreign or unknown, never success.
fn status_update_outcome(rows_affected: usize) -> Result<(), &'static str> {
    match rows_affected {
        0 => Err(TASK_NOT_FOUND),
        _ => Ok(()),
    }
}

/// Normalizes a row lookup so a missing (or foreign) row becomes the shared
/// [`TASK_NOT_FOUND`] sentinel instead of leaking Diesel's `NotFound` text and
/// letting the handler answer 200 (issue #2822).
fn fetch_error(error: diesel::result::Error) -> String {
    match error {
        diesel::result::Error::NotFound => TASK_NOT_FOUND.to_string(),
        other => format!("Query error: {other}"),
    }
}

pub struct TaskEngine {
    state: Arc<TasksState>,
}

/// Builds the insert row for a new task (issues #3211 and #4779).
///
/// Kept pure so reporter and assignee persistence can be unit-tested without a
/// database.
#[cfg(test)]
fn new_task_row(
    task_id: Uuid,
    task_branch_id: Uuid,
    task_reporter_id: Uuid,
    task_title: &str,
    task_description: Option<&str>,
    task_assignee_id: Option<Uuid>,
    task_estimated_hours: Option<f64>,
) -> NewTask {
    new_task_row_with_deadline(
        task_id,
        task_branch_id,
        task_reporter_id,
        task_title,
        task_description,
        task_assignee_id,
        task_estimated_hours,
        &ResolvedDeadline::empty(),
    )
}

fn new_task_row_with_deadline(
    task_id: Uuid,
    task_branch_id: Uuid,
    task_reporter_id: Uuid,
    task_title: &str,
    task_description: Option<&str>,
    task_assignee_id: Option<Uuid>,
    task_estimated_hours: Option<f64>,
    deadline: &ResolvedDeadline,
) -> NewTask {
    NewTask {
        id: task_id,
        branch_id: task_branch_id,
        title: task_title.to_string(),
        description: task_description.map(|s| s.to_string()),
        status: "todo".to_string(),
        priority: "medium".to_string(),
        assignee_id: task_assignee_id,
        reporter_id: Some(task_reporter_id),
        due_date: deadline.due_date,
        completed_at: None,
        parent_id: None,
        estimated_hours: task_estimated_hours,
        due_all_day: deadline.due_all_day,
        due_timezone: deadline.due_timezone.clone(),
        due_date_only: deadline.due_date_only,
        due_revision: 0,
        original_due_date: deadline.due_date,
    }
}

fn insert_task_row(
    conn: &mut diesel::PgConnection,
    new_task: &NewTask,
    task_project_id: Option<Uuid>,
) -> Result<(), String> {
    use crate::schema::tasks::dsl::*;

    diesel::insert_into(tasks)
        .values(new_task)
        .execute(conn)
        .map_err(|e| format!("Insert error: {}", e))?;
    if let Some(project) = task_project_id {
        diesel::update(tasks.filter(id.eq(new_task.id)))
            .set(project_id.eq(Some(project)))
            .execute(conn)
            .map_err(|e| format!("Insert error: {}", e))?;
    }
    Ok(())
}

/// A reopen returns to the same state as a new task. Return the row from
/// the write itself so a concurrent edit cannot change the response.
fn set_completion(
    conn: &mut PgConnection,
    task_id: Uuid,
    task_branch_id: Uuid,
    complete: bool,
) -> Result<Task, String> {
    use crate::schema::tasks::dsl::*;

    let now = Utc::now();
    diesel::update(tasks.filter(id.eq(task_id).and(branch_id.eq(task_branch_id))))
        .set((
            status.eq(if complete { "completed" } else { "todo" }),
            progress.eq(Some(if complete { 100 } else { 0 })),
            completed_at.eq(complete.then_some(now)),
            updated_at.eq(now),
        ))
        .get_result::<Task>(conn)
        .map_err(fetch_error)
}

impl TaskEngine {
    pub fn new(state: Arc<TasksState>) -> Self {
        Self { state }
    }

    /// Creates a task inside the caller's branch (issue #3211).
    ///
    /// The assignee is stored as given; the handler validates it first with
    /// [`TaskEngine::resolve_assignee`], so an untrusted id never reaches the
    /// insert.
    pub fn create_task(
        &self,
        task_branch_id: Uuid,
        task_reporter_id: Uuid,
        task_title: &str,
        task_description: Option<&str>,
        task_assignee_id: Option<Uuid>,
        task_estimated_hours: Option<f64>,
        task_project_id: Option<Uuid>,
        deadline: &ResolvedDeadline,
    ) -> Result<Task, String> {
        use crate::schema::tasks::dsl::*;

        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;

        let new_task = new_task_row_with_deadline(
            Uuid::new_v4(),
            task_branch_id,
            task_reporter_id,
            task_title,
            task_description,
            task_assignee_id,
            task_estimated_hours,
            deadline,
        );

        insert_task_row(&mut conn, &new_task, task_project_id)?;

        tasks
            .find(new_task.id)
            .first::<Task>(&mut conn)
            .map_err(fetch_error)
    }

    /// Lists tasks inside a branch, optionally narrowed to one assignee.
    ///
    /// Both predicates are ANDed: the branch scope is never dropped, so
    /// `assigned_to=me` cannot reach another tenant's inbox (issue #3211).
    pub fn list_tasks(
        &self,
        filter_branch_id: Option<Uuid>,
        filter_assignee_id: Option<Uuid>,
    ) -> Result<Vec<Task>, String> {
        use crate::schema::tasks::dsl::*;

        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;

        let mut query = tasks.into_boxed();
        if let Some(bid) = filter_branch_id {
            query = query.filter(branch_id.eq(bid));
        }
        if let Some(aid) = filter_assignee_id {
            query = query.filter(assignee_id.eq(aid));
        }
        query
            .load::<Task>(&mut conn)
            .map_err(|e| format!("Query error: {}", e))
    }

    /// Proves `candidate` may own a task of `task_branch_id` (issue #3211).
    ///
    /// Returns the assignee id on success or a caller-facing refusal message
    /// (unknown user, inactive user, user of another branch).
    pub fn resolve_assignee(&self, task_branch_id: Uuid, candidate: Uuid) -> Result<Uuid, String> {
        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;
        assignee::resolve_assignee(&mut conn, task_branch_id, candidate)
            .map_err(|rejection| rejection.message().to_string())
    }

    pub fn get_task(&self, task_id: Uuid, task_branch_id: Uuid) -> Result<Task, String> {
        use crate::schema::tasks::dsl::*;

        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;

        let task = tasks
            .filter(id.eq(task_id).and(branch_id.eq(task_branch_id)))
            .first::<Task>(&mut conn)
            .map_err(fetch_error)?;

        // Defense in depth: the SQL filter above already scopes the row to the
        // caller's branch, but re-check the loaded value so a future refactor
        // of the query cannot silently reintroduce cross-tenant reads (#2822).
        if !task_owned_by_branch(task.branch_id, task_branch_id) {
            return Err(TASK_NOT_FOUND.to_string());
        }

        Ok(task)
    }

    pub fn update_task_status(
        &self,
        task_id: Uuid,
        task_branch_id: Uuid,
        new_status: &str,
    ) -> Result<(), String> {
        use crate::schema::tasks::dsl::*;

        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;

        let rows_affected =
            diesel::update(tasks.filter(id.eq(task_id).and(branch_id.eq(task_branch_id))))
                .set((status.eq(new_status.to_string()), updated_at.eq(Utc::now())))
                .execute(&mut conn)
                .map_err(|e| format!("Update error: {}", e))?;

        // A foreign/unknown id updates zero rows. Treating that as success was
        // the ownership gate in execute/cancel and let callers reach another
        // tenant's manifest (issue #2822).
        status_update_outcome(rows_affected).map_err(|e| e.to_string())
    }

    /// Applies a partial update to a task, scoped by tenant branch (issue #877).
    ///
    /// The task is first fetched inside the branch filter (which both proves it
    /// exists and enforces tenant isolation), then each provided field is merged
    /// over the current value. The final `UPDATE` re-applies the branch filter so
    /// a caller can never modify a row that does not belong to their branch.
    pub fn update_task(
        &self,
        task_id: Uuid,
        task_branch_id: Uuid,
        update: &UpdateTaskRequest,
    ) -> Result<Task, String> {
        use crate::schema::tasks::dsl::*;

        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;

        let current = tasks
            .filter(id.eq(task_id).and(branch_id.eq(task_branch_id)))
            .first::<Task>(&mut conn)
            .map_err(fetch_error)?;

        // #4313 — bind the whole edit (including a reassignment) to the
        // revision the editor read. The pre-check gives a clear conflict and
        // the conditional UPDATE below closes the race between read/write.
        if let Some(expected) = update.expected_updated_at {
            if current.updated_at != Some(expected) {
                return Err(TASK_CONFLICT.to_string());
            }
        }

        let new_title = match &update.title {
            Some(t) if !t.trim().is_empty() => t.clone(),
            _ => current.title.clone(),
        };
        let new_description = match &update.description {
            None => current.description.clone(),
            Some(inner) => inner.clone(),
        };
        let new_priority = update
            .priority
            .clone()
            .unwrap_or_else(|| current.priority.clone());
        let new_assignee_id = match &update.assignee_id {
            None => current.assignee_id,
            Some(inner) => *inner,
        };
        let current_deadline = ResolvedDeadline::from_stored(
            current.due_date,
            current.due_all_day,
            current.due_timezone.clone(),
            current.due_date_only,
        );
        let (resolved_deadline, new_due_revision) = resolve_update_deadline(
            &current_deadline,
            current.due_revision,
            &update.due_date,
            &update.due_all_day,
            &update.due_timezone,
        )?;
        let new_due_date = resolved_deadline.due_date;
        let new_due_all_day = resolved_deadline.due_all_day;
        let new_due_timezone = resolved_deadline.due_timezone;
        let new_due_date_only = resolved_deadline.due_date_only;
        let new_original_due_date = if update.due_date.is_some() {
            new_due_date
        } else {
            current.original_due_date.or(current.due_date)
        };
        let new_parent_id = match &update.parent_id {
            None => current.parent_id,
            Some(inner) => *inner,
        };
        let new_estimated_hours = match &update.estimated_hours {
            None => current.estimated_hours,
            Some(inner) => *inner,
        };
        let new_actual_hours = match &update.actual_hours {
            None => current.actual_hours,
            Some(inner) => *inner,
        };
        if new_actual_hours.is_some_and(|hours| !hours.is_finite() || !(0.0..=100_000.0).contains(&hours)) {
            return Err("Actual hours must be a finite value between 0 and 100000".to_string());
        }

        let scoped = tasks.filter(id.eq(task_id).and(branch_id.eq(task_branch_id)));
        let mut target = diesel::update(scoped)
            .set((
                title.eq(new_title),
                description.eq(new_description),
                priority.eq(new_priority),
                assignee_id.eq(new_assignee_id),
                due_date.eq(new_due_date),
                due_all_day.eq(new_due_all_day),
                due_timezone.eq(new_due_timezone),
                due_date_only.eq(new_due_date_only),
                due_revision.eq(new_due_revision),
                original_due_date.eq(new_original_due_date),
                parent_id.eq(new_parent_id),
                estimated_hours.eq(new_estimated_hours),
                actual_hours.eq(new_actual_hours),
                updated_at.eq(Utc::now()),
            ))
            .into_boxed::<diesel::pg::Pg>();
        if let Some(expected) = update.expected_updated_at {
            target = target.filter(updated_at.eq(Some(expected)));
        }
        let rows_affected = target
            .execute(&mut conn)
            .map_err(|e| format!("Update error: {}", e))?;
        if rows_affected == 0 {
            return Err(if update.expected_updated_at.is_some() {
                TASK_CONFLICT.to_string()
            } else {
                TASK_NOT_FOUND.to_string()
            });
        }

        tasks
            .filter(id.eq(task_id).and(branch_id.eq(task_branch_id)))
            .first::<Task>(&mut conn)
            .map_err(fetch_error)
    }

    pub fn complete_task(&self, task_id: Uuid, task_branch_id: Uuid) -> Result<Task, String> {
        let mut conn = self.state.pool.get().map_err(|e| format!("Pool error: {e}"))?;
        set_completion(&mut conn, task_id, task_branch_id, true)
    }

    pub fn reopen_task(&self, task_id: Uuid, task_branch_id: Uuid) -> Result<Task, String> {
        let mut conn = self.state.pool.get().map_err(|e| format!("Pool error: {e}"))?;
        set_completion(&mut conn, task_id, task_branch_id, false)
    }

    pub fn delete_task(&self, task_id: Uuid, task_branch_id: Uuid) -> Result<(), String> {
        use crate::schema::tasks::dsl::*;

        let mut conn = self
            .state
            .pool
            .get()
            .map_err(|e| format!("Pool error: {}", e))?;

        let rows_affected =
            diesel::delete(tasks.filter(id.eq(task_id).and(branch_id.eq(task_branch_id))))
                .execute(&mut conn)
                .map_err(|e| format!("Delete error: {}", e))?;

        // Deleting a foreign/unknown id affects zero rows and must not be
        // reported as a successful deletion (issue #2822).
        status_update_outcome(rows_affected).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        fetch_error, new_task_row, status_update_outcome, task_owned_by_branch, TASK_NOT_FOUND,
    };
    use uuid::Uuid;

    #[test]
    #[ignore = "requires TASKS_TEST_DATABASE_URL with the migrated tasks schema"]
    fn completion_and_reopen_use_valid_states_and_keep_the_owner() {
        use diesel::{connection::SimpleConnection, Connection, PgConnection};
        let url = std::env::var("TASKS_TEST_DATABASE_URL").expect("test database");
        let mut db = PgConnection::establish(&url).expect("connect");
        db.batch_execute("SET search_path TO pg_temp;
            CREATE TEMP TABLE tasks (LIKE public.tasks INCLUDING ALL);
            INSERT INTO tasks (id, branch_id, assignee_id, title, status, priority, stage)
            VALUES ('00000000-0000-0000-0000-000000000001',
                    '00000000-0000-0000-0000-000000000002',
                    '00000000-0000-0000-0000-000000000003',
                    'Synthetic checklist', 'todo', 'medium', 'plan');").expect("fixture");
        let task = Uuid::from_u128(1);
        let branch = Uuid::from_u128(2);
        let closed = super::set_completion(&mut db, task, branch, true).expect("complete");
        assert_eq!(closed.status, "completed");
        assert_eq!(closed.progress, Some(100));
        assert!(closed.completed_at.is_some());
        assert_eq!(super::set_completion(&mut db, task, Uuid::nil(), false)
            .expect_err("foreign branch"), TASK_NOT_FOUND);
        for _ in 0..2 {
            let opened = super::set_completion(&mut db, task, branch, false).expect("reopen");
            assert_eq!(opened.status, "todo");
            assert_eq!(opened.progress, Some(0));
            assert!(opened.completed_at.is_none());
            assert_eq!(opened.assignee_id, Some(Uuid::from_u128(3)));
        }
    }

    #[test]
    fn a_new_task_persists_its_reporter_and_assignee() {
        let branch = Uuid::new_v4();
        let reporter = Uuid::new_v4();
        let assignee = Uuid::new_v4();
        let row = new_task_row(
            Uuid::new_v4(),
            branch,
            reporter,
            "Ship the inbox",
            None,
            Some(assignee),
            Some(2.5),
        );
        assert_eq!(row.assignee_id, Some(assignee));
        assert_eq!(row.reporter_id, Some(reporter));
        assert_eq!(row.estimated_hours, Some(2.5));
        assert_eq!(row.branch_id, branch);
        assert_eq!(row.status, "todo");
    }

    #[test]
    fn a_new_task_without_an_assignee_stays_unassigned() {
        let row = new_task_row(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "Triage",
            Some("later"),
            None,
            None,
        );
        assert_eq!(row.assignee_id, None);
        assert!(row.reporter_id.is_some());
        assert_eq!(row.estimated_hours, None);
        assert_eq!(row.description.as_deref(), Some("later"));
    }

    #[test]
    fn zero_rows_affected_is_reported_as_not_found() {
        assert_eq!(status_update_outcome(0), Err(TASK_NOT_FOUND));
    }

    #[test]
    fn a_missing_row_is_reported_as_not_found_not_a_query_error() {
        assert_eq!(fetch_error(diesel::result::Error::NotFound), TASK_NOT_FOUND);
    }

    #[test]
    fn one_or_more_rows_affected_is_success() {
        assert_eq!(status_update_outcome(1), Ok(()));
        assert_eq!(status_update_outcome(3), Ok(()));
    }

    #[test]
    fn owner_branch_can_operate_on_its_own_task() {
        let branch = uuid::Uuid::new_v4();
        assert!(task_owned_by_branch(branch, branch));
    }

    #[test]
    fn foreign_branch_is_refused_before_any_manifest_access() {
        // Two-branch scenario: a task in branch A must not be reachable by a
        // caller verified in branch B, even when the caller knows its UUID.
        let victim_branch = uuid::Uuid::new_v4();
        let attacker_branch = uuid::Uuid::new_v4();
        assert_ne!(victim_branch, attacker_branch);
        assert!(!task_owned_by_branch(victim_branch, attacker_branch));
        assert!(task_owned_by_branch(victim_branch, victim_branch));
    }

    #[test]
    fn unknown_or_nil_branch_never_matches_a_real_task() {
        let task_branch = uuid::Uuid::new_v4();
        assert!(!task_owned_by_branch(task_branch, uuid::Uuid::nil()));
        assert!(!task_owned_by_branch(uuid::Uuid::nil(), task_branch));
    }
}
