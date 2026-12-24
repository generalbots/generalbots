//! Regression tests for #4311 redistribution semantics. These stay pure so
//! they run without a database and never invent capacity for unknown people.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::redistribution::{
    evaluate_redistribution, remaining_hours, ExclusionReason, RedistributionCandidateInput,
    RedistributionPolicy, RedistributionTask,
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
