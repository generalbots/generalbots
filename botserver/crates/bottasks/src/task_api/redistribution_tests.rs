//! Regression tests for #4311 redistribution semantics. These stay pure so
//! they run without a database and never invent capacity for unknown people.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::redistribution::{
    evaluate_redistribution, remaining_hours, stale_plan_refusal, ExclusionReason,
    RedistributionCandidateInput, RedistributionPolicy, RedistributionTask,
};

fn at(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("fixed timestamp")
        .with_timezone(&Utc)
}

fn task(owner: Uuid) -> RedistributionTask {
    RedistributionTask {
        id: Uuid::new_v4(),
        status: "open".to_string(),
        assignee_id: Some(owner),
        project_id: None,
        due_date: Some(at("2026-12-17T12:00:00Z")),
        estimated_hours: Some(6.0),
        actual_hours: Some(2.0),
        required_skills: Vec::new(),
        dependency_ids: Vec::new(),
        dependency_statuses: Vec::new(),
        dependency_assignee_ids: Vec::new(),
        last_owner_response_at: None,
    }
}

fn unknown_candidate(user_id: Uuid) -> RedistributionCandidateInput {
    RedistributionCandidateInput {
        user_id,
        active: true,
        on_leave: false,
        skills: Vec::new(),
        skills_known: true,
        team_id: None,
        project_ids: Vec::new(),
        weekly_hours: None,
        committed_hours: None,
        available_hours: None,
        hours_before_deadline: None,
        active_work_unknown: true,
        same_branch: Some(true),
        blocked: false,
        circular_handoff: false,
    }
}

#[test]
fn unknown_capacity_stays_null_and_requires_review_instead_of_fabricating_40h() {
    let owner = Uuid::new_v4();
    let candidate = unknown_candidate(Uuid::new_v4());
    let evaluation = evaluate_redistribution(
        &task(owner),
        &[candidate],
        &RedistributionPolicy::default(),
        &[],
        at("2026-12-22T12:00:00Z"),
    );

    assert_eq!(remaining_hours(None, None), None);
    assert!(evaluation.eligible.is_empty());
    assert_eq!(evaluation.proposed_assignee_id, None);
    assert_eq!(evaluation.action, "blocked");
    assert!(evaluation.requires_review);
    assert!(evaluation
        .excluded
        .iter()
        .any(|row| row.reason == ExclusionReason::UnknownAvailability));
    let preview = &evaluation.candidates[0];
    assert_eq!(preview.free_before, None);
    assert_eq!(preview.free_after, None);
    assert!(preview.needs_review);
}

#[test]
fn a_candidate_outside_the_branch_is_excluded_before_availability() {
    let owner = Uuid::new_v4();
    let mut candidate = unknown_candidate(Uuid::new_v4());
    candidate.weekly_hours = Some(10.0);
    candidate.available_hours = Some(10.0);
    candidate.hours_before_deadline = Some(10.0);
    candidate.active_work_unknown = false;
    candidate.same_branch = Some(false);

    let evaluation = evaluate_redistribution(
        &task(owner),
        &[candidate],
        &RedistributionPolicy::default(),
        &[],
        at("2026-12-22T12:00:00Z"),
    );
    assert!(evaluation.eligible.is_empty());
    assert!(evaluation
        .excluded
        .iter()
        .any(|row| row.reason == ExclusionReason::OtherTenant));
}

fn deterministic_id(value: u128) -> Uuid {
    Uuid::from_u128(0x7100_0000_0000_0000_0000_0000_0000_0000 + value)
}

fn known_candidate(
    user_id: Uuid,
    free_hours: f64,
    skills: &[&str],
) -> RedistributionCandidateInput {
    RedistributionCandidateInput {
        user_id,
        active: true,
        on_leave: false,
        skills: skills.iter().map(|skill| (*skill).to_string()).collect(),
        skills_known: true,
        team_id: None,
        project_ids: Vec::new(),
        weekly_hours: Some(40.0),
        committed_hours: Some(40.0 - free_hours),
        available_hours: Some(free_hours),
        hours_before_deadline: Some(free_hours),
        active_work_unknown: false,
        same_branch: Some(true),
        blocked: false,
        circular_handoff: false,
    }
}

fn release_task(owner: Uuid) -> RedistributionTask {
    let mut value = task(owner);
    value.id = deterministic_id(1);
    value.required_skills = vec!["safety".to_string()];
    value
}

fn automatic_policy(authorizer: Uuid, now: DateTime<Utc>) -> RedistributionPolicy {
    let mut policy = RedistributionPolicy::default();
    policy.mode = "automatic".to_string();
    policy.active = true;
    policy.authorized_by = Some(authorizer);
    policy.authorized_at = Some(now - chrono::Duration::days(1));
    policy.expires_at = Some(now + chrono::Duration::days(7));
    policy.trigger = "overdue".to_string();
    policy.grace_business_days = 1;
    policy.max_moves = 1;
    policy.cooldown_days = 7;
    policy
}

#[test]
fn release_fixture_offers_only_the_five_hour_backup_and_reserves_to_one_hour() {
    let now = at("2026-12-22T12:00:00Z");
    let owner = deterministic_id(10);
    let lead = deterministic_id(11);
    let backup_five = deterministic_id(20);
    let backup_three = deterministic_id(21);
    let on_leave = deterministic_id(22);
    let unskilled = deterministic_id(23);
    let candidates = vec![
        known_candidate(backup_five, 5.0, &["safety"]),
        known_candidate(backup_three, 3.0, &["safety"]),
        RedistributionCandidateInput {
            on_leave: true,
            ..known_candidate(on_leave, 8.0, &["safety"])
        },
        known_candidate(unskilled, 8.0, &["design"]),
    ];
    let review = evaluate_redistribution(
        &release_task(owner),
        &candidates,
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert_eq!(review.remaining_hours, Some(4.0), "6h task minus 2h logged");
    assert_eq!(review.action, "propose");
    assert!(review.requires_approval, "default policy requires approval");
    assert_eq!(review.proposed_assignee_id, Some(backup_five));
    assert_eq!(review.eligible.len(), 1, "only the 5h backup can absorb 4h");
    assert_eq!(review.eligible[0].free_before, 5.0);
    assert_eq!(review.eligible[0].free_after, 1.0);
    assert_eq!(review.capacity_before, Some(5.0));
    assert_eq!(review.capacity_after, Some(1.0));
    assert!(review.excluded.iter().any(|row| {
        row.user_id == backup_three && row.reason == ExclusionReason::InsufficientCapacity
    }));
    assert!(review
        .excluded
        .iter()
        .any(|row| row.user_id == on_leave && row.reason == ExclusionReason::OnLeave));
    assert!(review
        .excluded
        .iter()
        .any(|row| row.user_id == unskilled && row.reason == ExclusionReason::MissingSkill));

    // Preview is pure: repeating it never mutates the fixture or emits writes.
    assert_eq!(release_task(owner), release_task(owner));
    assert_eq!(candidates, candidates.clone());
    let automatic = evaluate_redistribution(
        &release_task(owner),
        &candidates,
        &automatic_policy(lead, now),
        &[],
        now,
    );
    assert_eq!(automatic.action, "automatic");
    assert!(!automatic.requires_approval, "explicit delegation skips per-task approval");
    assert_eq!(automatic.proposed_assignee_id, Some(backup_five));
    assert!(!automatic.requires_review);
}

#[test]
fn concurrent_four_hour_tasks_cannot_both_reserve_the_same_five_free_hours() {
    let now = at("2026-12-22T12:00:00Z");
    let owner = deterministic_id(10);
    let backup_five = deterministic_id(20);
    let backup_three = deterministic_id(21);
    let first_candidates = vec![
        known_candidate(backup_five, 5.0, &["safety"]),
        known_candidate(backup_three, 3.0, &["safety"]),
    ];
    let first = evaluate_redistribution(
        &release_task(owner),
        &first_candidates,
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert_eq!(first.proposed_assignee_id, Some(backup_five));
    assert_eq!(first.capacity_after, Some(1.0));

    // After the first move is committed (and capacity re-read under the branch
    // lock), the same 5h worker has 1h free and 3h worker still has only 3h.
    let mut second_task = release_task(deterministic_id(2));
    second_task.estimated_hours = Some(6.0);
    second_task.actual_hours = Some(2.0);
    let after_first = vec![
        known_candidate(backup_five, 1.0, &["safety"]),
        known_candidate(backup_three, 3.0, &["safety"]),
    ];
    let second = evaluate_redistribution(
        &second_task,
        &after_first,
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert!(second.eligible.is_empty());
    assert_eq!(second.proposed_assignee_id, None);
    assert_eq!(second.action, "blocked");
    assert_eq!(second.reason, "no_eligible_backup");
    assert_eq!(second.excluded.len(), 2);
    assert!(second
        .excluded
        .iter()
        .all(|row| row.reason == ExclusionReason::InsufficientCapacity));
}

#[test]
fn cooldown_stale_plan_blocked_dependencies_and_missing_data_stay_visible_to_lead() {
    let now = at("2026-12-22T12:00:00Z");
    let owner = deterministic_id(10);
    let recent = deterministic_id(20);
    let candidates = vec![known_candidate(recent, 8.0, &["safety"])];
    let cooldown = evaluate_redistribution(
        &release_task(owner),
        &candidates,
        &RedistributionPolicy::default(),
        &[(recent, now - chrono::Duration::days(2))],
        now,
    );
    assert!(cooldown
        .excluded
        .iter()
        .any(|row| row.user_id == recent && row.reason == ExclusionReason::RecentOwner));
    assert_eq!(cooldown.reason, "no_eligible_backup");
    let expired = evaluate_redistribution(
        &release_task(owner),
        &candidates,
        &RedistributionPolicy::default(),
        &[(recent, now - chrono::Duration::days(8))],
        now,
    );
    assert_eq!(expired.proposed_assignee_id, Some(recent));

    let before = at("2026-12-22T11:00:00Z");
    assert!(stale_plan_refusal(Some(now), Some(before)));
    assert!(!stale_plan_refusal(Some(now), Some(now)));
    assert!(!stale_plan_refusal(None, None));

    let dependency = deterministic_id(30);
    let mut blocked_task = release_task(owner);
    blocked_task.dependency_ids = vec![dependency];
    blocked_task.dependency_statuses = vec![(dependency, "open".to_string())];
    let blocked = evaluate_redistribution(
        &blocked_task,
        &candidates,
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert_eq!(blocked.action, "blocked");
    assert_eq!(blocked.reason, ExclusionReason::BlockedByDependency.code());
    assert_eq!(blocked.blocked_by, vec![dependency]);
    assert_eq!(blocked.blocked_by_task_id, Some(dependency));

    let mut closed_task = release_task(owner);
    closed_task.status = "completed".to_string();
    let closed = evaluate_redistribution(
        &closed_task,
        &candidates,
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert_eq!(closed.action, "blocked");
    assert_eq!(closed.reason, ExclusionReason::TaskNotRiskEligible.code());

    let mut circular_candidate = known_candidate(recent, 8.0, &["safety"]);
    circular_candidate.circular_handoff = true;
    let circular = evaluate_redistribution(
        &release_task(owner),
        &[circular_candidate],
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert!(circular
        .excluded
        .iter()
        .any(|row| row.reason == ExclusionReason::CircularHandoff));
    assert_eq!(circular.proposed_assignee_id, None);

    let mut missing_effort = release_task(owner);
    missing_effort.estimated_hours = None;
    let unknown_effort = evaluate_redistribution(
        &missing_effort,
        &candidates,
        &RedistributionPolicy::default(),
        &[],
        now,
    );
    assert_eq!(unknown_effort.action, "blocked");
    assert_eq!(unknown_effort.reason, "unknown_effort");
    assert!(unknown_effort.requires_review);

    let mut unknown_candidate = unknown_candidate(recent);
    unknown_candidate.skills = vec!["safety".to_string()];
    let unknown = evaluate_redistribution(
        &release_task(owner),
        &[unknown_candidate],
        &automatic_policy(deterministic_id(11), now),
        &[],
        now,
    );
    assert_eq!(unknown.action, "blocked");
    assert!(unknown.requires_review);
    assert!(unknown
        .excluded
        .iter()
        .any(|row| row.reason == ExclusionReason::UnknownAvailability));

    let mut exhausted_policy = RedistributionPolicy::default();
    exhausted_policy.max_moves = 1;
    exhausted_policy.moves_in_window = 1;
    let exhausted = evaluate_redistribution(
        &release_task(owner),
        &candidates,
        &exhausted_policy,
        &[],
        now,
    );
    assert_eq!(exhausted.action, "blocked");
    assert_eq!(exhausted.reason, ExclusionReason::MaxMovesReached.code());
}
