//! Work, operations and generic sample records (#4244).

use diesel::prelude::*;
use serde_json::{json, Value};

use super::workday_model::{localized, role_title};
use super::workday_store_seed::upsert_record;
use super::workday_store_seed_context::SeedContext;
use super::workday_store_rows::participant_email;

pub(crate) fn seed_work_app(
    conn: &mut PgConnection,
    ctx: &SeedContext<'_>,
    app: &str,
    group_id: &str,
    primary_payload: &Value,
    replace_unedited: bool,
) -> Result<bool, String> {
    let run = ctx.run;
    let template = ctx.template;
    let locale = ctx.locale;
    let task_title = ctx.task_title;
    let task_context = ctx.task_context;
    let task_request = ctx.task_request;
    let request_subject = ctx.request_subject;
    let parsed_request = ctx.parsed_request;
    let parsed_meeting = ctx.parsed_meeting;
    let review_rows = ctx.review_rows;
    let total_planned = ctx.total_planned;
    let total_checked = ctx.total_checked;
    let total_pending = ctx.total_pending;
    let previous_date = ctx.previous_date;
    let due_at = ctx.due_at;
    let meeting_start = ctx.meeting_start;
    let meeting_end = ctx.meeting_end;
    let next_start = ctx.next_start;
    let next_end = ctx.next_end;
    let learner_addr = ctx.learner_addr;
    let operations_addr = ctx.operations_addr;
    let review_addr = ctx.review_addr;
    let communications_addr = ctx.communications_addr;
    let service_addr = ctx.service_addr;
    let team_folder = ctx.team_folder;
    let cases_folder = ctx.cases_folder;
    let role_id = |role: &str| ctx.role_id(role);
    let role_name = |role: &str| ctx.role_name(role);
    match app {
                "approvals" => {
                    let reviewer = role_id("review");
                    upsert_record(conn, run.id, app, group_id, "pending-decision", "approvals.request", &json!({
                        "title": task_title,
                        "status": "pending",
                        "requested_by": role_name("operations"),
                        "assignee_role": "review",
                        "reviewer_role": "review",
                        "due_at": due_at,
                        "required_role": "review",
                        "history": [{"action": "submitted", "actor": role_name("operations"), "at": format!("{}T09:00:00", run.reference_date)}],
                        "sample": true
                    }), reviewer, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "returned-exception", "approvals.request", &json!({
                        "title": format!("{} · {}", template.case_id, localized(locale, "sample-workday-review", "Daily review")),
                        "status": "returned",
                        "assignee_role": "learner",
                        "reviewer_role": "review",
                        "reason": task_context,
                        "due_at": due_at,
                        "required_role": "review",
                        "history": [
                            {"action": "submitted", "actor": "Learner", "at": format!("{}T08:10:00", run.reference_date)},
                            {"action": "returned", "actor": role_name("review"), "comment": task_context, "at": format!("{}T08:20:00", run.reference_date)}
                        ],
                        "sample": true
                    }), None, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "approved-prior", "approvals.request", &json!({
                        "title": format!("{} prior approval", template.case_id),
                        "status": "approved",
                        "assignee_role": "learner",
                        "reviewer_role": "review",
                        "decided_at": format!("{}T15:00:00", previous_date),
                        "history": [
                            {"action": "submitted", "actor": role_name("operations"), "at": format!("{}T11:00:00", previous_date)},
                            {"action": "approved", "actor": role_name("review"), "at": format!("{}T15:00:00", previous_date)}
                        ],
                        "sample": true
                    }), None, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "primary", "approvals.overview", primary_payload, None, replace_unedited)?;
                }
                "tasks" => {
                    upsert_record(conn, run.id, app, group_id, "review-task", "tasks.task", &json!({
                        "title": task_title,
                        "description": task_request,
                        "status": "in_progress",
                        "priority": "high",
                        "assignee_role": "learner",
                        "reporter_role": "operations",
                        "due_at": due_at,
                        "tags": ["sample", "review"],
                        "history": [],
                        "sample": true
                    }), None, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "delegated-review", "tasks.task", &json!({
                        "title": format!("Review {} working copy", template.case_id),
                        "description": task_context,
                        "status": "todo",
                        "priority": "high",
                        "assignee_role": "review",
                        "reporter_role": "learner",
                        "due_at": format!("{}T13:30:00", run.reference_date),
                        "delegated_by": "learner",
                        "tags": ["sample", "delegated"],
                        "sample": true
                    }), role_id("review"), replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "completed-prior", "tasks.task", &json!({
                        "title": format!("{} prior-day check", template.case_id),
                        "status": "done",
                        "priority": "medium",
                        "assignee_role": "learner",
                        "reporter_role": "operations",
                        "completed_at": format!("{}T16:45:00", previous_date),
                        "tags": ["sample", "completed"],
                        "sample": true
                    }), None, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "overdue-request", "tasks.task", &json!({
                        "title": format!("{} outstanding request", template.case_id),
                        "status": "todo",
                        "priority": "urgent",
                        "assignee_role": "learner",
                        "reporter_role": "service",
                        "due_at": format!("{}T16:00:00", previous_date),
                        "overdue": true,
                        "tags": ["sample", "overdue"],
                        "sample": true
                    }), None, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "primary", "tasks.overview", primary_payload, None, replace_unedited)?;
                }
                "lists" => {
                    let queues: Vec<Value> = review_rows.iter().map(|row| json!({
                        "name": row.get("item").and_then(Value::as_str).unwrap_or(""),
                        "planned": row.get("planned").and_then(Value::as_i64).unwrap_or(0),
                        "checked": row.get("checked").and_then(Value::as_i64).unwrap_or(0),
                        "pending": row.get("pending").and_then(Value::as_i64).unwrap_or(0),
                        "owner": role_name(row.get("owner").and_then(Value::as_str).unwrap_or("review"))
                    })).collect();
                    upsert_record(conn, run.id, app, group_id, "work-queues", "lists.queues", &json!({
                        "title": format!("{} work queues", template.company),
                        "queues": queues,
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "plan" => {
                    upsert_record(conn, run.id, app, group_id, "milestones", "plan.milestones", &json!({
                        "title": task_title,
                        "milestones": [
                            {"name": "Morning review", "status": "completed", "at": format!("{}T09:00:00", run.reference_date)},
                            {"name": "Team meeting", "status": "pending", "at": meeting_start},
                            {"name": "Final decision", "status": "pending", "at": due_at}
                        ],
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "goals" => {
                    upsert_record(conn, run.id, app, group_id, "completion-target", "goals.goal", &json!({
                        "title": localized(locale, "sample-workday-review", "Daily review"),
                        "target": total_planned,
                        "measured": total_checked,
                        "unit": "items",
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "timeclock" => {
                    upsert_record(conn, run.id, app, group_id, "shifts", "timeclock.shifts", &json!({
                        "title": "Sample shifts",
                        "shifts": [
                            {"role": "operations", "start": format!("{}T08:30:00", run.reference_date), "end": format!("{}T17:00:00", run.reference_date)},
                            {"role": "review", "start": meeting_start, "end": format!("{}T15:00:00", run.reference_date)}
                        ],
                        "simulated": true,
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "learn" => {
                    upsert_record(conn, run.id, app, group_id, "onboarding", "learn.exercise", &json!({
                        "title": format!("{} role onboarding", template.company),
                        "steps": [task_context, task_request, localized(locale, "sample-workday-record", "Record the decision and reply")],
                        "status": "in_progress",
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "hr" => {
                    upsert_record(conn, run.id, app, group_id, "directory", "hr.directory", &json!({
                        "title": format!("{} team directory", template.company),
                        "people": template.staff.iter().map(|s| json!({
                            "name": s.name,
                            "role": s.role,
                            "job_title": role_title(&s.role),
                            "email": participant_email(run.id, &s.role)
                        })).collect::<Vec<_>>(),
                        "leave_request": {"role": "learn", "status": "draft"},
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "project" => {
                    upsert_record(conn, run.id, app, group_id, "deliverable", "project.deliverable", &json!({
                        "title": task_title,
                        "deliverable": format!("{} {}", template.case_id, task_title),
                        "dependencies": ["sample-brief", "sample-tracker"],
                        "status": "in_progress",
                        "due_at": due_at,
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "tickets" => {
                    upsert_record(conn, run.id, app, group_id, "queue", "tickets.queue", &json!({
                        "title": format!("{} requests", template.company),
                        "tickets": [
                            {"id": format!("{}-1", template.case_id), "subject": task_title, "status": "open"},
                            {"id": format!("{}-2", template.case_id), "subject": task_context, "status": "resolved"}
                        ],
                        "sample": true
                    }), role_id("service"), replace_unedited)?;
                }
                "handoff" => {
                    upsert_record(conn, run.id, app, group_id, "reassignment", "handoff.case", &json!({
                        "case_ref": template.case_id,
                        "from_role": "service",
                        "to_role": "learner",
                        "status": "transferred",
                        "sample": true
                    }), role_id("service"), replace_unedited)?;
                }
                "analytics" => {
                    upsert_record(conn, run.id, app, group_id, "dashboard", "analytics.dashboard", &json!({
                        "title": format!("{} sample analytics", template.company),
                        "checked": total_checked,
                        "planned": total_planned,
                        "pending": total_pending,
                        "tasks_completed": 1,
                        "tasks_pending": 3,
                        "approvals_pending": 1,
                        "approvals_returned": 1,
                        "approvals_approved": 1,
                        "mail_unread": 1,
                        "files": 6,
                        "sample": true
                    }), None, replace_unedited)?;
                }
        _ => return Ok(false),
    }
    Ok(true)
}
