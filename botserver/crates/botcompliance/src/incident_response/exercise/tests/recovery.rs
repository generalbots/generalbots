use super::*;

#[tokio::test]
async fn the_security_ladder_requires_ordered_owner_decisions() {
    let service = IncidentExerciseService::new();
    let exercise = prepared(&service).await;
    assert_eq!(exercise.phase, ExercisePhase::Prepared);

    let error = service
        .authorize_recovery(
            exercise.id,
            ReviewDecisionRequest {
                actor_role: "recovery_authorizer".to_string(),
                approved: true,
                public_summary: "Premature recovery.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("recovery cannot happen before detection");
    assert!(matches!(error, ExerciseError::InvalidPhase { .. }));

    let detected = service
        .record_detection(exercise.id, security_incident())
        .await
        .expect("detection must be accepted");
    assert_eq!(detected.phase, ExercisePhase::Detected);
    assert_eq!(
        detected.classification,
        Some(EventClassification::SecurityIncident)
    );

    let error = service
        .preserve_evidence(
            exercise.id,
            PreserveEvidenceRequest {
                actor_role: "evidence_custodian".to_string(),
                reference: "case://synthetic/2026-002".to_string(),
                hash: None,
                custody_owner: "evidence_custodian".to_string(),
                public_summary: "Premature evidence.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("evidence follows escalation");
    assert!(matches!(error, ExerciseError::InvalidPhase { .. }));

    let error = service
        .verify_service(
            exercise.id,
            VerifyServiceRequest {
                actor_role: "service_verifier".to_string(),
                checks: vec!["premature".to_string()],
                passed: true,
                public_summary: "Premature verification.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("verification needs authorized recovery first");
    assert!(matches!(error, ExerciseError::InvalidPhase { .. }));

    service
        .escalate(
            exercise.id,
            EscalateRequest {
                actor_role: "escalation_owner".to_string(),
                severity: IncidentSeverity::High,
                public_summary: "Synthetic incident declared at high severity.".to_string(),
                restricted_detail: "severity rationale recorded in the private log".to_string(),
            },
        )
        .await
        .expect("the detected event escalates after evidence review");
    let through_recovery = recovery_after_escalation(&service, exercise.id).await;
    assert_eq!(through_recovery.phase, ExercisePhase::RecoveryAuthorized);
}

#[tokio::test]
async fn a_security_exercise_needs_lessons_and_an_effective_recheck() {
    let service = IncidentExerciseService::new();
    let exercise = prepared(&service).await;
    verified(&service, exercise.id).await;

    let error = service
        .close_exercise(
            exercise.id,
            CloseExerciseRequest {
                actor_role: "incident_commander".to_string(),
                public_summary: "Close without lessons.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("lessons are mandatory");
    assert_eq!(error, ExerciseError::NoLessons);

    let lesson = service
        .record_lesson(
            exercise.id,
            LessonRequest {
                actor_role: "incident_commander".to_string(),
                observation: "Synthetic alert lacked a runbook owner.".to_string(),
                remediation_owner: "service_verifier".to_string(),
                due_at: Utc::now() + Duration::days(7),
                public_summary: "Synthetic lesson recorded with an owner and due date.".to_string(),
                restricted_detail: "remediation ticket reference".to_string(),
            },
        )
        .await
        .expect("a verified exercise accepts lessons");
    assert_eq!(lesson.status, CorrectiveActionStatus::Open);

    let error = service
        .close_exercise(
            exercise.id,
            CloseExerciseRequest {
                actor_role: "incident_commander".to_string(),
                public_summary: "Close before recheck.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("the recheck is still pending");
    assert_eq!(error, ExerciseError::EffectivenessRecheckPending);

    let rechecked = service
        .record_effectiveness_recheck(
            exercise.id,
            EffectivenessRecheckRequest {
                actor_role: "service_verifier".to_string(),
                lesson_id: lesson.id,
                outcome: RecheckOutcome::Effective,
                public_summary: "Synthetic recheck proves the new owner responds.".to_string(),
                restricted_detail: "recheck evidence reference".to_string(),
            },
        )
        .await
        .expect("the verifier records the recheck");
    assert_eq!(rechecked.status, CorrectiveActionStatus::Completed);

    let closed = service
        .close_exercise(
            exercise.id,
            CloseExerciseRequest {
                actor_role: "incident_commander".to_string(),
                public_summary: "Synthetic exercise closed with effective corrective action."
                    .to_string(),
                restricted_detail: "closure reference".to_string(),
            },
        )
        .await
        .expect("a completed corrective action closes the exercise");
    assert_eq!(closed.phase, ExercisePhase::Closed);
    assert!(closed.closed_at.is_some());
}

#[tokio::test]
async fn notifications_are_recorded_as_synthetic_handoffs_only() {
    let service = IncidentExerciseService::new();
    let mut request = prepare_request();
    let obligation = NotificationObligation::synthetic(
        "ctir_gov",
        "government_liaison",
        "approved-scope/2026-01",
        Utc::now() + Duration::days(1),
    );
    let obligation_id = obligation.id;
    request.notifications.push(obligation);
    let exercise = service
        .prepare_exercise(request)
        .await
        .expect("approved notification obligations are accepted");

    verified(&service, exercise.id).await;
    service
        .record_lesson(
            exercise.id,
            LessonRequest {
                actor_role: "incident_commander".to_string(),
                observation: "Synthetic notification rehearsal.".to_string(),
                remediation_owner: "government_liaison".to_string(),
                due_at: Utc::now() + Duration::days(3),
                public_summary: "Synthetic notification lesson recorded.".to_string(),
                restricted_detail: "remediation reference".to_string(),
            },
        )
        .await
        .expect("lesson is accepted");
    let lesson = service
        .get_exercise(exercise.id)
        .await
        .expect("exercise is stored")
        .lessons[0]
        .id;
    service
        .record_effectiveness_recheck(
            exercise.id,
            EffectivenessRecheckRequest {
                actor_role: "service_verifier".to_string(),
                lesson_id: lesson,
                outcome: RecheckOutcome::Effective,
                public_summary: "Synthetic notification recheck passed.".to_string(),
                restricted_detail: "recheck reference".to_string(),
            },
        )
        .await
        .expect("recheck is recorded");

    let error = service
        .close_exercise(
            exercise.id,
            CloseExerciseRequest {
                actor_role: "incident_commander".to_string(),
                public_summary: "Close with an unhandled notification.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("unhandled obligations block closure");
    assert_eq!(error, ExerciseError::NotificationsPending);

    let error = service
        .record_notification_handoff(
            exercise.id,
            NotificationHandoffRequest {
                actor_role: "triage_owner".to_string(),
                obligation_id,
                public_summary: "Wrong role records a hand-off.".to_string(),
                restricted_detail: String::new(),
            },
        )
        .await
        .expect_err("only the liaison records the hand-off");
    assert!(matches!(error, ExerciseError::UnauthorizedActor { .. }));

    let handled = service
        .record_notification_handoff(
            exercise.id,
            NotificationHandoffRequest {
                actor_role: "government_liaison".to_string(),
                obligation_id,
                public_summary: "Synthetic notification hand-off recorded; no message sent."
                    .to_string(),
                restricted_detail: "recipient list remains private".to_string(),
            },
        )
        .await
        .expect("the liaison records the synthetic hand-off");
    assert!(handled.is_handled());
    assert_eq!(
        handled.mode,
        NotificationMode::SyntheticTabletop,
        "the handler never switches to real delivery"
    );

    let closed = service
        .close_exercise(
            exercise.id,
            CloseExerciseRequest {
                actor_role: "incident_commander".to_string(),
                public_summary: "Synthetic exercise closed after notification rehearsal."
                    .to_string(),
                restricted_detail: "closure reference".to_string(),
            },
        )
        .await
        .expect("handled obligations allow closure");
    assert_eq!(closed.phase, ExercisePhase::Closed);
}

#[tokio::test]
async fn the_sanitized_timeline_hides_restricted_references() {
    let service = IncidentExerciseService::new();
    let exercise = prepared(&service).await;
    through_recovery(&service, exercise.id).await;

    let stored = service
        .get_exercise(exercise.id)
        .await
        .expect("exercise is stored");
    assert!(
        stored.private_log.iter().any(|entry| entry
            .restricted_detail
            .contains("case://synthetic/2026-001")),
        "the private log keeps the restricted evidence reference"
    );

    let timeline = service
        .sanitized_timeline(exercise.id)
        .await
        .expect("the exercise exists");
    assert!(!timeline.is_empty());
    assert!(timeline.iter().all(|entry| {
        !entry.summary.contains("case://")
            && !entry.summary.contains('@')
            && !entry.summary.contains("token=")
    }));
    assert!(
        timeline
            .iter()
            .any(|entry| entry.event == ExerciseEventType::EvidencePreserved),
        "the public timeline still records that evidence was preserved"
    );
}

#[tokio::test]
async fn unsafe_public_summaries_are_rejected_at_recording_time() {
    let service = IncidentExerciseService::new();
    let exercise = prepared(&service).await;

    for summary in [
        "Contact analyst@example.com for details.",
        "Node 10.20.30.40 failed.",
        "Retry with token=synthetic-secret.",
        "See https://internal.example/path.",
    ] {
        let error = service
            .record_detection(exercise.id, detection(EventIndicators::default(), summary))
            .await
            .expect_err("unsafe public summaries must not enter the log");
        assert!(matches!(error, ExerciseError::Validation(_)));
    }

    let stored = service
        .get_exercise(exercise.id)
        .await
        .expect("exercise is stored");
    assert_eq!(stored.phase, ExercisePhase::Prepared);
    assert!(
        stored.private_log.len() == 1,
        "only the preparation entry exists"
    );
}
