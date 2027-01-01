//! Deterministic Automations fixture (#4725).
//!
//! Three **paused** schedules carry one completed run, one failed run with a
//! completed and a failed step, one supporting completed run, and one
//! deterministic non-email (`webhook`) delivery fixture run. Spans, verdicts
//! and delivery outcomes are stored so the run inspector, retry preview and
//! non-email delivery preview have real rows. Nothing is queued, triggered or
//! sent: `enabled = FALSE`, `next_run_at = NULL`, the first two schedules
//! request no channels, and the local webhook fixture records a simulated
//! outcome without network I/O.

use super::{require_tables, row_id, FixtureRow, FixtureScope};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Integer, Nullable, Text, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

pub const TABLES: &[&str] = &["agent_schedules", "agent_runs", "agent_spans"];
pub const PLANNED_ROWS: usize = 14;

const SCHEDULE_WEEKLY_DIGEST: &str = "schedule-weekly-digest";
const SCHEDULE_FOLLOWUPS: &str = "schedule-overdue-followups";
const RUN_WEEKLY_SUCCESS: &str = "run-weekly-success";
const RUN_WEEKLY_FAILED: &str = "run-weekly-failed";
const RUN_FOLLOWUP_SUCCESS: &str = "run-followup-success";
const SCHEDULE_LOCAL_WEBHOOK: &str = "schedule-local-webhook";
const RUN_LOCAL_WEBHOOK: &str = "run-local-webhook";

fn failed_delivery_outcome() -> String {
    json!({
        "status": "skipped",
        "reason": "sample fixture delivery is disabled; no outbound message is sent",
        "attempts": [{
            "channel": "email",
            "status": "skipped",
            "detail": "Sample fixture: delivery disabled; no message sent"
        }]
    })
    .to_string()
}

fn delivery_outcome() -> String {
    json!({
        "status": "skipped",
        "reason": "sample fixture delivery is disabled; no outbound message is sent",
        "attempts": []
    })
    .to_string()
}

fn non_email_delivery_outcome() -> String {
    json!({
        "status": "sent",
        "fixture": true,
        "simulated": true,
        "reason": "deterministic local non-email fixture outcome; no outbound request is made",
        "attempts": [{
            "channel": "webhook",
            "to": "fixture://inbox/sample-ops",
            "status": "sent",
            "fixture": true,
            "detail": "Sample fixture: local webhook outcome recorded without network I/O"
        }]
    })
    .to_string()
}

pub fn seed(conn: &mut PgConnection, scope: &FixtureScope) -> Result<Vec<FixtureRow>, String> {
    require_tables(conn, TABLES)?;
    let branch = scope.branch_id;
    let mut rows = Vec::with_capacity(PLANNED_ROWS);

    let schedule_digest = row_id(branch, "automations", SCHEDULE_WEEKLY_DIGEST);
    let schedule_followups = row_id(branch, "automations", SCHEDULE_FOLLOWUPS);
    let run_success = row_id(branch, "automations", RUN_WEEKLY_SUCCESS);
    let run_failed = row_id(branch, "automations", RUN_WEEKLY_FAILED);
    let run_followup = row_id(branch, "automations", RUN_FOLLOWUP_SUCCESS);

    let no_channels = json!({ "email": false, "sms": false, "channels": [] }).to_string();
    for (schedule_id, title, goal, cron) in [
        (
            schedule_digest,
            "Sample weekly operations digest",
            "Summarize the week and list any blockers for the sample operations team.",
            "0 9 * * 1",
        ),
        (
            schedule_followups,
            "Sample overdue follow-ups",
            "List overdue follow-up items for the sample operations team.",
            "30 8 * * 1-5",
        ),
    ] {
        sql_query(
            "INSERT INTO agent_schedules \
             (id, org_id, branch_id, bot_id, title, goal, cron_expr, timezone, owner_user_id, \
              delivery, enabled, max_runtime_secs, tool_allowlist, next_run_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'UTC', $8, $9::jsonb, FALSE, 900, NULL, NULL, \
                     TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00') \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(schedule_id)
        .bind::<SqlUuid, _>(scope.org_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<Text, _>(title)
        .bind::<Text, _>(goal)
        .bind::<Text, _>(cron)
        .bind::<SqlUuid, _>(scope.user_id)
        .bind::<Text, _>(&no_channels)
        .execute(conn)
        .map_err(|error| format!("automations schedule {title}: {error}"))?;
        rows.push(FixtureRow {
            table: "agent_schedules",
            id: schedule_id,
        });
    }

    let schedule_webhook = row_id(branch, "automations", SCHEDULE_LOCAL_WEBHOOK);
    let webhook_delivery = json!({
        "email": false,
        "sms": false,
        "channels": ["webhook"],
        "channels_target": "fixture://inbox/sample-ops"
    })
    .to_string();
    sql_query(
        "INSERT INTO agent_schedules \
         (id, org_id, branch_id, bot_id, title, goal, cron_expr, timezone, owner_user_id, \
          delivery, enabled, max_runtime_secs, tool_allowlist, next_run_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'UTC', $8, $9::jsonb, FALSE, 900, NULL, NULL, \
                 TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(schedule_webhook)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<Text, _>("Sample local webhook digest")
    .bind::<Text, _>("Record a deterministic local non-email delivery outcome for the sample operations team.")
    .bind::<Text, _>("0 10 * * 1")
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(&webhook_delivery)
    .execute(conn)
    .map_err(|error| format!("automations schedule local webhook: {error}"))?;
    rows.push(FixtureRow {
        table: "agent_schedules",
        id: schedule_webhook,
    });

    insert_run(
        conn,
        scope,
        &mut rows,
        RunSeed {
            id: run_success,
            schedule_id: schedule_digest,
            trigger_kind: "schedule",
            status: "completed",
            plan: json!([
                {
                    "id": "step-1",
                    "name": "Collect reported updates",
                    "kind": "llm",
                    "depends_on": [],
                    "tool": null,
                    "input": {}
                },
                {
                    "id": "step-2",
                    "name": "Write operations digest",
                    "kind": "llm",
                    "depends_on": ["step-1"],
                    "tool": null,
                    "input": {}
                }
            ]),
            steps: json!([
                {
                    "id": "step-1",
                    "name": "Collect reported updates",
                    "kind": "llm",
                    "ok": true,
                    "output": "Sample updates collected.",
                    "tokens_in": 120,
                    "tokens_out": 48,
                    "vm_seconds": 2
                },
                {
                    "id": "step-2",
                    "name": "Write operations digest",
                    "kind": "llm",
                    "ok": true,
                    "output": "Sample digest ready.",
                    "tokens_in": 140,
                    "tokens_out": 70,
                    "vm_seconds": 3
                }
            ]),
            spans: vec![
                (
                    "span-weekly-collect",
                    "llm",
                    "Collect reported updates",
                    "ok",
                    None,
                    120,
                    48,
                    2,
                    "2030-01-07 09:00:00+00",
                    "2030-01-07 09:00:02+00",
                ),
                (
                    "span-weekly-write",
                    "llm",
                    "Write operations digest",
                    "ok",
                    None,
                    140,
                    70,
                    3,
                    "2030-01-07 09:00:02+00",
                    "2030-01-07 09:00:05+00",
                ),
            ],
            result_summary: "2 steps executed; 0 not successful; verdict: pass",
            verdict: json!({
                "verdict": "pass",
                "summary": "Sample operations digest completed without outbound delivery."
            }),
            delivery_status: delivery_outcome(),
            error: None,
            started_at: "2030-01-07 09:00:00+00",
            finished_at: "2030-01-07 09:00:05+00",
        },
    )?;

    insert_run(
        conn,
        scope,
        &mut rows,
        RunSeed {
            id: run_failed,
            schedule_id: schedule_digest,
            trigger_kind: "manual",
            status: "failed",
            plan: json!([
                {
                    "id": "step-1",
                    "name": "Collect reported updates",
                    "kind": "llm",
                    "depends_on": [],
                    "tool": null,
                    "input": {}
                },
                {
                    "id": "step-2",
                    "name": "Compose operations digest",
                    "kind": "llm",
                    "depends_on": ["step-1"],
                    "tool": null,
                    "input": {}
                }
            ]),
            steps: json!([
                {
                    "id": "step-1",
                    "name": "Collect reported updates",
                    "kind": "llm",
                    "ok": true,
                    "output": "Sample updates collected.",
                    "tokens_in": 120,
                    "tokens_out": 48,
                    "vm_seconds": 2
                },
                {
                    "id": "step-2",
                    "name": "Compose operations digest",
                    "kind": "llm",
                    "ok": false,
                    "error": "Sample fixture: planned failure after a completed step (no outbound message sent)",
                    "tokens_in": 0,
                    "tokens_out": 0,
                    "vm_seconds": 1
                }
            ]),
            spans: vec![
                (
                    "span-failed-collect",
                    "llm",
                    "Collect reported updates",
                    "ok",
                    None,
                    120,
                    48,
                    2,
                    "2030-01-08 08:00:00+00",
                    "2030-01-08 08:00:02+00",
                ),
                (
                    "span-failed-compose",
                    "llm",
                    "Compose operations digest",
                    "failed",
                    Some("Sample fixture: planned failure after a completed step (no outbound message sent)"),
                    0,
                    0,
                    1,
                    "2030-01-08 08:00:02+00",
                    "2030-01-08 08:00:03+00",
                ),
            ],
            result_summary: "2 steps executed; 1 not successful; verdict: fail",
            verdict: json!({
                "verdict": "fail",
                "issues": ["Sample failure step for run review and targeted retry."]
            }),
            delivery_status: failed_delivery_outcome(),
            error: Some(
                "Sample fixture: planned failure after a completed step (no outbound message sent)",
            ),
            started_at: "2030-01-08 08:00:00+00",
            finished_at: "2030-01-08 08:00:03+00",
        },
    )?;

    insert_run(
        conn,
        scope,
        &mut rows,
        RunSeed {
            id: run_followup,
            schedule_id: schedule_followups,
            trigger_kind: "schedule",
            status: "completed",
            plan: json!([
                {
                    "id": "step-1",
                    "name": "Summarize overdue follow-ups",
                    "kind": "llm",
                    "depends_on": [],
                    "tool": null,
                    "input": {}
                }
            ]),
            steps: json!([
                {
                    "id": "step-1",
                    "name": "Summarize overdue follow-ups",
                    "kind": "llm",
                    "ok": true,
                    "output": "Two synthetic follow-ups are pending review.",
                    "tokens_in": 90,
                    "tokens_out": 36,
                    "vm_seconds": 1
                }
            ]),
            spans: vec![(
                "span-followup-summary",
                "llm",
                "Summarize overdue follow-ups",
                "ok",
                None,
                90,
                36,
                1,
                "2030-01-09 08:30:00+00",
                "2030-01-09 08:30:01+00",
            )],
            result_summary: "1 steps executed; 0 not successful; verdict: pass",
            verdict: json!({
                "verdict": "pass",
                "summary": "Sample follow-up summary completed without outbound delivery."
            }),
            delivery_status: delivery_outcome(),
            error: None,
            started_at: "2030-01-09 08:30:00+00",
            finished_at: "2030-01-09 08:30:01+00",
        },
    )?;

    let run_webhook = row_id(branch, "automations", RUN_LOCAL_WEBHOOK);
    insert_run(
        conn,
        scope,
        &mut rows,
        RunSeed {
            id: run_webhook,
            schedule_id: schedule_webhook,
            trigger_kind: "schedule",
            status: "completed",
            plan: json!([
                {
                    "id": "step-1",
                    "name": "Collect local summary",
                    "kind": "llm",
                    "depends_on": [],
                    "tool": null,
                    "input": {}
                },
                {
                    "id": "step-2",
                    "name": "Record local webhook outcome",
                    "kind": "deliver",
                    "depends_on": ["step-1"],
                    "tool": "webhook",
                    "input": {}
                }
            ]),
            steps: json!([
                {
                    "id": "step-1",
                    "name": "Collect local summary",
                    "kind": "llm",
                    "ok": true,
                    "output": "Sample local summary ready.",
                    "tokens_in": 80,
                    "tokens_out": 32,
                    "vm_seconds": 1
                },
                {
                    "id": "step-2",
                    "name": "Record local webhook outcome",
                    "kind": "deliver",
                    "ok": true,
                    "output": "Local fixture webhook outcome recorded.",
                    "tokens_in": 0,
                    "tokens_out": 0,
                    "vm_seconds": 0
                }
            ]),
            spans: vec![
                (
                    "span-local-prepare",
                    "llm",
                    "Collect local summary",
                    "ok",
                    None,
                    80,
                    32,
                    1,
                    "2030-01-10 10:00:00+00",
                    "2030-01-10 10:00:01+00",
                ),
                (
                    "span-local-deliver",
                    "deliver",
                    "Record local webhook outcome",
                    "ok",
                    None,
                    0,
                    0,
                    0,
                    "2030-01-10 10:00:01+00",
                    "2030-01-10 10:00:01+00",
                ),
            ],
            result_summary: "2 steps executed; 0 not successful; verdict: pass",
            verdict: json!({
                "verdict": "pass",
                "summary": "Sample local webhook fixture completed without network delivery."
            }),
            delivery_status: non_email_delivery_outcome(),
            error: None,
            started_at: "2030-01-10 10:00:00+00",
            finished_at: "2030-01-10 10:00:01+00",
        },
    )?;

    Ok(rows)
}

struct RunSeed {
    id: Uuid,
    schedule_id: Uuid,
    trigger_kind: &'static str,
    status: &'static str,
    plan: serde_json::Value,
    steps: serde_json::Value,
    spans: Vec<(
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
        i32,
        i32,
        i32,
        &'static str,
        &'static str,
    )>,
    result_summary: &'static str,
    verdict: serde_json::Value,
    delivery_status: String,
    error: Option<&'static str>,
    started_at: &'static str,
    finished_at: &'static str,
}

fn insert_run(
    conn: &mut PgConnection,
    scope: &FixtureScope,
    rows: &mut Vec<FixtureRow>,
    seed: RunSeed,
) -> Result<(), String> {
    let plan = seed.plan.to_string();
    let steps = seed.steps.to_string();
    let verdict = seed.verdict.to_string();
    sql_query(
        "INSERT INTO agent_runs \
         (id, schedule_id, bot_id, trigger_kind, status, plan, steps, result_summary, artifacts, \
          verdict, delivery_status, error, started_at, finished_at, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6::jsonb, $7::jsonb, $8, '[]'::jsonb, $9::jsonb, $10::jsonb, \
                 $11, $12::timestamptz, $13::timestamptz, $12::timestamptz) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(seed.id)
    .bind::<SqlUuid, _>(seed.schedule_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .bind::<Text, _>(seed.trigger_kind)
    .bind::<Text, _>(seed.status)
    .bind::<Text, _>(&plan)
    .bind::<Text, _>(&steps)
    .bind::<Text, _>(seed.result_summary)
    .bind::<Text, _>(&verdict)
    .bind::<Text, _>(&seed.delivery_status)
    .bind::<Nullable<Text>, _>(seed.error)
    .bind::<Text, _>(seed.started_at)
    .bind::<Text, _>(seed.finished_at)
    .execute(conn)
    .map_err(|error| format!("automations run {}: {error}", seed.id))?;
    rows.push(FixtureRow {
        table: "agent_runs",
        id: seed.id,
    });

    for (key, kind, name, status, error, tokens_in, tokens_out, vm_seconds, started_at, finished_at) in
        seed.spans
    {
        let span_id = row_id(scope.branch_id, "automations", key);
        let input_ref = json!({ "sample": true, "step": name }).to_string();
        let output_ref = if status == "ok" {
            Some(json!({ "sample": true, "step": name, "ok": true }).to_string())
        } else {
            None
        };
        sql_query(
            "INSERT INTO agent_spans \
             (id, run_id, parent_id, kind, name, input_ref, output_ref, tokens_in, tokens_out, \
              vm_seconds, status, error, started_at, finished_at) \
             VALUES ($1, $2, NULL, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                     $12::timestamptz, $13::timestamptz) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(span_id)
        .bind::<SqlUuid, _>(seed.id)
        .bind::<Text, _>(kind)
        .bind::<Text, _>(name)
        .bind::<Text, _>(&input_ref)
        .bind::<Nullable<Text>, _>(output_ref.as_deref())
        .bind::<Integer, _>(tokens_in)
        .bind::<Integer, _>(tokens_out)
        .bind::<Integer, _>(vm_seconds)
        .bind::<Text, _>(status)
        .bind::<Nullable<Text>, _>(error)
        .bind::<Text, _>(started_at)
        .bind::<Text, _>(finished_at)
        .execute(conn)
        .map_err(|error| format!("automations span {key}: {error}"))?;
        rows.push(FixtureRow {
            table: "agent_spans",
            id: span_id,
        });
    }
    Ok(())
}

/// Pure helper used by offline tests to prove the fixture schedule stays
/// inactive and selects no delivery channel.
pub fn is_safe_inactive_schedule(schedule: &serde_json::Value) -> bool {
    schedule.get("enabled").and_then(serde_json::Value::as_bool) == Some(false)
        && schedule.get("next_run_at").map_or(true, serde_json::Value::is_null)
        && schedule
            .get("delivery")
            .and_then(|delivery| delivery.get("email"))
            .and_then(serde_json::Value::as_bool)
            == Some(false)
        && schedule
            .get("delivery")
            .and_then(|delivery| delivery.get("sms"))
            .and_then(serde_json::Value::as_bool)
            == Some(false)
        && schedule
            .get("delivery")
            .and_then(|delivery| delivery.get("channels"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|channels| channels.is_empty())
}



/// Pure helper used by offline tests to prove the non-email fixture schedule
/// stays paused and selects only the deterministic local webhook channel.
pub fn is_safe_non_email_delivery_schedule(schedule: &serde_json::Value) -> bool {
    let delivery = schedule.get("delivery");
    schedule.get("enabled").and_then(serde_json::Value::as_bool) == Some(false)
        && schedule.get("next_run_at").map_or(true, serde_json::Value::is_null)
        && delivery
            .and_then(|value| value.get("email"))
            .and_then(serde_json::Value::as_bool)
            == Some(false)
        && delivery
            .and_then(|value| value.get("sms"))
            .and_then(serde_json::Value::as_bool)
            == Some(false)
        && delivery
            .and_then(|value| value.get("channels"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|channels| {
                channels.len() == 1
                    && channels[0].as_str() == Some("webhook")
                    && channels.iter().all(|channel| {
                        !matches!(
                            channel.as_str().map(str::to_ascii_lowercase).as_deref(),
                            Some("email" | "sms")
                        )
                    })
            })
}
