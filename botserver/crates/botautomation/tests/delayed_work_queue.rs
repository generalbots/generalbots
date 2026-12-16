//! #3573 — DB-free evidence for the approval-bound delayed-work queue.
//!
//! The fixture lives in `support/mod.rs`; these tests drive it end to end:
//! a job binds the reviewed action, immutable input revision and destination,
//! the queue re-decides at claim time and again immediately before the write,
//! a blocked job writes nothing, a retry commits exactly one result, and every
//! transition appends one audit event.

mod support;

use botautomation::delayed_authorization::Refusal;
use support::{
    execution, job_id, ApprovalState, Decision, DelayedJob, Execution, FakeQueue, JobBinding,
    JobState, Outcome, BRANCH, ORG, OTHER_BRANCH, OTHER_ORG,
};

#[test]
fn a_job_binds_the_approved_action_revision_and_destination() {
    let mut queue = FakeQueue::default();
    let id = job_id(1);
    queue.submit(DelayedJob::approved(id));

    let persisted = queue.persisted(id).expect("the queue persists the job");
    assert_eq!(persisted.binding.action, "send-report");
    assert_eq!(persisted.binding.input_revision, "rev-7");
    assert_eq!(persisted.binding.destination, "email:owner@example.org");

    // A legacy row has no reviewed binding and defaults to a fresh review.
    let mut legacy = FakeQueue::default();
    let legacy_id = job_id(2);
    legacy.submit(DelayedJob::legacy(legacy_id));
    assert_eq!(
        legacy
            .persisted(legacy_id)
            .expect("legacy row is persisted")
            .approval,
        ApprovalState::Missing
    );
}

#[test]
fn an_unchanged_approved_job_runs_once() {
    let mut queue = FakeQueue::default();
    let id = job_id(3);
    queue.submit(DelayedJob::approved(id));

    let outcome = queue.execute(id, &execution(), &execution());
    assert!(matches!(outcome, Outcome::Committed(_)));
    assert_eq!(queue.state_of(id), Some(JobState::Completed));
    assert_eq!(queue.writes.len(), 1);
    assert_eq!(queue.deliveries.len(), 1);
}

#[test]
fn a_changed_scope_blocks_the_run_and_writes_nothing() {
    for (bot_scope, expected) in [
        (Some((OTHER_ORG, BRANCH)), Refusal::OrgChanged),
        (Some((ORG, OTHER_BRANCH)), Refusal::BranchChanged),
        (None, Refusal::BotMissing),
    ] {
        let mut queue = FakeQueue::default();
        let id = job_id(4);
        queue.submit(DelayedJob::approved(id));
        let claim = Execution {
            bot_scope,
            ..execution()
        };

        let outcome = queue.execute(id, &claim, &execution());
        assert_eq!(outcome, Outcome::Refused(Decision::ScopeRefused(expected)));
        assert_eq!(queue.state_of(id), Some(JobState::Blocked));
        assert!(queue.writes.is_empty(), "a blocked job writes nothing");
        assert!(
            queue.deliveries.is_empty(),
            "a blocked job delivers nothing"
        );
        let codes: Vec<&str> = queue
            .audit_for(id)
            .iter()
            .map(|event| event.code())
            .collect();
        assert_eq!(codes, vec!["job-queued", "job-claimed", "job-blocked"]);
    }
}

#[test]
fn a_revoked_permission_blocks_before_the_side_effect() {
    let mut queue = FakeQueue::default();
    let id = job_id(5);
    queue.submit(DelayedJob::approved(id));

    // The permission was live at claim time and revoked before the write.
    let revoked = Execution {
        permission_revoked: true,
        ..execution()
    };
    let outcome = queue.execute(id, &execution(), &revoked);

    assert_eq!(outcome, Outcome::Refused(Decision::PermissionRevoked));
    assert_eq!(queue.state_of(id), Some(JobState::Blocked));
    assert!(
        queue.writes.is_empty(),
        "a revoked permission writes nothing"
    );
    assert!(
        queue.deliveries.is_empty(),
        "a revoked permission delivers nothing"
    );
}

#[test]
fn a_canceled_approval_never_runs() {
    let mut queue = FakeQueue::default();
    let id = job_id(6);
    let mut job = DelayedJob::approved(id);
    job.approval = ApprovalState::Canceled;
    queue.submit(job);

    let outcome = queue.execute(id, &execution(), &execution());
    assert_eq!(outcome, Outcome::Refused(Decision::ApprovalCanceled));
    assert_eq!(queue.state_of(id), Some(JobState::Canceled));
    assert!(
        queue.writes.is_empty(),
        "a canceled approval writes nothing"
    );
    assert!(
        queue.deliveries.is_empty(),
        "a canceled approval delivers nothing"
    );
    let codes: Vec<&str> = queue
        .audit_for(id)
        .iter()
        .map(|event| event.code())
        .collect();
    assert_eq!(codes, vec!["job-queued", "job-claimed", "job-canceled"]);
}

#[test]
fn a_changed_binding_requires_reapproval() {
    let changes = [
        JobBinding::approved("delete-report", "rev-7", "email:owner@example.org"),
        JobBinding::approved("send-report", "rev-8", "email:owner@example.org"),
        JobBinding::approved("send-report", "rev-7", "whatsapp:owner@example.org"),
    ];
    for changed in changes {
        let mut queue = FakeQueue::default();
        let id = job_id(7);
        queue.submit(DelayedJob::approved(id));
        let before_write = Execution {
            binding: changed,
            ..execution()
        };

        let outcome = queue.execute(id, &execution(), &before_write);
        assert_eq!(outcome, Outcome::Refused(Decision::ReapprovalNeeded));
        assert_eq!(queue.state_of(id), Some(JobState::ReapprovalNeeded));
        assert!(queue.writes.is_empty(), "a changed binding writes nothing");
        assert!(
            queue.deliveries.is_empty(),
            "a changed binding delivers nothing"
        );
        let codes: Vec<&str> = queue
            .audit_for(id)
            .iter()
            .map(|event| event.code())
            .collect();
        assert_eq!(
            codes,
            vec![
                "job-queued",
                "job-claimed",
                "job-authorized",
                "job-reapproval-needed"
            ]
        );
    }
}

#[test]
fn a_retry_commits_exactly_one_result() {
    let mut queue = FakeQueue::default();
    let id = job_id(8);
    queue.submit(DelayedJob::approved(id));

    // First attempt is blocked before the write, so it commits nothing.
    let revoked = Execution {
        permission_revoked: true,
        ..execution()
    };
    let blocked = queue.execute(id, &execution(), &revoked);
    assert_eq!(blocked, Outcome::Refused(Decision::PermissionRevoked));
    assert!(queue.writes.is_empty());
    assert!(queue.deliveries.is_empty());

    // The retry commits once; the second retry finds the same result.
    let first = queue.execute(id, &execution(), &execution());
    let Outcome::Committed(first_result) = first else {
        panic!("the retry must commit");
    };
    assert_eq!(first_result.job_id, id);
    assert_eq!(
        first_result.binding,
        JobBinding::approved("send-report", "rev-7", "email:owner@example.org")
    );
    let second = queue.execute(id, &execution(), &execution());

    assert_eq!(second, Outcome::Duplicate(first_result.clone()));
    assert_eq!(queue.writes.len(), 1);
    assert_eq!(queue.results.len(), 1);
    assert_eq!(queue.deliveries.len(), 1);
    assert_eq!(queue.writes[0], first_result);
    assert_eq!(
        queue
            .audit
            .iter()
            .filter(|event| event.code() == "job-completed")
            .count(),
        1
    );
    assert_eq!(
        queue
            .audit
            .iter()
            .filter(|event| event.code() == "job-duplicate-suppressed")
            .count(),
        1
    );
}

#[test]
fn every_transition_appends_one_audit_event() {
    let mut queue = FakeQueue::default();
    let id = job_id(9);
    queue.submit(DelayedJob::approved(id));
    let _ = queue.execute(id, &execution(), &execution());

    let codes: Vec<&str> = queue
        .audit_for(id)
        .iter()
        .map(|event| event.code())
        .collect();
    assert_eq!(
        codes,
        vec![
            "job-queued",
            "job-claimed",
            "job-authorized",
            "job-completed"
        ]
    );
    assert!(queue
        .audit_for(id)
        .iter()
        .all(|event| !event.reason.contains('@')));
    assert!(queue
        .audit_for(id)
        .iter()
        .all(|event| !event.code().contains(&id.to_string())));

    // A blocked attempt records the refusal as its own transition.
    let mut blocked = FakeQueue::default();
    let blocked_id = job_id(10);
    blocked.submit(DelayedJob::approved(blocked_id));
    let _ = blocked.execute(
        blocked_id,
        &execution(),
        &Execution {
            permission_revoked: true,
            ..execution()
        },
    );
    let blocked_codes: Vec<&str> = blocked
        .audit_for(blocked_id)
        .iter()
        .map(|event| event.code())
        .collect();
    assert_eq!(
        blocked_codes,
        vec!["job-queued", "job-claimed", "job-authorized", "job-blocked"]
    );
}

#[test]
fn an_unknown_job_has_no_effect() {
    let mut queue = FakeQueue::default();
    assert_eq!(
        queue.execute(uuid::Uuid::nil(), &execution(), &execution()),
        Outcome::Unknown
    );
    assert!(queue.writes.is_empty());
    assert!(queue.deliveries.is_empty());
}
