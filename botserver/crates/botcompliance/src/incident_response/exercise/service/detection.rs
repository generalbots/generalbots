use super::validation::*;
use super::*;

impl IncidentExerciseService {
    pub async fn record_detection(
        &self,
        exercise_id: Uuid,
        request: DetectEventRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(exercise, ExercisePhase::Prepared, "record detection")?;
        ensure_actor(
            &request.actor_role,
            &exercise.roles.triage_owner,
            "record detection",
        )?;
        ensure_public_text(&request.public_summary, "detection summary")?;

        let classification = request.indicators.classify();
        let now = Utc::now();
        exercise.classification = Some(classification);
        exercise.phase = ExercisePhase::Detected;
        push_log(
            exercise,
            now,
            ExerciseEventType::Detected,
            &request.actor_role,
            &request.public_summary,
            &request.restricted_detail,
        )?;
        push_log(
            exercise,
            now,
            ExerciseEventType::Classified,
            &request.actor_role,
            &format!("Synthetic event classified as {}.", classification.as_str()),
            "Detector signals are retained in the private exercise log.",
        )?;

        Ok(exercise.clone())
    }

    pub async fn route_to_support(
        &self,
        exercise_id: Uuid,
        request: ReviewDecisionRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(exercise, ExercisePhase::Detected, "route to support")?;
        ensure_actor(
            &request.actor_role,
            &exercise.roles.triage_owner,
            "route to support",
        )?;
        ensure_public_text(&request.public_summary, "support routing summary")?;
        if exercise.classification != Some(EventClassification::SupportRequest) {
            return Err(ExerciseError::Validation(
                "only a support request may be routed to support".to_string(),
            ));
        }

        let now = Utc::now();
        exercise.phase = ExercisePhase::RoutedToSupport;
        push_log(
            exercise,
            now,
            ExerciseEventType::RoutedToSupport,
            &request.actor_role,
            &request.public_summary,
            &request.restricted_detail,
        )?;
        Ok(exercise.clone())
    }

    pub async fn escalate(
        &self,
        exercise_id: Uuid,
        request: EscalateRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(exercise, ExercisePhase::Detected, "escalate")?;
        ensure_decision_owner(exercise, DecisionKind::Escalate, &request.actor_role)?;
        let classification = exercise.classification.ok_or_else(|| {
            ExerciseError::Validation("event must be classified first".to_string())
        })?;
        if !classification.is_security_event() {
            return Err(ExerciseError::NotSecurityIncident { classification });
        }
        if !exercise
            .severity_criteria
            .iter()
            .any(|criterion| criterion.severity == request.severity)
        {
            return Err(ExerciseError::Validation(
                "the selected severity has no approved criterion".to_string(),
            ));
        }
        ensure_public_text(&request.public_summary, "escalation summary")?;

        let now = Utc::now();
        exercise.escalation = Some(ExerciseDecision {
            decided_at: now,
            actor_role: request.actor_role.clone(),
            approved: true,
            public_summary: request.public_summary.clone(),
            restricted_detail: request.restricted_detail.clone(),
        });
        exercise.severity = Some(request.severity.clone());
        exercise.phase = ExercisePhase::Escalated;
        push_log(
            exercise,
            now,
            ExerciseEventType::Escalated,
            &request.actor_role,
            &format!(
                "{} escalated at {} severity.",
                classification.as_str(),
                request.severity.as_str()
            ),
            &request.restricted_detail,
        )?;
        Ok(exercise.clone())
    }
}
