use chrono::{Duration, Utc};
use uuid::Uuid;

use super::competence::{
    evaluate_competence, evaluate_handover, HandoverBlocker, HandoverItem, HandoverItemKey,
    HandoverRequest, HANDOVER_ITEMS,
};
use super::roles::RoleRegistry;
use crate::types::{TrainingRecord, TrainingType};

fn competent_report(user_id: Uuid) -> super::competence::CompetenceReport {
    super::competence::CompetenceReport {
        user_id,
        roles: vec!["security_admin".to_string()],
        required: Vec::new(),
        gaps: Vec::new(),
        compliant: true,
        checked_at: Utc::now(),
    }
}

fn all_items() -> Vec<HandoverItem> {
    HANDOVER_ITEMS
        .iter()
        .map(|key| HandoverItem {
            key: *key,
            done: true,
        })
        .collect()
}

fn handover_request(from: Uuid, to: Uuid) -> HandoverRequest {
    HandoverRequest {
        role: "security_admin".to_string(),
        from_user_id: from,
        to_user_id: to,
        items: all_items(),
        accepted_by: Some(to),
    }
}

fn record(
    user_id: Uuid,
    training_type: TrainingType,
    passed: bool,
    days_ago: i64,
    valid_until: Option<chrono::DateTime<Utc>>,
) -> TrainingRecord {
    TrainingRecord {
        id: Uuid::new_v4(),
        user_id,
        training_type,
        training_name: "training".to_string(),
        provider: None,
        score: Some(90),
        passed,
        completion_date: Utc::now() - Duration::days(days_ago),
        valid_until,
        certificate_url: None,
    }
}

#[test]
fn competence_is_keyed_by_the_real_rbac_role() {
    let user = Uuid::new_v4();
    let registry = RoleRegistry::seeded();
    assert!(registry.contains("security_admin"));

    let report = evaluate_competence(
        user,
        &["security_admin".to_string()],
        &[
            record(user, TrainingType::SecurityAwareness, true, 30, None),
            record(user, TrainingType::IncidentResponse, true, 30, None),
            record(user, TrainingType::RoleSpecific, true, 30, None),
        ],
        Utc::now(),
    );
    assert!(report.compliant, "unexpected gaps: {:?}", report.gaps);
    let required: Vec<TrainingType> = report
        .required
        .iter()
        .map(|requirement| requirement.training_type.clone())
        .collect();
    assert!(required.contains(&TrainingType::IncidentResponse));
}

#[test]
fn an_unrecognised_role_gets_the_stricter_fallback() {
    let user = Uuid::new_v4();
    let report = evaluate_competence(
        user,
        &["custom_reviewer".to_string()],
        &[record(user, TrainingType::SecurityAwareness, true, 10, None)],
        Utc::now(),
    );
    assert!(!report.compliant);
    assert!(report
        .gaps
        .iter()
        .any(|gap| gap.training_type == TrainingType::RoleSpecific));
}

#[test]
fn expired_or_failed_training_is_a_gap() {
    let user = Uuid::new_v4();
    let expired = evaluate_competence(
        user,
        &["standard_user".to_string()],
        &[record(
            user,
            TrainingType::SecurityAwareness,
            true,
            30,
            Some(Utc::now() - Duration::days(1)),
        )],
        Utc::now(),
    );
    assert!(!expired.compliant);

    let failed = evaluate_competence(
        user,
        &["standard_user".to_string()],
        &[record(
            user,
            TrainingType::SecurityAwareness,
            false,
            1,
            Some(Utc::now() + Duration::days(30)),
        )],
        Utc::now(),
    );
    assert!(!failed.compliant);
}

#[test]
fn guest_awareness_expires_sooner_than_the_annual_baseline() {
    let user = Uuid::new_v4();
    let report = evaluate_competence(
        user,
        &["guest_user".to_string()],
        &[record(user, TrainingType::SecurityAwareness, true, 200, None)],
        Utc::now(),
    );
    assert!(!report.compliant, "guest training older than 180 days expires");
}

#[test]
fn a_handover_requires_both_sides_to_be_competent_and_every_item_done() {
    let registry = RoleRegistry::seeded();
    let from = Uuid::new_v4();
    let to = Uuid::new_v4();
    let request = handover_request(from, to);

    let decision = evaluate_handover(
        &registry,
        &request,
        &competent_report(from),
        &competent_report(to),
    );
    assert!(decision.allowed, "unexpected blockers: {:?}", decision.blockers);

    let mut missing = request.clone();
    missing
        .items
        .retain(|item| item.key != HandoverItemKey::CredentialsRotated);
    let decision = evaluate_handover(
        &registry,
        &missing,
        &competent_report(from),
        &competent_report(to),
    );
    assert!(!decision.allowed);
    assert_eq!(
        decision.missing_items,
        vec![HandoverItemKey::CredentialsRotated]
    );
}

#[test]
fn a_handover_requires_both_people_to_hold_the_real_role() {
    let registry = RoleRegistry::seeded();
    let from = Uuid::new_v4();
    let to = Uuid::new_v4();
    let request = handover_request(from, to);

    let mut outgoing = competent_report(from);
    outgoing.roles = vec!["standard_user".to_string()];
    let decision = evaluate_handover(
        &registry,
        &request,
        &outgoing,
        &competent_report(to),
    );
    assert!(decision
        .blockers
        .contains(&HandoverBlocker::OutgoingRoleMissing));

    let mut incoming = competent_report(to);
    incoming.roles = vec!["standard_user".to_string()];
    let decision = evaluate_handover(
        &registry,
        &request,
        &competent_report(from),
        &incoming,
    );
    assert!(decision
        .blockers
        .contains(&HandoverBlocker::IncomingRoleMissing));
}

#[test]
fn a_handover_cannot_reuse_the_same_account_or_an_unknown_role() {
    let registry = RoleRegistry::seeded();
    let user = Uuid::new_v4();
    let mut request = handover_request(user, user);
    request.accepted_by = Some(user);
    let decision = evaluate_handover(
        &registry,
        &request,
        &competent_report(user),
        &competent_report(user),
    );
    assert!(decision.blockers.contains(&HandoverBlocker::SameUser));

    let from = Uuid::new_v4();
    let to = Uuid::new_v4();
    let mut request = handover_request(from, to);
    request.role = "invented_role".to_string();
    let decision = evaluate_handover(
        &registry,
        &request,
        &competent_report(from),
        &competent_report(to),
    );
    assert!(decision.blockers.iter().any(
        |blocker| matches!(blocker, HandoverBlocker::UnknownRole(role) if role.as_str() == "invented_role")
    ));
}

#[test]
fn a_handover_must_be_accepted_by_the_incoming_owner() {
    let registry = RoleRegistry::seeded();
    let from = Uuid::new_v4();
    let to = Uuid::new_v4();
    let mut request = handover_request(from, to);
    request.accepted_by = Some(from);
    let decision = evaluate_handover(
        &registry,
        &request,
        &competent_report(from),
        &competent_report(to),
    );
    assert!(decision
        .blockers
        .contains(&HandoverBlocker::IncomingNotAccepted));
}
