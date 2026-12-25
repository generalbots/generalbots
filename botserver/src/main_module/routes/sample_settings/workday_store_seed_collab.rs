//! Collaboration-group sample records (#4244).

use diesel::prelude::*;
use serde_json::{json, Value};

use super::workday_model::localized;
use super::workday_store_seed::{null_owner, upsert_record};
use super::workday_store_seed_context::SeedContext;
use super::workday_store_rows::run_short;

pub(crate) fn seed_collaboration_app(
    conn: &mut PgConnection,
    ctx: &SeedContext<'_>,
    app: &str,
    group_id: &str,
    replace_unedited: bool,
) -> Result<bool, String> {
    let run = ctx.run;
    let template = ctx.template;
    let locale = ctx.locale;
    let brief_asset = ctx.brief_asset;
    let tracker_asset = ctx.tracker_asset;
    let request_asset = ctx.request_asset;
    let meeting_asset = ctx.meeting_asset;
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
    let folder_index = ctx.folder_index;
    let tracker_record = ctx.tracker_record;
    let role_id = |role: &str| ctx.role_id(role);
    let role_name = |role: &str| ctx.role_name(role);
    match app {
                "drive" => {
                    upsert_record(conn, run.id, app, group_id, "folders", "drive.folders", &json!({
                        "title": template.company,
                        "folders": folder_index,
                        "workday_folder": format!("Sample/{}", template.company),
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "docs" => {
                    upsert_record(conn, run.id, app, group_id, "brief", "docs.document", &json!({
                        "title": brief_asset.filename,
                        "file_path": format!("{team_folder}/{}", brief_asset.filename),
                        "author_role": "operations",
                        "status": "ready",
                        "sample": true
                    }), role_id("operations"), replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "reviewer-comment", "docs.comment", &json!({
                        "title": task_title,
                        "body": task_request,
                        "author_role": "review",
                        "author": role_name("review"),
                        "file_path": format!("{team_folder}/{}", brief_asset.filename),
                        "sample": true
                    }), role_id("review"), replace_unedited)?;
                }
                "sheet" => {
                    upsert_record(conn, run.id, app, group_id, "tracker", "sheet.workbook", &tracker_record, None, replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "tracker-original", "sheet.original", &json!({
                        "title": tracker_asset.filename,
                        "filename": tracker_asset.filename,
                        "sha256": tracker_asset.sha256,
                        "read_only": true,
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "slides" => {
                    upsert_record(conn, run.id, app, group_id, "recap", "slides.deck", &json!({
                        "title": format!("{} recap", template.company),
                        "slides": [
                            {"title": task_title, "body": task_context},
                            {"title": localized(locale, "sample-workday-review", "Daily review"), "body": format!("{total_checked}/{total_planned}")},
                            {"title": localized(locale, "sample-workday-decision", "Decision due 16:00"), "body": task_request}
                        ],
                        "sample": true
                    }), role_id("communications"), replace_unedited)?;
                }
                "mail" => {
                    let attachments = json!([
                        {"kind": "brief", "filename": brief_asset.filename, "sha256": brief_asset.sha256},
                        {"kind": "tracker", "filename": tracker_asset.filename, "sha256": tracker_asset.sha256}
                    ]);
                    let request_payload = json!({
                        "folder": "INBOX",
                        "from": operations_addr,
                        "from_name": role_name("operations"),
                        "to": learner_addr,
                        "cc": review_addr,
                        "subject": request_subject,
                        "body": if parsed_request.body.trim().is_empty() { task_request.to_string() } else { parsed_request.body.clone() },
                        "attachments": attachments,
                        "message_id": if parsed_request.message_id.is_empty() { format!("<{}.{}@sample.invalid>", template.case_id, run_short(run.id)) } else { parsed_request.message_id.clone() },
                        "thread_id": format!("{}-{}", template.case_id, run_short(run.id)),
                        "read": false,
                        "received_at": format!("{}T09:00:00", run.reference_date),
                        "decision_due_at": due_at,
                        "sample": true
                    });
                    upsert_record(conn, run.id, app, group_id, "inbox-request", "mail.message", &request_payload, None, replace_unedited)?;
                    let mut sent_payload = request_payload.clone();
                    if let Some(obj) = sent_payload.as_object_mut() {
                        obj.insert("folder".to_string(), json!("Sent"));
                        obj.insert("read".to_string(), json!(true));
                    }
                    upsert_record(conn, run.id, app, group_id, "sent-request", "mail.message", &sent_payload, role_id("operations"), replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "prior-day", "mail.message", &json!({
                        "folder": "INBOX",
                        "from": service_addr,
                        "from_name": role_name("service"),
                        "to": learner_addr,
                        "cc": communications_addr,
                        "subject": format!("{} {}", template.case_id, localized(locale, "sample-workday-review", "Daily review")),
                        "body": task_context,
                        "attachments": [],
                        "message_id": format!("<{}.prior@sample.invalid>", template.case_id),
                        "thread_id": format!("{}-prior-{}", template.case_id, run_short(run.id)),
                        "read": true,
                        "received_at": format!("{}T16:30:00", previous_date),
                        "sample": true
                    }), role_id("service"), replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "draft-reply", "mail.message", &json!({
                        "folder": "Drafts",
                        "from": learner_addr,
                        "to": operations_addr,
                        "cc": review_addr,
                        "subject": format!("Re: {request_subject}"),
                        "body": format!("{}\n", task_request),
                        "attachments": [],
                        "thread_id": format!("{}-{}", template.case_id, run_short(run.id)),
                        "read": true,
                        "draft": true,
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "calendar" => {
                    let attendees = json!([
                        {"email": operations_addr, "name": role_name("operations"), "role": "organizer"},
                        {"email": review_addr, "name": role_name("review"), "role": "attendee"},
                        {"email": learner_addr, "name": "Learner", "role": "attendee"}
                    ]);
                    upsert_record(conn, run.id, app, group_id, "review-meeting", "calendar.event", &json!({
                        "title": parsed_meeting.get("summary").and_then(Value::as_str).unwrap_or(task_title),
                        "start": meeting_start,
                        "end": meeting_end,
                        "uid": parsed_meeting
                            .get("UID")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("{}.{}@sample.invalid", template.case_id, run_short(run.id))),
                        "location": "Training room",
                        "attendees": attendees.clone(),
                        "scheduled_time": meeting_start,
                        "sample": true
                    }), null_owner(), replace_unedited)?;
                    upsert_record(conn, run.id, app, group_id, "next-day", "calendar.event", &json!({
                        "title": format!("{} handoff", template.company),
                        "start": next_start,
                        "end": next_end,
                        "uid": format!("{}.next.{}@sample.invalid", template.case_id, run_short(run.id)),
                        "location": "Team room",
                        "attendees": attendees,
                        "sample": true
                    }), role_id("communications"), replace_unedited)?;
                }
                "chat" => {
                    upsert_record(conn, run.id, app, group_id, "team-discussion", "chat.thread", &json!({
                        "title": format!("{} team", template.company),
                        "messages": [
                            {"from": role_name("operations"), "role": "operations", "text": task_context, "at": format!("{}T08:45:00", run.reference_date)},
                            {"from": role_name("review"), "role": "review", "text": task_request, "at": format!("{}T09:05:00", run.reference_date)}
                        ],
                        "sample": true
                    }), None, replace_unedited)?;
                }
                "meet" => {
                    upsert_record(conn, run.id, app, group_id, "training-room", "meet.room", &json!({
                        "title": format!("{} review room", template.company),
                        "room": format!("review-{}", run_short(run.id)),
                        "join_url": format!("/suite/meet.html?room=review-{}", run_short(run.id)),
                        "status": "scheduled",
                        "sample": true
                    }), role_id("review"), replace_unedited)?;
                }
                "minutes" => {
                    upsert_record(conn, run.id, app, group_id, "decision-actions", "minutes.summary", &json!({
                        "title": task_title,
                        "decision_due_at": due_at,
                        "decisions": [task_request],
                        "actions": [
                            {"owner": "learner", "text": localized(locale, "sample-workday-check", "Check remaining items and update the sheet"), "due_at": due_at},
                            {"owner": "review", "text": localized(locale, "sample-workday-discuss", "Review exceptions with the team"), "due_at": meeting_end}
                        ],
                        "sample": true
                    }), role_id("communications"), replace_unedited)?;
                }
                "paper" => {
                    upsert_record(conn, run.id, app, group_id, "meeting-notes", "paper.note", &json!({
                        "title": parsed_meeting.get("summary").and_then(Value::as_str).unwrap_or(task_title),
                        "body": task_context,
                        "agenda": [task_title, localized(locale, "sample-workday-decision", "Decision due 16:00")],
                        "sample": true
                    }), role_id("review"), replace_unedited)?;
                }
                "workspace" => {
                    upsert_record(conn, run.id, app, group_id, "home", "workspace.page", &json!({
                        "title": template.company,
                        "sections": [
                            {"heading": "About", "body": task_context},
                            {"heading": "Team", "body": template.staff.iter().map(|s| s.name.clone()).collect::<Vec<_>>().join(", ")},
                            {"heading": "Case", "body": format!("{} · {}", template.case_id, task_title)}
                        ],
                        "sample": true
                    }), role_id("communications"), replace_unedited)?;
                }
                "translation" => {
                    upsert_record(conn, run.id, app, group_id, "bilingual-review", "translation.review", &json!({
                        "title": task_title,
                        "source_locale": "en",
                        "target_locale": run.locale,
                        "paragraph": task_request,
                        "status": "in_review",
                        "sample": true
                    }), role_id("communications"), replace_unedited)?;
                }
                "o365" => {
                    upsert_record(conn, run.id, app, group_id, "import-inventory", "o365.inventory", &json!({
                        "title": "Office import inventory",
                        "live_connections": 0,
                        "files": [brief_asset.filename, tracker_asset.filename],
                        "status": "isolated",
                        "sample": true
                    }), None, replace_unedited)?;
                }
        _ => return Ok(false),
    }
    Ok(true)
}
