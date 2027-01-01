//! Acceptance timeline #4304: Portuguese and English with a fake clock, two
//! owners and a captured notification sink. No production messages.

use chrono::Duration;
use uuid::Uuid;

use botlib::i18n::Locale;

use crate::deadline_reply_timeline_fixture::{
    policy, utc, CapturedNotificationSink, FakeClock, TimelineWorld,
};

fn run_locale_timeline(locale_code: &str) {
    let locale = Locale::new(locale_code).expect("locale");
    let portuguese = locale_code == "pt-BR";
    let expected_title = if portuguese {
        "Lembrete de prazo da tarefa"
    } else {
        "Task deadline reminder"
    };
    let advance_phrase = if portuguese { "vence em" } else { "is due at" };
    let grace_phrase = if portuguese {
        "passou do prazo"
    } else {
        "passed its deadline"
    };
    let eta_phrase = if portuguese {
        "ETA combinada"
    } else {
        "agreed ETA"
    };
    let blocker_phrase = if portuguese {
        "está bloqueada pela sua tarefa"
    } else {
        "is blocked by your task"
    };

    let branch = Uuid::new_v4();
    let owner_a = Uuid::new_v4();
    let owner_b = Uuid::new_v4();
    let lead = Uuid::new_v4();
    let due = utc(2026, 12, 18, 17, 0);
    let mut world = TimelineWorld::new(FakeClock::at(due - Duration::minutes(61)));
    for user in [owner_a, owner_b, lead] {
        world.locales.insert(user, locale.clone());
    }
    let task_id = world.add_task(branch, owner_a, due, "Deliver report");
    let blocked_task_id = world.add_task(branch, owner_b, due + Duration::days(1), "Blocking legal review");
    let policy_id = policy(branch, Some(lead), "follow_up_only");
    world.add_policy(policy_id, task_id);

    let at_1559 = world.clock.now();
    world.reconcile(at_1559);
    assert_eq!(
        world.job(task_id, "escalation").expect("escalation job").scheduled_for,
        utc(2026, 12, 22, 17, 0),
        "weekend plus Monday holiday pushes escalation to Tuesday 17:00"
    );

    world.clock.advance(Duration::minutes(1));
    let at_1600 = world.clock.now();
    world.reconcile(at_1600);
    let mut sink = CapturedNotificationSink::default();
    assert_eq!(world.run_worker("worker-a", at_1600, &mut sink), 1);
    assert_eq!(world.run_worker("worker-b", at_1600, &mut sink), 0);
    assert_eq!(sink.notices.len(), 1);
    assert_eq!(sink.notices[0].recipient, owner_a);
    assert_eq!(sink.notices[0].title, expected_title);
    assert!(sink.notices[0].resource_id.ends_with(":advance"));
    assert!(sink.notices[0].body.contains("Deliver report"));
    assert!(sink.notices[0].body.contains(advance_phrase));

    world.clock.advance(Duration::minutes(90));
    let at_1730 = world.clock.now();
    assert_eq!(at_1730, utc(2026, 12, 18, 17, 30));
    world.reconcile(at_1730);
    assert_eq!(world.run_worker("worker-a", at_1730, &mut sink), 1);
    assert_eq!(sink.notices.len(), 2);
    assert_eq!(sink.notices[1].recipient, owner_a);
    assert!(sink.notices[1].resource_id.ends_with(":grace"));
    assert!(sink.notices[1].body.contains(grace_phrase));
    assert_eq!(
        world.job(task_id, "grace").expect("grace job").delivered_at,
        Some(at_1730)
    );

    let reply_at = utc(2026, 12, 22, 16, 0);
    world.clock = FakeClock::at(reply_at);
    let proposal = utc(2026, 12, 23, 12, 0);
    assert!(world
        .submit_reply(
            task_id,
            owner_a,
            "req-eta-1",
            "eta",
            reply_at,
            Some(proposal),
            1,
            &mut sink
        )
        .expect("first ETA reply"));
    {
        let task = world.task(task_id);
        assert_eq!(task.replies.len(), 1);
        assert_eq!(task.due_date, Some(due));
        assert_eq!(task.original_due_date, Some(due));
        assert_eq!(task.replies[0].at, reply_at);
        assert_eq!(task.replies[0].decision, "pending");
    }
    let escalation = world.job(task_id, "escalation").expect("escalation job");
    assert_eq!(escalation.status, "suppressed");
    assert_eq!(escalation.last_error.as_deref(), Some("replied"));
    assert_eq!(world.run_worker("worker-a", utc(2026, 12, 22, 17, 0), &mut sink), 0);
    assert_eq!(sink.notices.len(), 2, "reply before escalation cancels the send");
    assert!(!world
        .submit_reply(
            task_id,
            owner_a,
            "req-eta-1",
            "eta",
            reply_at,
            Some(proposal),
            1,
            &mut sink
        )
        .expect("duplicate reply is idempotent"));
    assert_eq!(world.task(task_id).replies.len(), 1);

    world
        .review_eta(task_id, lead, false, reply_at + Duration::minutes(5))
        .expect("reject ETA");
    {
        let task = world.task(task_id);
        assert_eq!(task.due_date, Some(due));
        assert_eq!(task.original_due_date, Some(due));
        assert_eq!(task.due_revision, 1);
        assert_eq!(task.replies[0].decision, "rejected");
        assert_eq!(task.replies[0].decided_by, Some(lead));
    }
    assert_eq!(
        world.job(task_id, "followup").expect("rejected followup").status,
        "suppressed"
    );

    let reply_two_at = reply_at + Duration::minutes(20);
    assert!(world
        .submit_reply(
            task_id,
            owner_a,
            "req-eta-2",
            "eta",
            reply_two_at,
            Some(proposal),
            1,
            &mut sink
        )
        .expect("second ETA reply"));
    assert_eq!(world.task(task_id).replies.len(), 2);
    assert_eq!(world.task(task_id).original_due_date, Some(due));
    assert_eq!(world.task(task_id).due_date, Some(due));
    assert_eq!(
        world.job(task_id, "followup").expect("followup job").scheduled_for,
        proposal
    );

    world.clock = FakeClock::at(proposal);
    world.reconcile(proposal);
    assert_eq!(world.run_worker("worker-a", proposal, &mut sink), 1);
    let followup = sink.notices.last().expect("followup notice");
    assert_eq!(followup.recipient, owner_a);
    assert_eq!(followup.title, expected_title);
    assert!(followup.resource_id.ends_with(":followup"));
    assert!(followup.body.contains(eta_phrase));
    assert_eq!(sink.notices.len(), 3);

    world
        .review_eta(task_id, lead, true, proposal + Duration::minutes(5))
        .expect("accept ETA");
    {
        let task = world.task(task_id);
        assert_eq!(task.due_date, Some(proposal));
        assert_eq!(task.original_due_date, Some(due));
        assert_eq!(task.due_revision, 2);
        assert_eq!(task.replies[1].decision, "accepted");
        assert_eq!(task.replies[1].decided_by, Some(lead));
    }

    let reassign_at = proposal + Duration::minutes(10);
    world.reassign(task_id, owner_b, reassign_at);
    assert_eq!(world.task(task_id).assignee_id, Some(owner_b));
    let replies_before_former = world.task(task_id).replies.len();
    assert_eq!(
        world.submit_reply(
            task_id,
            owner_a,
            "req-former",
            "acknowledge",
            reassign_at,
            None,
            2,
            &mut sink
        ),
        Err("former_owner".to_string())
    );
    assert_eq!(
        world.submit_reply(
            task_id,
            owner_b,
            "req-expired",
            "acknowledge",
            reassign_at,
            None,
            1,
            &mut sink
        ),
        Err("reminder_expired".to_string())
    );
    assert_eq!(world.task(task_id).replies.len(), replies_before_former);

    let blocker_at = reassign_at + Duration::minutes(1);
    world.clock = FakeClock::at(blocker_at);
    world.attach_blocker(task_id, blocked_task_id, Some(owner_a), "Legal review");
    world.reconcile(blocker_at);
    assert!(world
        .submit_reply(
            task_id,
            owner_b,
            "req-blocker",
            "blocker",
            blocker_at,
            None,
            2,
            &mut sink
        )
        .expect("blocker reply"));
    {
        let task = world.task(task_id);
        assert_eq!(task.assignee_id, Some(owner_b));
        assert_eq!(task.replies.len(), replies_before_former + 1);
        assert!(task.blocker.as_ref().is_some_and(|blocker| blocker.incomplete));
    }
    let blocker_notice = sink.notices.last().expect("blocker request");
    assert_eq!(blocker_notice.recipient, owner_a);
    assert_eq!(blocker_notice.kind, "task_blocker_request");
    assert!(blocker_notice.body.contains("Legal review"));
    assert!(blocker_notice.body.contains(blocker_phrase));
    assert_eq!(
        sink.notices
            .iter()
            .filter(|notice| notice.kind == "task_blocker_request")
            .count(),
        1
    );
    assert!(!world
        .submit_reply(
            task_id,
            owner_b,
            "req-blocker",
            "blocker",
            blocker_at,
            None,
            2,
            &mut sink
        )
        .expect("duplicate blocker"));
    assert_eq!(
        sink.notices
            .iter()
            .filter(|notice| notice.kind == "task_blocker_request")
            .count(),
        1
    );

    let cleared_at = blocker_at + Duration::minutes(5);
    world.clear_dependency(task_id, cleared_at);
    assert!(world.task(task_id).blocker.as_ref().is_some_and(|blocker| !blocker.incomplete));
    let revived = world.job(task_id, "advance").expect("revived advance");
    assert_eq!(revived.status, "queued");
    assert_eq!(revived.recipient_id, owner_b);
    assert_eq!(revived.created_at, cleared_at);

    let before_failure = sink.notices.len();
    let response_before_failure = world.task(task_id).response_at;
    sink.fail_next = true;
    assert_eq!(world.run_worker("worker-a", cleared_at, &mut sink), 1);
    assert_eq!(sink.notices.len(), before_failure);
    assert_eq!(world.task(task_id).response_at, response_before_failure);
    assert_eq!(world.job(task_id, "advance").expect("advance").status, "queued");
    assert!(world.events.iter().any(|event| event.starts_with("delivery_failed:")));

    let retry_at = cleared_at + Duration::minutes(6);
    world.clock = FakeClock::at(retry_at);
    assert_eq!(world.run_worker("worker-a", retry_at, &mut sink), 1);
    assert_eq!(sink.notices.len(), before_failure + 1);
    let resumed = sink.notices.last().expect("resumed notice");
    assert_eq!(resumed.recipient, owner_b);
    assert!(resumed.body.contains(advance_phrase));

    let close_at = utc(2026, 12, 23, 12, 30);
    world.clock = FakeClock::at(close_at);
    world.close_task(task_id, close_at);
    assert_eq!(world.pending_for_task(task_id), 0);
    let replies_before_close = world.task(task_id).replies.len();
    assert_eq!(
        world.submit_reply(
            task_id,
            owner_b,
            "req-closed",
            "acknowledge",
            close_at,
            None,
            2,
            &mut sink
        ),
        Err("task_closed".to_string())
    );
    assert_eq!(world.task(task_id).replies.len(), replies_before_close);
    assert_eq!(world.task(task_id).status, "done");

    let reopen_at = close_at + Duration::minutes(5);
    world.clock = FakeClock::at(reopen_at);
    world.reopen_task(task_id, reopen_at);
    let reopened = world.task(task_id);
    assert_eq!(reopened.status, "open");
    assert_eq!(reopened.replies.len(), replies_before_close);
    assert!(reopened.audit.iter().any(|entry| entry.starts_with("reply:")));
    assert!(reopened.audit.iter().any(|entry| entry == "reopened"));
    let next_job = world
        .jobs
        .iter()
        .filter(|job| {
            job.task_id == task_id
                && matches!(job.status.as_str(), "queued" | "claimed" | "provider_accepted")
        })
        .min_by_key(|job| (job.next_attempt_at, job.scheduled_for))
        .expect("next scheduled action after reopen");
    assert_eq!(next_job.recipient_id, owner_b);
}

fn run_silent_escalation(locale_code: &str) {
    let locale = Locale::new(locale_code).expect("locale");
    let portuguese = locale_code == "pt-BR";
    let expected_title = if portuguese {
        "Lembrete de prazo da tarefa"
    } else {
        "Task deadline reminder"
    };
    let escalation_phrase = if portuguese {
        "Última resposta do responsável"
    } else {
        "Last owner reply"
    };
    let escalation_body = if portuguese {
        "está atrasada"
    } else {
        "is overdue"
    };
    let branch = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let lead = Uuid::new_v4();
    let due = utc(2026, 12, 18, 17, 0);
    let mut world = TimelineWorld::new(FakeClock::at(due - Duration::minutes(61)));
    for user in [owner, lead] {
        world.locales.insert(user, locale.clone());
    }
    let task_id = world.add_task(branch, owner, due, "Unanswered task");
    world.add_policy(policy(branch, Some(lead), "follow_up_only"), task_id);

    let start = world.clock.now();
    world.reconcile(start);
    world.clock.advance(Duration::minutes(1));
    let at_1600 = world.clock.now();
    world.reconcile(at_1600);
    let mut sink = CapturedNotificationSink::default();
    assert_eq!(world.run_worker("worker-a", at_1600, &mut sink), 1);

    world.clock.advance(Duration::minutes(90));
    let at_1730 = world.clock.now();
    world.reconcile(at_1730);
    assert_eq!(world.run_worker("worker-b", at_1730, &mut sink), 1);
    assert_eq!(sink.notices.len(), 2);

    let holiday = utc(2026, 12, 21, 17, 0);
    world.clock = FakeClock::at(holiday);
    world.reconcile(holiday);
    assert_eq!(world.run_worker("worker-a", holiday, &mut sink), 0);
    assert_eq!(sink.notices.len(), 2);

    let tuesday = utc(2026, 12, 22, 17, 0);
    world.clock = FakeClock::at(tuesday);
    world.reconcile(tuesday);
    assert_eq!(world.run_worker("worker-a", tuesday, &mut sink), 1);
    assert_eq!(world.run_worker("worker-b", tuesday, &mut sink), 0);
    assert_eq!(sink.notices.len(), 3);
    let escalation = sink.notices.last().expect("escalation notice");
    assert_eq!(escalation.recipient, lead);
    assert_eq!(escalation.title, expected_title);
    assert!(escalation.resource_id.ends_with(":escalation"));
    assert!(escalation.body.contains(escalation_body));
    assert!(escalation.body.contains(escalation_phrase));
    assert!(sink
        .notices
        .iter()
        .all(|notice| notice.recipient == owner || notice.recipient == lead));
    assert_eq!(world.pending_for_task(task_id), 0);
}

#[test]
fn timeline_in_portuguese_and_english_uses_fake_clock_two_owners_and_captured_sink() {
    for locale in ["pt-BR", "en"] {
        run_locale_timeline(locale);
        run_silent_escalation(locale);
    }
}

fn drain_worker(
    world: &mut TimelineWorld,
    worker: &str,
    now: chrono::DateTime<chrono::Utc>,
    sink: &mut CapturedNotificationSink,
) -> usize {
    let mut total = 0usize;
    loop {
        let processed = world.run_worker(worker, now, sink);
        if processed == 0 {
            break;
        }
        total += processed;
    }
    total
}

#[test]
fn release_checklist_scales_past_100_tasks_with_missing_deadlines_holiday_and_tenant_isolation() {
    let branch = Uuid::new_v4();
    let other_branch = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let lead = Uuid::new_v4();
    let other_owner = Uuid::new_v4();
    let other_lead = Uuid::new_v4();
    let due = utc(2026, 12, 18, 17, 0);
    let mut world = TimelineWorld::new(FakeClock::at(due - Duration::minutes(61)));
    let mut branch_tasks = Vec::new();
    for index in 0..101 {
        let task_id = world.add_task(
            branch,
            owner,
            due,
            &format!("Scaled deadline task {index:03}"),
        );
        world.add_policy(policy(branch, Some(lead), "follow_up_only"), task_id);
        branch_tasks.push(task_id);
    }
    let missing_deadline = world.add_task_without_deadline(branch, owner, "Missing deadline task");
    world.add_policy(
        policy(branch, Some(lead), "follow_up_only"),
        missing_deadline,
    );
    // A task in another tenant's project must stay isolated from this branch's
    // owners and lead while still being scheduled for its own tenant.
    let inaccessible_project_task = world.add_task(
        other_branch,
        other_owner,
        due,
        "Inaccessible project task",
    );
    world.add_policy(
        policy(other_branch, Some(other_lead), "follow_up_only"),
        inaccessible_project_task,
    );

    let start = world.clock.now();
    world.reconcile(start);
    assert!(
        world.jobs.iter().all(|job| job.task_id != missing_deadline),
        "missing deadline schedules nothing"
    );
    assert!(world
        .jobs
        .iter()
        .all(|job| job.task_id == missing_deadline || job.branch_id == branch || job.branch_id == other_branch));

    world.clock.advance(Duration::minutes(1));
    let at_1600 = world.clock.now();
    assert_eq!(at_1600, utc(2026, 12, 18, 16, 0));
    world.reconcile(at_1600);
    let mut sink = CapturedNotificationSink::default();
    let processed = drain_worker(&mut world, "worker-a", at_1600, &mut sink);
    assert_eq!(processed, 102, "101 branch tasks plus one other-tenant task");
    assert_eq!(sink.notices.len(), 102);
    assert_eq!(
        sink.notices
            .iter()
            .filter(|notice| notice.recipient == owner && notice.resource_id.ends_with(":advance"))
            .count(),
        101,
        "every branch task advances once"
    );
    assert_eq!(
        sink.notices
            .iter()
            .filter(|notice| notice.recipient == other_owner)
            .count(),
        1,
        "the other tenant only reaches its own owner"
    );
    assert!(sink
        .notices
        .iter()
        .all(|notice| notice.recipient != lead && notice.recipient != other_lead));
    let isolated = sink
        .notices
        .iter()
        .find(|notice| notice.resource_id.contains(&inaccessible_project_task.to_string()))
        .expect("other tenant advance notice");
    assert_eq!(isolated.recipient, other_owner);
    assert!(sink
        .notices
        .iter()
        .filter(|notice| notice.resource_id.contains(&inaccessible_project_task.to_string()))
        .all(|notice| notice.recipient != owner && notice.recipient != lead));
    let mut keys: Vec<String> = sink
        .notices
        .iter()
        .map(|notice| notice.resource_id.clone())
        .collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 102, "one stable delivery key per task/stage");
    assert_eq!(
        drain_worker(&mut world, "worker-b", at_1600, &mut sink),
        0,
        "replaying the same tick emits no duplicates"
    );
    assert_eq!(sink.notices.len(), 102);

    world.clock.advance(Duration::minutes(90));
    let at_1730 = world.clock.now();
    assert_eq!(at_1730, utc(2026, 12, 18, 17, 30));
    world.reconcile(at_1730);
    let grace_processed = drain_worker(&mut world, "worker-a", at_1730, &mut sink);
    assert_eq!(grace_processed, 102);
    assert_eq!(sink.notices.len(), 204);
    assert_eq!(
        sink.notices
            .iter()
            .filter(|notice| notice.recipient == owner && notice.resource_id.ends_with(":grace"))
            .count(),
        101
    );
    let first_escalation = world
        .job(branch_tasks[0], "escalation")
        .expect("holiday-aware escalation job");
    assert_eq!(
        first_escalation.scheduled_for,
        utc(2026, 12, 22, 17, 0),
        "weekend and the Monday holiday defer escalation to Tuesday"
    );
    assert_eq!(
        world
            .events
            .iter()
            .filter(|event| event.as_str() == "reminder_delivered")
            .count(),
        204
    );
    assert_eq!(
        world
            .events
            .iter()
            .filter(|event| event.as_str() == "reminder_duplicate_suppressed")
            .count(),
        0
    );
}
