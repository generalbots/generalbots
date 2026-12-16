//! Executed tests for the goal-run failure escalation (#3222).
//!
//! The database writes are exercised live; these tests pin the decision that
//! guards them: only a failure-limit pause escalates, the task id is stable for
//! the same slot (idempotent retry), and the human task carries the objective
//! and key-result identifiers.

use super::goal_schedule::ScheduleMode;
use super::run_failure::{alert_payload, failure_notice, task_description, NoticeScope};
use super::run_policy::{
    ProgramRef, RunMode, REASON_CHECKPOINT_BUDGET, REASON_FAILURE_LIMIT, REASON_PROGRAM_FAILED,
};
use super::run_state::{RunSlot, SlotOutcome};
use super::scoring::ScoringType;
use chrono::Utc;
use uuid::Uuid;

fn run() -> RunSlot {
    RunSlot {
        id: "run-3222".to_string(),
        status: "running".to_string(),
        mode: RunMode::Real,
        program_ref: Some(ProgramRef {
            name: "uat-fail".to_string(),
        }),
        auto_check_in: true,
        interval_seconds: 60,
        timeout_seconds: 30,
        step_value: 0.0,
        last_value: None,
        current_value: Some(0.0),
        start_value: Some(0.0),
        target_value: Some(100.0),
        scoring_type: ScoringType::Linear,
        key_result_id: Some(Uuid::from_u128(0x11111111_2222_4333_8444_555555555555)),
        objective_id: Some(Uuid::from_u128(0xaaaaaaaa_bbbb_4ccc_8ddd_eeeeeeeeeeee)),
        user_id: Uuid::from_u128(0x12345678_1234_4234_8234_123456789012),
        org_id: Some(Uuid::from_u128(0x99999999_1111_4222_8333_444444444444)),
        branch_id: Some(Uuid::from_u128(0x88888888_1111_4222_8333_444444444444)),
        bot_id: Some(Uuid::from_u128(0x77777777_1111_4222_8333_444444444444)),
        has_metric_source: false,
        checkpoints: 5,
        last_slot: Some(100),
        schedule_mode: ScheduleMode::Interval,
        cron: None,
        cron_tz: "UTC".to_string(),
        failure_count: 1,
        max_failures: 2,
        created_at: Utc::now(),
    }
}

fn paused_outcome(status: &'static str, reason: &str, failures: u32) -> SlotOutcome {
    SlotOutcome {
        status,
        failed: true,
        reason: Some(reason.to_string()),
        value: None,
        checkin_source: None,
        output: "supplier 500".to_string(),
        failure_count: Some(failures),
    }
}

#[test]
fn only_the_failure_limit_pause_escalates() {
    let run = run();
    let notice = failure_notice(
        &run,
        &paused_outcome("paused", REASON_FAILURE_LIMIT, 2),
        101,
    )
    .expect("a failure-limit pause must escalate");
    assert_eq!(notice.run_id, "run-3222");
    assert_eq!(notice.failure_count, 2);
    assert_eq!(notice.max_failures, 2);
    assert_eq!(notice.program_ref.as_deref(), Some("uat-fail"));
    assert_eq!(
        notice.key_result_id,
        Uuid::from_u128(0x11111111_2222_4333_8444_555555555555)
    );

    assert!(
        failure_notice(
            &run,
            &paused_outcome("paused", REASON_CHECKPOINT_BUDGET, 2),
            102
        )
        .is_none(),
        "the checkpoint budget is not a run failure"
    );
    assert!(
        failure_notice(
            &run,
            &paused_outcome("running", REASON_PROGRAM_FAILED, 1),
            103
        )
        .is_none(),
        "a failure below the budget retries and must not escalate"
    );
    assert!(
        failure_notice(&run, &SlotOutcome::default(), 104).is_none(),
        "a successful checkpoint never escalates"
    );
}

#[test]
fn the_human_task_id_is_stable_per_run_and_slot() {
    let run = run();
    let outcome = paused_outcome("paused", REASON_FAILURE_LIMIT, 2);
    let first = failure_notice(&run, &outcome, 101).expect("notice");
    let again = failure_notice(&run, &outcome, 101).expect("notice");
    let later_slot = failure_notice(&run, &outcome, 202).expect("notice");
    assert_eq!(first.task_id(), again.task_id(), "a retry is idempotent");
    assert_ne!(
        first.task_id(),
        later_slot.task_id(),
        "a new failing episode gets its own task"
    );

    let mut other_run = run.clone();
    other_run.id = "run-other".to_string();
    let other = failure_notice(&other_run, &outcome, 101).expect("notice");
    assert_ne!(first.task_id(), other.task_id(), "tasks never collide across runs");
}

#[test]
fn the_escalation_carries_the_failure_context_and_the_objective_links() {
    let run = run();
    let notice = failure_notice(
        &run,
        &paused_outcome("paused", REASON_FAILURE_LIMIT, 2),
        101,
    )
    .expect("notice");
    let payload = alert_payload(&notice);
    assert_eq!(payload["run_id"], "run-3222");
    assert_eq!(payload["failure_count"], 2);
    assert_eq!(payload["max_failures"], 2);
    assert_eq!(payload["program_ref"], "uat-fail");
    assert_eq!(payload["last_output"], "supplier 500");
    assert_eq!(payload["key_result_id"], "11111111-2222-4333-8444-555555555555");

    let description = task_description(
        &notice,
        &NoticeScope {
            owner_id: Uuid::from_u128(0x1234),
            objective_id: Uuid::from_u128(0xaaaaaaaa_bbbb_4ccc_8ddd_eeeeeeeeeeee),
            objective_title: "Sell through the collection".to_string(),
            key_result_title: "Weekly sell-through".to_string(),
        },
    );
    assert!(description.contains("Weekly sell-through"));
    assert!(description.contains("Sell through the collection"));
    assert!(description.contains("11111111-2222-4333-8444-555555555555"));
    assert!(description.contains("aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"));
    assert!(description.contains("tool:uat-fail"));
    assert!(description.contains("supplier 500"));
    assert!(description.contains("resume the run"));
}
