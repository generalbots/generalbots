//! Scheduled workbook PDF execution, claim and delivery records (#4841).
//! A due schedule is claimed through the durable `scale_jobs` occurrence key
//! (`ON CONFLICT DO NOTHING` + fenced `claim_occurrence`) and the resulting
//! run/delivery/audit/notification rows are idempotent on the same occurrence
//! key, so two workers, a retry or a restart never deliver a report twice.
use std::sync::Arc;
use botcontracts::jobs::{JobRecord, JobState};
use botcore::shared::utils::DbPool;
use botscale_pg::scheduler::PgSchedulerStore;
use botsheet_core::report_schedule::{
    preview_report_occurrence, ReportScheduleTimePolicy,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use crate::export::{export_scheduled_report_pdf_data, ScheduledReportRequest, ScheduledReportRefusal};
use crate::state::SheetState;
use super::delivery::{self, NewRun};
use super::store::{self, ScheduleRecord};
pub fn occurrence_key(sheet_id: &str, policy_id: &str, due_ms: i64) -> String {
    let bucket = due_ms.div_euclid(60_000) * 60_000;
    format!(
        "sheet-report:{}:{}:{}",
        sheet_id.trim(),
        policy_id.trim(),
        bucket
    )
}
fn time_policy(schedule: &ScheduleRecord) -> ReportScheduleTimePolicy {
    ReportScheduleTimePolicy {
        frequency: schedule.frequency.clone(),
        time_of_day: schedule.time_of_day.clone(),
        day_of_week: schedule.day_of_week,
        day_of_month: schedule.day_of_month,
        timezone: schedule.timezone.clone(),
        skipped_policy: schedule.skipped_policy.clone(),
        repeated_policy: schedule.repeated_policy.clone(),
    }
}
fn advance_next(pool: &DbPool, schedule: &ScheduleRecord, due_ms: i64) {
    match preview_report_occurrence(&time_policy(schedule), due_ms) {
        Ok(preview) => {
            if let Err(error) = store::update_next_run(pool, &schedule.id, preview.next_ms) {
                log::warn!("report schedule {} next_run update failed: {error}", schedule.id);
            }
        }
        Err(error) => {
            log::warn!("report schedule {} has no next occurrence: {error}", schedule.id);
        }
    }
}
async fn store_pdf(
    state: &Arc<SheetState>,
    schedule: &ScheduleRecord,
    bucket_ms: i64,
    pdf: &[u8],
) -> String {
    let Some(drive) = state.drive.as_ref() else {
        return String::new();
    };
    let key = format!(
        "users/{}/sheets/reports/{}/{}.pdf",
        schedule.owner_id, schedule.id, bucket_ms
    );
    match drive
        .put_object("gbo", &key, pdf.to_vec(), "application/pdf")
        .await
    {
        Ok(()) => key,
        Err(error) => {
            log::warn!("scheduled report PDF store failed for {key}: {error}");
            String::new()
        }
    }
}
fn record_deliveries(
    pool: &DbPool,
    run_id: uuid::Uuid,
    schedule: &ScheduleRecord,
    occurrence_key: &str,
    actor_id: &str,
    result_ref: &str,
) -> Value {
    let subject = format!("Scheduled report: {}", schedule.name);
    let title = format!("Scheduled report: {}", schedule.name);
    let body = format!(
        "Report ready for range {} with {} recipient(s).",
        schedule.source_range,
        schedule.recipients.len()
    );
    let mut email_records = 0_i64;
    let mut chat_records = 0_i64;
    for raw in &schedule.recipients {
        let mail = raw.trim();
        if mail.is_empty() {
            continue;
        }
        let key = format!("{occurrence_key}\n{}", mail.to_ascii_lowercase());
        let digest = hex::encode(Sha256::digest(key.as_bytes()));
        let comm_id = format!("sheet-report-{}", &digest[..32]);
        if let Err(error) =
            delivery::insert_communication_log(pool, &comm_id, mail, &subject, "queued")
        {
            log::warn!("scheduled report {occurrence_key}: email record failed: {error}");
        }
        if let Err(error) = delivery::insert_delivery(
            pool,
            run_id,
            schedule,
            occurrence_key,
            "email",
            mail,
            "queued",
            "email delivery request recorded",
        ) {
            log::warn!("scheduled report {occurrence_key}: email delivery row failed: {error}");
        }
        email_records += 1;
        match delivery::find_active_user(pool, mail) {
            Ok(Some(user_id)) => {
                if let Err(error) = delivery::insert_notification(
                    pool, user_id, &title, &body, &schedule.sheet_id, occurrence_key, actor_id,
                ) {
                    log::warn!("scheduled report {occurrence_key}: recipient notification failed: {error}");
                }
                if let Err(error) = delivery::insert_delivery(
                    pool, run_id, schedule, occurrence_key, "chat", mail, "notified",
                    "in-app notification recorded",
                ) {
                    log::warn!("scheduled report {occurrence_key}: chat delivery row failed: {error}");
                }
                chat_records += 1;
            }
            Ok(None) => {
                let _ = delivery::insert_delivery(
                    pool, run_id, schedule, occurrence_key, "chat", mail, "unavailable",
                    "no local account for chat delivery",
                );
            }
            Err(error) => {
                log::warn!("scheduled report {occurrence_key}: recipient lookup failed: {error}");
                let _ = delivery::insert_delivery(
                    pool, run_id, schedule, occurrence_key, "chat", mail, "failed",
                    "recipient lookup failed",
                );
            }
        }
    }
    for owner in [schedule.owner_id.trim(), actor_id.trim()] {
        if let Ok(user_id) = uuid::Uuid::parse_str(owner) {
            if let Err(error) = delivery::insert_notification(
                pool, user_id, &title, &body, &schedule.sheet_id, occurrence_key, actor_id,
            ) {
                log::warn!("scheduled report {occurrence_key}: owner notification failed: {error}");
            }
        }
    }
    json!({
        "email": "queued",
        "email_records": email_records,
        "chat": if chat_records > 0 { "notified" } else { "unavailable" },
        "chat_records": chat_records,
        "result_ref": result_ref,
    })
}
async fn execute_schedule(
    state: &Arc<SheetState>,
    pool: &DbPool,
    schedule: &ScheduleRecord,
    due_ms: i64,
    now_ms: i64,
) -> Value {
    if !schedule.enabled {
        return json!({ "status": "skipped", "reason": "disabled", "schedule_id": schedule.id });
    }
    if !schedule.format.trim().eq_ignore_ascii_case("pdf") {
        let _ = store::record_audit(
            pool, schedule, &format!("sheet-report:{}:{}:{}", schedule.sheet_id, schedule.id, due_ms),
            &schedule.created_by, "skipped",
            &json!({ "reason": "format_not_pdf", "format": schedule.format }),
        );
        advance_next(pool, schedule, due_ms);
        return json!({ "status": "skipped", "reason": "format_not_pdf", "schedule_id": schedule.id });
    }
    let key = occurrence_key(&schedule.sheet_id, &schedule.id, due_ms);
    if let Ok(Some(run_id)) = delivery::find_run_id(pool, &key) {
        advance_next(pool, schedule, due_ms);
        return json!({
            "status": "duplicate",
            "reason": "occurrence_already_delivered",
            "schedule_id": schedule.id,
            "occurrence_key": key,
            "run_id": run_id.to_string(),
        });
    }
    let scheduler = PgSchedulerStore::new(pool.clone());
    let job_id = format!("sheet-report-job-{}", uuid::Uuid::new_v4());
    let job = JobRecord::queued(
        job_id.clone(),
        schedule.sheet_id.clone(),
        "scheduler",
        key.clone(),
        key.clone(),
    );
    let actor_id = if schedule.created_by.trim().is_empty() {
        schedule.owner_id.clone()
    } else {
        schedule.created_by.clone()
    };
    let payload = json!({
        "kind": "sheet_report",
        "coordinator_only": true,
        "tenant_id": schedule.sheet_id,
        "policy_id": schedule.id,
        "sheet_id": schedule.sheet_id,
        "owner_id": schedule.owner_id,
        "actor_id": actor_id,
        "actor_name": schedule.created_by_name,
        "acl": schedule.acl,
        "range": schedule.source_range,
        "format": schedule.format.to_ascii_lowercase(),
        "recipients": schedule.recipients,
        "timezone": schedule.timezone,
        "scheduled_for_ms": due_ms,
        "occurrence_key": key,
        "idempotency_key": key,
        "enabled": true,
    });
    if let Err(error) = scheduler.enqueue(&job, payload) {
        log::warn!("report schedule {} enqueue failed: {error}", schedule.id);
        return json!({ "status": "failed", "schedule_id": schedule.id, "error": "enqueue_failed" });
    }
    let owner = format!("sheet-report-{}-{}", std::process::id(), schedule.id);
    let claim_now = if now_ms > 0 { now_ms } else { chrono::Utc::now().timestamp_millis() };
    let claimed = match scheduler.claim_occurrence(&key, &owner, "scheduler", claim_now, 30_000) {
        Ok(Some(claimed)) => claimed,
        Ok(None) => {
            let completed = scheduler
                .job(&job_id)
                .ok()
                .flatten()
                .is_some_and(|existing| existing.job.state == JobState::Completed);
            if completed {
                advance_next(pool, schedule, due_ms);
            }
            return json!({
                "status": "duplicate",
                "reason": "occurrence_claimed_or_completed",
                "schedule_id": schedule.id,
                "occurrence_key": key,
            });
        }
        Err(error) => {
            log::warn!("report schedule {} claim failed: {error}", schedule.id);
            return json!({ "status": "failed", "schedule_id": schedule.id, "error": "claim_failed" });
        }
    };
    let generation = claimed.job.generation;
    let session = match state
        .sessions
        .get_or_load(state, &actor_id, &schedule.sheet_id)
        .await
    {
        Ok(session) => session,
        Err(error) => {
            let access = error.starts_with("Access denied");
            if access {
                let _ = store::disable(pool, &schedule.id);
            }
            let _ = store::record_audit(
                pool, schedule, &key, &actor_id,
                if access { "permission_denied" } else { "failed" },
                &json!({ "error": error }),
            );
            let _ = scheduler.fail(&job_id, &owner, generation, !access, now_ms.max(1), 5_000);
            return json!({
                "status": if access { "denied" } else { "failed" },
                "schedule_id": schedule.id,
                "occurrence_key": key,
                "error": if access { "permission_denied" } else { "sheet_load_failed" },
            });
        }
    };
    let sheet = session.sheet.read().await.clone();
    let request = ScheduledReportRequest {
        policy_id: schedule.id.clone(),
        sheet_id: schedule.sheet_id.clone(),
        range: schedule.source_range.clone(),
        format: schedule.format.to_ascii_lowercase(),
        recipients: schedule.recipients.clone(),
        occurrence_key: key.clone(),
        worksheet: None,
        title: Some(schedule.name.clone()),
        landscape: false,
        watermark: None,
    };
    let pdf = match export_scheduled_report_pdf_data(&sheet, &request, &actor_id, &schedule.created_by_name) {
        Ok(bytes) => bytes,
        Err(refusal) => {
            let code = refusal.code().to_string();
            let terminal = matches!(
                &refusal,
                ScheduledReportRefusal::Forbidden
                    | ScheduledReportRefusal::Unauthenticated
                    | ScheduledReportRefusal::PolicyDenied(_)
            );
            if matches!(
                &refusal,
                ScheduledReportRefusal::Forbidden | ScheduledReportRefusal::Unauthenticated
            ) {
                let _ = store::disable(pool, &schedule.id);
            }
            let _ = store::record_audit(
                pool, schedule, &key, &actor_id, "failed",
                &json!({ "code": code }),
            );
            let _ = scheduler.fail(&job_id, &owner, generation, !terminal, now_ms.max(1), 5_000);
            return json!({
                "status": if terminal { "denied" } else { "failed" },
                "schedule_id": schedule.id,
                "occurrence_key": key,
                "error": code,
            });
        }
    };
    let sha = hex::encode(Sha256::digest(&pdf));
    let bucket_ms = due_ms.div_euclid(60_000) * 60_000;
    let storage_key = store_pdf(state, schedule, bucket_ms, &pdf).await;
    let result_ref = format!(
        "sheet-report://{}/{}/{}/{}.pdf",
        schedule.sheet_id, schedule.sheet_id, schedule.id, sha
    );
    let delivery_json = json!({
        "email": "queued",
        "chat": "recorded",
        "recipients": schedule.recipients,
        "result_ref": result_ref,
    });
    let audit_json = json!({
        "action": "run_scheduled",
        "result_ref": result_ref,
        "pdf_sha256": sha,
        "pdf_bytes": pdf.len(),
    });
    let delivery_text = delivery_json.to_string();
    let audit_text = audit_json.to_string();
    let run_id = match delivery::insert_run(
        pool,
        &NewRun {
            schedule,
            occurrence_key: &key,
            actor_id: &actor_id,
            due_ms,
            pdf_sha256: &sha,
            pdf_bytes: i32::try_from(pdf.len()).unwrap_or(i32::MAX),
            pdf_storage_key: &storage_key,
            delivery_json: &delivery_text,
            audit_json: &audit_text,
            result_ref: &result_ref,
        },
    ) {
        Ok(Some(id)) => id,
        Ok(None) => {
            let _ = scheduler.complete(&job_id, &owner, generation, Some(result_ref.clone()));
            advance_next(pool, schedule, due_ms);
            return json!({
                "status": "duplicate",
                "reason": "run_already_recorded",
                "schedule_id": schedule.id,
                "occurrence_key": key,
            });
        }
        Err(error) => {
            log::warn!("report schedule {} run insert failed: {error}", schedule.id);
            let _ = scheduler.fail(&job_id, &owner, generation, true, now_ms.max(1), 5_000);
            return json!({
                "status": "failed",
                "schedule_id": schedule.id,
                "occurrence_key": key,
                "error": "run_record_failed",
            });
        }
    };
    let delivery = record_deliveries(pool, run_id, schedule, &key, &actor_id, &result_ref);
    let _ = store::record_audit(
        pool, schedule, &key, &actor_id, "run_scheduled",
        &json!({
            "policy_id": schedule.id,
            "sheet_id": schedule.sheet_id,
            "due_ms": due_ms,
            "range": schedule.source_range,
            "recipients": schedule.recipients,
            "pdf_sha256": sha,
            "pdf_bytes": pdf.len(),
            "result_ref": result_ref,
            "delivery": delivery,
        }),
    );
    let _ = scheduler.complete(&job_id, &owner, generation, Some(result_ref.clone()));
    advance_next(pool, schedule, due_ms);
    json!({
        "status": "delivered",
        "schedule_id": schedule.id,
        "sheet_id": schedule.sheet_id,
        "occurrence_key": key,
        "run_id": run_id.to_string(),
        "result_ref": result_ref,
        "pdf_sha256": sha,
        "pdf_bytes": pdf.len(),
        "pdf_storage_key": storage_key,
        "delivery": delivery,
    })
}
pub async fn tick_due(
    state: &Arc<SheetState>,
    sheet_id: Option<&str>,
    actor_filter: Option<&str>,
    now_ms: i64,
) -> Result<Vec<Value>, String> {
    let pool = store::pool()?;
    let due = store::list_due(&pool, now_ms, sheet_id)?;
    let mut results = Vec::new();
    for schedule in due {
        if let Some(actor) = actor_filter {
            if schedule.owner_id != actor && schedule.created_by != actor {
                continue;
            }
        }
        results.push(
            execute_schedule(state, &pool, &schedule, schedule.next_run_ms, now_ms).await,
        );
    }
    Ok(results)
}
pub async fn run_schedule(
    state: &Arc<SheetState>,
    sheet_id: &str,
    schedule_id: &str,
    due_override_ms: Option<i64>,
    now_ms: i64,
) -> Result<Value, String> {
    let pool = store::pool()?;
    let schedule = store::get(&pool, schedule_id)?
        .ok_or_else(|| "report schedule not found".to_string())?;
    if schedule.sheet_id != sheet_id {
        return Err("report schedule not found".to_string());
    }
    let due_ms = due_override_ms.unwrap_or(schedule.next_run_ms);
    let result = execute_schedule(state, &pool, &schedule, due_ms, now_ms).await;
    Ok(result)
}
