use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
}

fn observation() -> AuditFinding {
    AuditFinding {
        id: "OBS-001".to_string(),
        audit_id: "AUD-2027-01".to_string(),
        evidence_ref: "EVID-001".to_string(),
        requirement: "A.5.15 access control".to_string(),
        kind: FindingKind::Observation,
        description: "One sample lacked a ticket; no failure observed".to_string(),
        correction: None,
        nonconformity: None,
        state: FindingState::Open,
        issue_closed: true,
        reopened_count: 0,
        opened_on: date(2027, 7, 5),
        closed_on: None,
    }
}

fn nonconformity() -> AuditFinding {
    AuditFinding {
        id: "NC-001".to_string(),
        audit_id: "AUD-2027-01".to_string(),
        evidence_ref: "EVID-002".to_string(),
        requirement: "A.5.15 access control".to_string(),
        kind: FindingKind::Nonconformity,
        description: "Leaver retained access for nine days".to_string(),
        correction: Some("Access removed and sessions revoked".to_string()),
        nonconformity: Some(Nonconformity {
            cause_analysis: "Offboarding checklist bypassed".to_string(),
            corrective_action: CorrectiveAction {
                action: "Gate the identity workflow on the checklist".to_string(),
                owner_role: "identity operations".to_string(),
                target_date: date(2027, 8, 31),
                status: CorrectiveActionStatus::Implemented,
                effectiveness_test: None,
            },
        }),
        state: FindingState::VerificationPending,
        issue_closed: true,
        reopened_count: 0,
        opened_on: date(2027, 7, 5),
        closed_on: None,
    }
}

fn test(outcome: EffectivenessOutcome, verifier: &str) -> EffectivenessTest {
    EffectivenessTest {
        method: "sample re-test".to_string(),
        evidence_ref: "EVID-010".to_string(),
        verified_on: date(2027, 9, 5),
        verified_by_role: verifier.to_string(),
        outcome,
    }
}

#[test]
fn an_observation_is_separate_and_closes_without_a_corrective_action() {
    let mut observation = observation();
    assert!(observation.validate().is_empty());
    let transition = observation
        .close_observation(date(2027, 7, 6))
        .unwrap_or_else(|defects| panic!("{defects:?}"));
    assert_eq!(transition.state, FindingState::Closed);
    assert_eq!(observation.closed_on, Some(date(2027, 7, 6)));
}

#[test]
fn an_observation_carrying_a_nonconformity_is_rejected() {
    let mut observation = observation();
    observation.nonconformity = nonconformity().nonconformity;
    assert!(observation
        .validate()
        .iter()
        .any(|defect| defect.field == "finding.nonconformity"));
}

#[test]
fn a_nonconformity_needs_correction_cause_action_owner_and_date() {
    let mut finding = nonconformity();
    finding.correction = None;
    if let Some(nonconformity) = &mut finding.nonconformity {
        nonconformity.cause_analysis = "  ".to_string();
        nonconformity.corrective_action.action = String::new();
        nonconformity.corrective_action.owner_role = String::new();
        nonconformity.corrective_action.target_date = date(2027, 7, 1);
    }
    let defects = finding.validate();
    assert!(defects
        .iter()
        .any(|defect| defect.field == "finding.correction"));
    assert!(defects
        .iter()
        .any(|defect| defect.field == "nonconformity.cause_analysis"));
    assert!(defects
        .iter()
        .any(|defect| defect.field == "corrective_action.action"));
    assert!(defects
        .iter()
        .any(|defect| defect.field == "corrective_action.owner_role"));
    assert!(defects
        .iter()
        .any(|defect| defect.field == "corrective_action.target_date"));
}

#[test]
fn a_closed_issue_does_not_close_a_nonconformity() {
    let mut finding = nonconformity();
    assert!(finding.issue_closed);
    assert_eq!(finding.state, FindingState::VerificationPending);
    let defects = finding
        .verify_effectiveness(test(EffectivenessOutcome::Inconclusive, "internal audit"))
        .err()
        .unwrap_or_default();
    assert!(defects.is_empty() || defects.iter().all(|defect| defect.subject_id == "NC-001"));
    assert_ne!(finding.state, FindingState::Closed);
}

#[test]
fn a_marked_closed_issue_without_verification_fails_validation() {
    let mut finding = nonconformity();
    finding.issue_closed = true;
    finding.state = FindingState::Closed;
    finding.closed_on = Some(date(2027, 8, 1));
    let defects = finding.validate();
    assert!(defects
        .iter()
        .any(|defect| defect.field == "effectiveness_test"));
}

#[test]
fn an_ineffective_action_reopens_the_finding() {
    let mut finding = nonconformity();
    let transition = finding
        .verify_effectiveness(test(EffectivenessOutcome::Ineffective, "internal audit"))
        .unwrap_or_else(|defects| panic!("{defects:?}"));
    assert!(transition.reopened);
    assert_eq!(finding.state, FindingState::Open);
    assert_eq!(finding.reopened_count, 1);
    assert_eq!(
        finding
            .nonconformity
            .as_ref()
            .map(|value| value.corrective_action.status),
        Some(CorrectiveActionStatus::Reopened)
    );
    assert_eq!(finding.closed_on, None);
}

#[test]
fn only_an_effective_independent_test_closes_a_nonconformity() {
    let mut finding = nonconformity();
    let transition = finding
        .verify_effectiveness(test(EffectivenessOutcome::Effective, "internal audit"))
        .unwrap_or_else(|defects| panic!("{defects:?}"));
    assert!(!transition.reopened);
    assert_eq!(finding.state, FindingState::Closed);
    assert_eq!(finding.closed_on, Some(date(2027, 9, 5)));
    assert_eq!(
        finding
            .nonconformity
            .as_ref()
            .map(|value| value.corrective_action.status),
        Some(CorrectiveActionStatus::VerifiedEffective)
    );
}

#[test]
fn the_action_owner_cannot_verify_their_own_action() {
    let mut finding = nonconformity();
    let defects = finding
        .verify_effectiveness(test(EffectivenessOutcome::Effective, "identity operations"))
        .err()
        .unwrap_or_default();
    assert!(defects
        .iter()
        .any(|defect| defect.field == "effectiveness_test.verified_by_role"));
    assert_eq!(finding.state, FindingState::VerificationPending);
}
