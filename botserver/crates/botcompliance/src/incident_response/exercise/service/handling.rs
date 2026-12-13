use super::validation::*;
use super::*;

impl IncidentExerciseService {
    pub async fn preserve_evidence(
        &self,
        exercise_id: Uuid,
        request: PreserveEvidenceRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(exercise, ExercisePhase::Escalated, "preserve evidence")?;
        ensure_decision_owner(
            exercise,
            DecisionKind::PreserveEvidence,
            &request.actor_role,
        )?;
        ensure_non_empty(&request.reference, "evidence reference")?;
        ensure_public_text(&request.custody_owner, "custody owner")?;
        ensure_public_text(&request.public_summary, "evidence preservation summary")?;
        let now = Utc::now();
        exercise.phase = ExercisePhase::EvidencePreserved;
        let detail = format!(
            "reference={}; hash={}; custody={}; {}",
            request.reference,
            request.hash.as_deref().unwrap_or("not-recorded"),
            request.custody_owner,
            request.restricted_detail
        );
        push_log(
            exercise,
            now,
            ExerciseEventType::EvidencePreserved,
            &request.actor_role,
            &request.public_summary,
            &detail,
        )?;
        Ok(exercise.clone())
    }

    pub async fn record_notification_handoff(
        &self,
        exercise_id: Uuid,
        request: NotificationHandoffRequest,
    ) -> Result<NotificationObligation, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        if !exercise.phase.accepts_notification_handoff() {
            return Err(ExerciseError::InvalidPhase {
                current: exercise.phase,
                action: "record notification hand-off",
            });
        }
        ensure_actor(
            &request.actor_role,
            &exercise.roles.notification_liaison,
            "record notification hand-off",
        )?;
        ensure_public_text(&request.public_summary, "notification hand-off summary")?;

        let now = Utc::now();
        let obligation = exercise
            .notifications
            .iter_mut()
            .find(|item| item.id == request.obligation_id)
            .ok_or_else(|| {
                ExerciseError::Validation("notification obligation not found".to_string())
            })?;
        if obligation.mode != NotificationMode::SyntheticTabletop {
            return Err(ExerciseError::Validation(
                "only synthetic tabletop notifications are permitted".to_string(),
            ));
        }
        if obligation.is_handled() {
            return Err(ExerciseError::Validation(
                "notification obligation was already recorded".to_string(),
            ));
        }

        obligation.handled_at = Some(now);
        obligation.handled_by_role = Some(request.actor_role.clone());
        let recorded = obligation.clone();
        let detail = format!(
            "authority={}; approval_reference={}; no message sent",
            recorded.authority, recorded.approval_reference
        );
        push_log(
            exercise,
            now,
            ExerciseEventType::NotificationRecorded,
            &request.actor_role,
            &request.public_summary,
            &detail,
        )?;
        Ok(recorded)
    }

    pub async fn review_communication(
        &self,
        exercise_id: Uuid,
        request: ReviewDecisionRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(
            exercise,
            ExercisePhase::EvidencePreserved,
            "review communication",
        )?;
        ensure_decision_owner(
            exercise,
            DecisionKind::ReviewCommunication,
            &request.actor_role,
        )?;
        ensure_public_text(&request.public_summary, "communication review summary")?;

        let now = Utc::now();
        exercise.communication_review = Some(ExerciseDecision {
            decided_at: now,
            actor_role: request.actor_role.clone(),
            approved: request.approved,
            public_summary: request.public_summary.clone(),
            restricted_detail: request.restricted_detail.clone(),
        });
        if request.approved {
            exercise.phase = ExercisePhase::CommunicationReview;
        }
        let event = if request.approved {
            ExerciseEventType::CommunicationReviewed
        } else {
            ExerciseEventType::DecisionRecorded
        };
        push_log(
            exercise,
            now,
            event,
            &request.actor_role,
            &request.public_summary,
            &request.restricted_detail,
        )?;
        Ok(exercise.clone())
    }

    pub async fn authorize_recovery(
        &self,
        exercise_id: Uuid,
        request: ReviewDecisionRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(
            exercise,
            ExercisePhase::CommunicationReview,
            "authorize recovery",
        )?;
        ensure_decision_owner(
            exercise,
            DecisionKind::AuthorizeRecovery,
            &request.actor_role,
        )?;
        if !exercise
            .communication_review
            .as_ref()
            .is_some_and(|decision| decision.approved)
        {
            return Err(ExerciseError::CommunicationNotApproved);
        }
        ensure_public_text(&request.public_summary, "recovery authorization summary")?;

        let now = Utc::now();
        exercise.recovery_authorization = Some(ExerciseDecision {
            decided_at: now,
            actor_role: request.actor_role.clone(),
            approved: request.approved,
            public_summary: request.public_summary.clone(),
            restricted_detail: request.restricted_detail.clone(),
        });
        let event = if request.approved {
            exercise.phase = ExercisePhase::RecoveryAuthorized;
            ExerciseEventType::RecoveryAuthorized
        } else {
            ExerciseEventType::DecisionRecorded
        };
        push_log(
            exercise,
            now,
            event,
            &request.actor_role,
            &request.public_summary,
            &request.restricted_detail,
        )?;
        Ok(exercise.clone())
    }

    pub async fn verify_service(
        &self,
        exercise_id: Uuid,
        request: VerifyServiceRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(
            exercise,
            ExercisePhase::RecoveryAuthorized,
            "verify service",
        )?;
        ensure_decision_owner(exercise, DecisionKind::VerifyService, &request.actor_role)?;
        if request.checks.is_empty() {
            return Err(ExerciseError::Validation(
                "service verification needs at least one check".to_string(),
            ));
        }
        for check in &request.checks {
            ensure_public_text(check, "verification check")?;
        }
        ensure_public_text(&request.public_summary, "service verification summary")?;

        let now = Utc::now();
        exercise.service_verification = Some(ServiceVerification {
            verified_at: now,
            verifier_role: request.actor_role.clone(),
            checks: request.checks.clone(),
            passed: request.passed,
            public_summary: request.public_summary.clone(),
            restricted_detail: request.restricted_detail.clone(),
        });
        let event = if request.passed {
            exercise.phase = ExercisePhase::Verified;
            ExerciseEventType::ServiceVerified
        } else {
            ExerciseEventType::DecisionRecorded
        };
        push_log(
            exercise,
            now,
            event,
            &request.actor_role,
            &request.public_summary,
            &request.restricted_detail,
        )?;
        Ok(exercise.clone())
    }
}
