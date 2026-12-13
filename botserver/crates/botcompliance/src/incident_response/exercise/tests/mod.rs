//! Offline tabletop tests. They exercise the state machine, the role gate and
//! the sanitized projection without a database, a network or a real event.

mod recovery;

use super::exercise::*;
use super::{IncidentSeverity, Utc};
use chrono::Duration;
use std::collections::BTreeMap;

fn roles() -> ExerciseRoles {
    let mut decision_owners = BTreeMap::new();
    decision_owners.insert(DecisionKind::Escalate, "escalation_owner".to_string());
    decision_owners.insert(
        DecisionKind::PreserveEvidence,
        "evidence_custodian".to_string(),
    );
    decision_owners.insert(
        DecisionKind::ReviewCommunication,
        "communication_reviewer".to_string(),
    );
    decision_owners.insert(
        DecisionKind::AuthorizeRecovery,
        "recovery_authorizer".to_string(),
    );
    decision_owners.insert(DecisionKind::VerifyService, "service_verifier".to_string());

    ExerciseRoles {
        triage_owner: "triage_owner".to_string(),
        incident_commander: "incident_commander".to_string(),
        alternate_incident_commander: "deputy_incident_commander".to_string(),
        notification_liaison: "government_liaison".to_string(),
        decision_owners,
    }
}

fn criteria() -> Vec<SeverityCriterion> {
    SeverityCriterion::predefined_incident_criteria()
}

fn prepare_request() -> PrepareExerciseRequest {
    PrepareExerciseRequest {
        title: "Protected-information service disruption".to_string(),
        scenario: ExerciseScenario {
            title: "Synthetic storage outage".to_string(),
            narrative: "A synthetic storage node stops serving while protected records are queued."
                .to_string(),
            synthetic: true,
            involves_protected_information: true,
            affected_scope: vec!["drive".to_string(), "mail".to_string()],
            synthetic_events: vec![
                "Alert: storage node reports repeated failed writes.".to_string(),
                "Support reports a customer cannot open a protected document.".to_string(),
            ],
        },
        severity_criteria: criteria(),
        roles: roles(),
        notifications: Vec::new(),
    }
}

async fn prepared(service: &IncidentExerciseService) -> IncidentExercise {
    service
        .prepare_exercise(prepare_request())
        .await
        .expect("a valid synthetic scenario must be accepted")
}

fn detection(indicators: EventIndicators, summary: &str) -> DetectEventRequest {
    DetectEventRequest {
        actor_role: "triage_owner".to_string(),
        indicators,
        public_summary: summary.to_string(),
        restricted_detail: "synthetic detector output".to_string(),
    }
}

fn security_incident() -> DetectEventRequest {
    detection(
        EventIndicators {
            protected_information_involved: true,
            unauthorized_access: true,
            ..EventIndicators::default()
        },
        "Synthetic detector reports unauthorized access to protected records.",
    )
}

async fn escalated(service: &IncidentExerciseService, id: uuid::Uuid) -> IncidentExercise {
    service
        .record_detection(id, security_incident())
        .await
        .expect("detection must be accepted");
    service
        .escalate(
            id,
            EscalateRequest {
                actor_role: "escalation_owner".to_string(),
                severity: IncidentSeverity::High,
                public_summary: "Synthetic incident declared at high severity.".to_string(),
                restricted_detail: "severity rationale recorded in the private log".to_string(),
            },
        )
        .await
        .expect("a classified security incident must escalate")
}

async fn through_recovery(service: &IncidentExerciseService, id: uuid::Uuid) -> IncidentExercise {
    escalated(service, id).await;
    recovery_after_escalation(service, id).await
}

async fn recovery_after_escalation(
    service: &IncidentExerciseService,
    id: uuid::Uuid,
) -> IncidentExercise {
    service
        .preserve_evidence(
            id,
            PreserveEvidenceRequest {
                actor_role: "evidence_custodian".to_string(),
                reference: "case://synthetic/2026-001".to_string(),
                hash: Some("sha256:synthetic".to_string()),
                custody_owner: "evidence_custodian".to_string(),
                public_summary: "Synthetic evidence preserved under custody.".to_string(),
                restricted_detail: "custody hand-off recorded".to_string(),
            },
        )
        .await
        .expect("evidence preservation is allowed after escalation");
    service
        .review_communication(
            id,
            ReviewDecisionRequest {
                actor_role: "communication_reviewer".to_string(),
                approved: true,
                public_summary: "Synthetic communication reviewed and approved.".to_string(),
                restricted_detail: "draft and recipient approval recorded".to_string(),
            },
        )
        .await
        .expect("communication review follows evidence preservation");
    service
        .authorize_recovery(
            id,
            ReviewDecisionRequest {
                actor_role: "recovery_authorizer".to_string(),
                approved: true,
                public_summary: "Synthetic recovery authorized after review.".to_string(),
                restricted_detail: "recovery plan approved".to_string(),
            },
        )
        .await
        .expect("recovery follows an approved communication review")
}

async fn verified(service: &IncidentExerciseService, id: uuid::Uuid) -> IncidentExercise {
    through_recovery(service, id).await;
    service
        .verify_service(
            id,
            VerifyServiceRequest {
                actor_role: "service_verifier".to_string(),
                checks: vec![
                    "synthetic health endpoint answers".to_string(),
                    "synthetic protected document opens".to_string(),
                ],
                passed: true,
                public_summary: "Synthetic service checks passed after recovery.".to_string(),
                restricted_detail: "check output retained privately".to_string(),
            },
        )
        .await
        .expect("service verification follows authorized recovery")
}

#[test]
fn the_classifier_separates_support_security_and_disclosure() {
    assert_eq!(
        EventIndicators {
            customer_reported: true,
            ..EventIndicators::default()
        }
        .classify(),
        EventClassification::SupportRequest
    );
    assert_eq!(
        EventIndicators {
            protected_information_involved: true,
            ..EventIndicators::default()
        }
        .classify(),
        EventClassification::SecurityIncident
    );
    assert_eq!(
        EventIndicators {
            disclosure_coordinated: true,
            protected_information_involved: true,
            ..EventIndicators::default()
        }
        .classify(),
        EventClassification::CoordinatedDisclosure
    );
    assert_eq!(
        EventIndicators {
            active_exploitation: true,
            ..EventIndicators::default()
        }
        .classify(),
        EventClassification::SecurityIncident
    );
}

#[tokio::test]
async fn preparing_an_exercise_rejects_unsynthetic_or_unowned_scenarios() {
    let service = IncidentExerciseService::new();

    let mut unsynthetic = prepare_request();
    unsynthetic.scenario.synthetic = false;
    assert!(matches!(
        service.prepare_exercise(unsynthetic).await,
        Err(ExerciseError::Validation(_))
    ));

    let mut no_protected_data = prepare_request();
    no_protected_data.scenario.involves_protected_information = false;
    assert!(matches!(
        service.prepare_exercise(no_protected_data).await,
        Err(ExerciseError::Validation(_))
    ));

    let mut unowned = prepare_request();
    unowned
        .roles
        .decision_owners
        .remove(&DecisionKind::VerifyService);
    assert!(matches!(
        service.prepare_exercise(unowned).await,
        Err(ExerciseError::Validation(_))
    ));

    let mut same_commander = prepare_request();
    same_commander.roles.alternate_incident_commander =
        same_commander.roles.incident_commander.clone();
    assert!(matches!(
        service.prepare_exercise(same_commander).await,
        Err(ExerciseError::Validation(_))
    ));
}

#[tokio::test]
async fn a_support_request_is_routed_instead_of_escalated() {
    let service = IncidentExerciseService::new();
    let exercise = prepared(&service).await;

    let detected = service
        .record_detection(
            exercise.id,
            detection(
                EventIndicators::default(),
                "Synthetic password-reset request.",
            ),
        )
        .await
        .expect("detection must be accepted");
    assert_eq!(
        detected.classification,
        Some(EventClassification::SupportRequest)
    );

    let error = service
        .escalate(
            exercise.id,
            EscalateRequest {
                actor_role: "escalation_owner".to_string(),
                severity: IncidentSeverity::High,
                public_summary: "Should not escalate.".to_string(),
                restricted_detail: "not a security incident".to_string(),
            },
        )
        .await
        .expect_err("a support request must not be escalated");
    assert_eq!(
        error,
        ExerciseError::NotSecurityIncident {
            classification: EventClassification::SupportRequest
        }
    );

    let routed = service
        .route_to_support(
            exercise.id,
            ReviewDecisionRequest {
                actor_role: "triage_owner".to_string(),
                approved: true,
                public_summary: "Synthetic request routed to support.".to_string(),
                restricted_detail: "support queue reference".to_string(),
            },
        )
        .await
        .expect("support request must route");
    assert_eq!(routed.phase, ExercisePhase::RoutedToSupport);

    let closed = service
        .close_exercise(
            exercise.id,
            CloseExerciseRequest {
                actor_role: "incident_commander".to_string(),
                public_summary: "Synthetic support request closed.".to_string(),
                restricted_detail: "support closure reference".to_string(),
            },
        )
        .await
        .expect("a routed support request may close");
    assert_eq!(closed.phase, ExercisePhase::Closed);
    assert!(closed.closed_at.is_some());
}
