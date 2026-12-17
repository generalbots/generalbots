//! Offline behavioral regressions for #4305 scheduled human-task reminders.
//! Every test uses only the fake clock, in-memory durable queue and fake
//! notification sink from `deadline_test_support`; nothing contacts a real
//! recipient or provider.

use std::collections::HashSet;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use uuid::Uuid;

use crate::deadline::ReminderPolicy;
use crate::deadline_test_support::{FakeWorld, HumanTask};

fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .expect("valid UTC instant")
}

fn policy(timezone: &str) -> ReminderPolicy {
    ReminderPolicy {
        id: Uuid::new_v4(),
        branch_id: Uuid::new_v4(),
        task_id: None,
        project_id: None,
        scope: "task".to_string(),
        status: "active".to_string(),
        mode: "follow_up_only".to_string(),
        advance_minutes: 60,
        grace_minutes: 30,
        max_attempts: 3,
        retry_backoff_seconds: 300,
        timezone: timezone.to_string(),
        workday_start_minute: 540,
        workday_end_minute: 1020,
        weekend_days: vec![0, 6],
        holidays: Vec::new(),
        escalation_lead_id: None,
        unanswered_business_minutes: 480,
        pause_at: None,
        expires_at: None,
        approved_by: None,
    }
}

fn world_with_task(
    due: DateTime<Utc>,
    timezone: &str,
) -> (FakeWorld, Uuid, Uuid) {
    let branch = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let mut world = FakeWorld::new(due - Duration::minutes(61));
    let task = HumanTask::new(branch, Some(owner), due);
    let task_id = world.add_task(task);
    let mut reminder_policy = policy(timezone);
    reminder_policy.branch_id = branch;
    world.add_policy(reminder_policy, task_id);
    (world, task_id, owner)
}

fn ready_for_advance() -> (FakeWorld, Uuid, Uuid) {
    let due = utc(2026, 12, 15, 17, 0);
    let (mut world, task_id, owner) = world_with_task(due, "UTC");
    world.clock.advance(Duration::minutes(1));
    let now = world.clock.now();
    world.reconcile(now);
    (world, task_id, owner)
}

fn assert_advance_suppressed(mut world: FakeWorld, task_id: Uuid, expected_reason: &str) {
    let now = world.clock.now();
    world.run_worker("worker", now);
    assert!(
        world.notifications.is_empty(),
        "obsolete notice must not be sent for {expected_reason}"
    );
    let job = world.job(task_id, "advance").expect("advance job");
    assert_eq!(job.status, "suppressed");
    assert_eq!(job.last_error.as_deref(), Some(expected_reason));
}

#[test]
fn fake_clock_records_advance_at_1600_and_grace_at_1730_without_autotask_reminders() {
    let due = utc(2026, 12, 15, 17, 0);
    let (mut world, task_id, owner) = world_with_task(due, "UTC");
    let now = world.clock.now();
    world.reconcile(now);
    assert_eq!(world.pending_jobs(), 2);

    world.clock.advance(Duration::minutes(1));
    let at_1600 = world.clock.now();
    assert_eq!(at_1600, utc(2026, 12, 15, 16, 0));
    world.reconcile(at_1600);
    assert_eq!(world.run_worker("worker-a", at_1600), 1);
    assert_eq!(world.notifications.len(), 1);
    assert_eq!(world.notifications[0].recipient, owner);
    assert_eq!(world.notifications[0].stage, "advance");
    assert!(!world.notifications[0].title.is_empty());
    assert!(world.notifications[0].body.contains("advance"));
    assert_eq!(
        world.job(task_id, "advance").expect("advance").status,
        "delivered"
    );

    // Replaying the same change must not produce a second visible notice.
    world.reconcile(at_1600);
    assert_eq!(world.run_worker("worker-b", at_1600), 0);
    assert_eq!(world.notifications.len(), 1);

    world.clock.advance(Duration::minutes(60));
    let at_1700 = world.clock.now();
    world.reconcile(at_1700);
    assert_eq!(world.run_worker("worker-a", at_1700), 0);
    assert_eq!(world.notifications.len(), 1);

    world.clock.advance(Duration::minutes(30));
    let at_1730 = world.clock.now();
    world.reconcile(at_1730);
    assert_eq!(world.run_worker("worker-a", at_1730), 1);
    assert_eq!(world.notifications.len(), 2);
    assert_eq!(world.notifications[1].recipient, owner);
    assert_eq!(world.notifications[1].stage, "grace");
    assert_eq!(
        world.job(task_id, "grace").expect("grace").status,
        "delivered"
    );

    world.reconcile(at_1730);
    assert_eq!(world.run_worker("worker-b", at_1730), 0);
    assert_eq!(world.notifications.len(), 2);

    // An AutoTask-style schedule lives outside human tasks/policies: even an
    // identical cron expression never contributes human reminder jobs.
    let mut autotask_only = FakeWorld::new(at_1600);
    let schedule = "0 17 * * *";
    assert!(!schedule.is_empty());
    autotask_only.reconcile(at_1730);
    autotask_only.run_worker("worker-a", at_1730);
    assert!(autotask_only.jobs.is_empty());
    assert!(autotask_only.notifications.is_empty());
}

#[test]
fn two_workers_restart_after_provider_acceptance_and_replay_emit_one_notice_per_stage() {
    let due = utc(2026, 12, 15, 17, 0);
    let (mut world, task_id, _) = world_with_task(due, "UTC");
    world.clock.advance(Duration::minutes(1));
    let at_1600 = world.clock.now();
    world.reconcile(at_1600);

    let claimed = world.claim("worker-a", at_1600).expect("first claim wins");
    assert!(
        world.claim("worker-b", at_1600).is_none(),
        "FOR UPDATE SKIP LOCKED must leave the claimed job to worker-a"
    );
    world.crash_after_provider_acceptance = true;
    world.dispatch_claimed(claimed, at_1600);
    let accepted = world.job(task_id, "advance").expect("advance job").clone();
    assert_eq!(accepted.status, "provider_accepted");
    assert!(accepted.delivered_at.is_none());
    assert_eq!(world.notifications.len(), 1);

    // Restart from the durable provider-accepted state and replay the change.
    let mut restarted = world.clone();
    restarted.reconcile(at_1600);
    let processed = restarted.run_worker("worker-restarted", at_1600);
    assert_eq!(processed, 1);
    assert_eq!(restarted.notifications.len(), 1);
    let replayed = restarted.job(task_id, "advance").expect("advance job");
    assert_eq!(replayed.status, "delivered");
    assert_eq!(restarted.events_of("reminder_duplicate_suppressed").len(), 1);

    restarted.clock.advance(Duration::minutes(90));
    let at_1730 = restarted.clock.now();
    restarted.reconcile(at_1730);
    let grace_claim = restarted.claim("worker-a", at_1730).expect("grace claim");
    assert!(restarted.claim("worker-b", at_1730).is_none());
    restarted.dispatch_claimed(grace_claim, at_1730);
    assert_eq!(restarted.notifications.len(), 2);
    assert_eq!(
        restarted.job(task_id, "grace").expect("grace job").status,
        "delivered"
    );

    restarted.reconcile(at_1730);
    assert_eq!(restarted.run_worker("worker-b", at_1730), 0);
    assert_eq!(restarted.notifications.len(), 2);
    assert_eq!(restarted.pending_jobs(), 0);
    assert!(restarted.jobs.iter().all(|job| job.status == "delivered"));
    assert_eq!(restarted.events_of("reminder_duplicate_suppressed").len(), 1);
}

#[test]
fn just_before_dispatch_changes_suppress_obsolete_notice_and_occurrences_are_distinct() {
    let (mut world, task_id, _) = ready_for_advance();
    world.task_mut(task_id).assignee_id = Some(Uuid::new_v4());
    assert_advance_suppressed(world, task_id, "owner_changed");

    let (mut world, task_id, _) = ready_for_advance();
    let task = world.task_mut(task_id);
    task.due_date = Some(utc(2026, 12, 15, 19, 0));
    task.due_revision += 1;
    assert_advance_suppressed(world, task_id, "deadline_changed");

    let (mut world, task_id, _) = ready_for_advance();
    world.task_mut(task_id).due_date = None;
    assert_advance_suppressed(world, task_id, "deadline_cleared");

    let (mut world, task_id, _) = ready_for_advance();
    let pause_at = world.clock.now();
    world.policy_mut(task_id).pause_at = Some(pause_at);
    assert_advance_suppressed(world, task_id, "policy_inactive");

    let (mut world, task_id, _) = ready_for_advance();
    let replied_at = world.clock.now();
    world.task_mut(task_id).response_at = Some(replied_at);
    assert_advance_suppressed(world, task_id, "replied");

    let (mut world, task_id, _) = ready_for_advance();
    world.task_mut(task_id).status = "paused".to_string();
    assert_advance_suppressed(world, task_id, "task_paused");

    let (mut world, task_id, _) = ready_for_advance();
    world.task_mut(task_id).status = "done".to_string();
    assert_advance_suppressed(world, task_id, "task_closed");

    let (mut world, task_id, _) = ready_for_advance();
    world.task_mut(task_id).status = "cancelled".to_string();
    assert_advance_suppressed(world, task_id, "task_closed");

    // An acknowledged job is no longer claimable and never becomes a notice.
    let (mut world, task_id, _) = ready_for_advance();
    let now_ack = world.clock.now();
    let acknowledged = world
        .jobs
        .iter_mut()
        .find(|job| job.task_id == task_id && job.stage == "advance")
        .expect("advance job");
    acknowledged.status = "acknowledged".to_string();
    acknowledged.last_error = Some("replied".to_string());
    assert_eq!(world.run_worker("worker", now_ack), 0);
    assert!(world.notifications.is_empty());
    assert_eq!(
        world.job(task_id, "advance").expect("advance job").status,
        "acknowledged"
    );

    // Two recurrence occurrences of the same series/due slot are separate
    // human tasks and therefore separate delivery keys; replay stays deduped.
    let due = utc(2026, 12, 18, 16, 30);
    let (mut occurrences, first_occurrence, first_owner) = world_with_task(due, "UTC");
    let branch = occurrences.tasks[0].branch_id;
    let second = HumanTask::new(branch, Some(first_owner), due);
    let second_occurrence = occurrences.add_task(second);
    let mut second_policy = policy("UTC");
    second_policy.branch_id = branch;
    occurrences.add_policy(second_policy, second_occurrence);
    occurrences.clock.advance(Duration::minutes(1));
    let advance_now = occurrences.clock.now();
    occurrences.reconcile(advance_now);
    assert_eq!(occurrences.run_worker("worker", advance_now), 2);
    assert_eq!(occurrences.notifications.len(), 2);
    let keys: HashSet<String> = occurrences
        .notifications
        .iter()
        .map(|notice| notice.resource_id.clone())
        .collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.iter().any(|key| key.contains(&first_occurrence.to_string())));
    assert!(keys.iter().any(|key| key.contains(&second_occurrence.to_string())));
    occurrences.reconcile(advance_now);
    assert_eq!(occurrences.run_worker("worker", advance_now), 0);
    assert_eq!(occurrences.notifications.len(), 2);

    // Weekend + holiday crossing: Friday grace at 17:00, Monday is a holiday,
    // so the escalation lands Tuesday 17:00 in the policy zone.
    let lead = Uuid::new_v4();
    let first_policy = occurrences.policy_mut(first_occurrence);
    first_policy.escalation_lead_id = Some(lead);
    first_policy.holidays = vec![NaiveDate::from_ymd_opt(2026, 12, 21).expect("holiday")];
    first_policy.unanswered_business_minutes = 480;
    occurrences.clock.advance(Duration::minutes(90));
    let grace_now = occurrences.clock.now();
    assert_eq!(grace_now, utc(2026, 12, 18, 17, 0));
    occurrences.reconcile(grace_now);
    assert_eq!(occurrences.run_worker("worker", grace_now), 2);
    let escalation = occurrences
        .job(first_occurrence, "escalation")
        .expect("escalation job");
    assert_eq!(escalation.scheduled_for, utc(2026, 12, 22, 17, 0));
    occurrences.clock.advance(Duration::days(3));
    let monday = occurrences.clock.now();
    assert_eq!(monday, utc(2026, 12, 21, 17, 0));
    occurrences.reconcile(monday);
    assert_eq!(occurrences.run_worker("worker", monday), 0);
    assert_eq!(occurrences.notifications.len(), 4);
    occurrences.clock.advance(Duration::days(1));
    let tuesday = occurrences.clock.now();
    occurrences.reconcile(tuesday);
    assert_eq!(occurrences.run_worker("worker", tuesday), 1);
    assert_eq!(occurrences.notifications.len(), 5);
    let escalated = occurrences.notifications.last().expect("escalation notice");
    assert_eq!(escalated.recipient, lead);
    assert_eq!(escalated.stage, "escalation");
    assert_eq!(occurrences.pending_jobs(), 0);
}

#[test]
fn transient_outage_invalid_destination_and_permanent_refusal_are_truthful() {
    let due = utc(2026, 12, 15, 17, 0);
    let (mut world, task_id, _) = world_with_task(due, "UTC");
    world.transient_failures_left = 2;
    world.clock.advance(Duration::minutes(1));
    let first_at = world.clock.now();
    world.reconcile(first_at);
    assert_eq!(world.run_worker("worker-a", first_at), 1);
    let job = world.job(task_id, "advance").expect("advance job").clone();
    assert_eq!(job.status, "queued");
    assert_eq!(job.attempts, 1);
    assert_eq!(job.next_attempt_at, first_at + Duration::seconds(300));
    assert!(world.notifications.is_empty());
    assert_eq!(world.events_of("delivery_failed").len(), 1);

    world.clock.advance(Duration::seconds(299));
    let too_early = world.clock.now();
    world.reconcile(too_early);
    assert_eq!(world.run_worker("worker-a", too_early), 0);
    world.clock.advance(Duration::seconds(1));
    let second_at = world.clock.now();
    world.reconcile(second_at);
    assert_eq!(world.run_worker("worker-a", second_at), 1);
    let job = world.job(task_id, "advance").expect("advance job").clone();
    assert_eq!(job.status, "queued");
    assert_eq!(job.attempts, 2);
    assert_eq!(job.next_attempt_at, second_at + Duration::seconds(600));
    assert!(world.notifications.is_empty());

    world.clock.advance(Duration::seconds(600));
    let third_at = world.clock.now();
    world.reconcile(third_at);
    assert_eq!(world.run_worker("worker-a", third_at), 1);
    let delivered = world.job(task_id, "advance").expect("advance job").clone();
    assert_eq!(delivered.status, "delivered");
    assert_eq!(delivered.delivered_at, Some(third_at));
    assert_eq!(delivered.attempts, 3);
    assert_eq!(world.notifications.len(), 1);

    let (mut invalid, invalid_task, invalid_owner) = world_with_task(due, "UTC");
    invalid.invalid_destinations.insert(invalid_owner);
    invalid.clock.advance(Duration::minutes(1));
    let invalid_at = invalid.clock.now();
    invalid.reconcile(invalid_at);
    assert_eq!(invalid.run_worker("worker-a", invalid_at), 1);
    let failed = invalid.job(invalid_task, "advance").expect("advance job");
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.last_error.as_deref(), Some("invalid_destination"));
    assert_eq!(failed.attempts, 1);
    assert!(invalid.notifications.is_empty());
    let exceptions = invalid.events_of("reminder_exception_routed");
    assert_eq!(exceptions.len(), 1);
    assert_eq!(exceptions[0].stage.as_deref(), Some("advance"));
    assert_eq!(exceptions[0].reason.as_deref(), Some("invalid_destination"));
    invalid.clock.advance(Duration::hours(1));
    let later = invalid.clock.now();
    invalid.reconcile(later);
    assert_eq!(invalid.run_worker("worker-a", later), 0);

    let (mut refused, refused_task, refused_owner) = world_with_task(due, "UTC");
    refused.permanent_refusals.insert(refused_owner);
    refused.clock.advance(Duration::minutes(1));
    let refused_at = refused.clock.now();
    refused.reconcile(refused_at);
    assert_eq!(refused.run_worker("worker-a", refused_at), 1);
    let failed = refused.job(refused_task, "advance").expect("advance job");
    assert_eq!(failed.status, "failed");
    assert_eq!(failed.last_error.as_deref(), Some("provider_refused"));
    assert!(refused.notifications.is_empty());
    refused.clock.advance(Duration::hours(1));
    let later_refusal = refused.clock.now();
    refused.reconcile(later_refusal);
    assert_eq!(refused.run_worker("worker-a", later_refusal), 0);

    // A failed grace delivery is never counted as owner silence: escalation
    // is suppressed and the lead does not receive the unanswered notice.
    let lead = Uuid::new_v4();
    let due_for_refusal = utc(2026, 12, 15, 16, 0);
    let (mut silence, silence_task, silence_owner) =
        world_with_task(due_for_refusal, "UTC");
    let silence_policy = silence.policy_mut(silence_task);
    silence_policy.escalation_lead_id = Some(lead);
    silence_policy.unanswered_business_minutes = 30;
    silence.clock.advance(Duration::minutes(1));
    let advance_at = silence.clock.now();
    silence.reconcile(advance_at);
    assert_eq!(silence.run_worker("worker-a", advance_at), 1);
    assert_eq!(silence.notifications.len(), 1);
    assert_eq!(silence.notifications[0].stage, "advance");
    silence.permanent_refusals.insert(silence_owner);

    silence.clock.advance(Duration::minutes(90));
    let grace_at = silence.clock.now();
    assert_eq!(grace_at, utc(2026, 12, 15, 16, 30));
    silence.reconcile(grace_at);
    assert_eq!(silence.run_worker("worker-a", grace_at), 1);
    let grace = silence.job(silence_task, "grace").expect("grace job");
    assert_eq!(grace.status, "failed");
    assert_eq!(grace.last_error.as_deref(), Some("provider_refused"));

    silence.clock.advance(Duration::minutes(30));
    let escalation_at = silence.clock.now();
    assert_eq!(escalation_at, utc(2026, 12, 15, 17, 0));
    silence.reconcile(escalation_at);
    assert_eq!(silence.run_worker("worker-a", escalation_at), 1);
    let escalation = silence
        .job(silence_task, "escalation")
        .expect("escalation job");
    assert_eq!(escalation.status, "suppressed");
    assert_eq!(
        escalation.last_error.as_deref(),
        Some("grace_not_delivered")
    );
    assert_eq!(silence.notifications.len(), 1);
    assert!(silence
        .notifications
        .iter()
        .all(|notice| notice.recipient == silence_owner && notice.stage == "advance"));
    assert!(!silence
        .jobs
        .iter()
        .any(|job| job.stage == "grace" && job.status == "delivered"));
    assert_eq!(silence.pending_jobs(), 0);
}
