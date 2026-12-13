use super::validation::*;
use super::*;

impl IncidentExerciseService {
    pub async fn record_lesson(
        &self,
        exercise_id: Uuid,
        request: LessonRequest,
    ) -> Result<Lesson, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        if !matches!(
            exercise.phase,
            ExercisePhase::Verified | ExercisePhase::Retrospective
        ) {
            return Err(ExerciseError::InvalidPhase {
                current: exercise.phase,
                action: "record lesson",
            });
        }
        ensure_actor(
            &request.actor_role,
            &exercise.roles.incident_commander,
            "record lesson",
        )?;
        ensure_public_text(&request.observation, "lesson observation")?;
        ensure_public_text(&request.remediation_owner, "remediation owner")?;
        ensure_public_text(&request.public_summary, "lesson summary")?;

        let now = Utc::now();
        if request.due_at <= now {
            return Err(ExerciseError::Validation(
                "a corrective action needs a future due date".to_string(),
            ));
        }
        let lesson = Lesson {
            id: Uuid::new_v4(),
            observation: request.observation,
            remediation_owner: request.remediation_owner.clone(),
            due_at: request.due_at,
            recorded_at: now,
            status: CorrectiveActionStatus::Open,
            effectiveness_recheck: None,
        };
        exercise.lessons.push(lesson.clone());
        exercise.phase = ExercisePhase::Retrospective;
        push_log(
            exercise,
            now,
            ExerciseEventType::LessonRecorded,
            &request.actor_role,
            &request.public_summary,
            &format!(
                "owner={}; due_at={}; {}",
                lesson.remediation_owner, lesson.due_at, request.restricted_detail
            ),
        )?;
        Ok(lesson)
    }

    pub async fn record_effectiveness_recheck(
        &self,
        exercise_id: Uuid,
        request: EffectivenessRecheckRequest,
    ) -> Result<Lesson, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_phase(
            exercise,
            ExercisePhase::Retrospective,
            "record effectiveness recheck",
        )?;
        ensure_decision_owner(exercise, DecisionKind::VerifyService, &request.actor_role)?;
        ensure_public_text(&request.public_summary, "effectiveness recheck summary")?;

        let now = Utc::now();
        let lesson = exercise
            .lessons
            .iter_mut()
            .find(|lesson| lesson.id == request.lesson_id)
            .ok_or_else(|| ExerciseError::Validation("corrective action not found".to_string()))?;
        if lesson
            .effectiveness_recheck
            .as_ref()
            .is_some_and(|recheck| recheck.outcome == RecheckOutcome::Effective)
        {
            return Err(ExerciseError::Validation(
                "this corrective action already passed its recheck".to_string(),
            ));
        }

        lesson.effectiveness_recheck = Some(EffectivenessRecheck {
            checked_at: now,
            checked_by_role: request.actor_role.clone(),
            outcome: request.outcome,
            summary: request.public_summary.clone(),
        });
        lesson.status = match request.outcome {
            RecheckOutcome::Effective => CorrectiveActionStatus::Completed,
            RecheckOutcome::Ineffective => CorrectiveActionStatus::InProgress,
        };
        let recorded = lesson.clone();
        push_log(
            exercise,
            now,
            ExerciseEventType::EffectivenessRechecked,
            &request.actor_role,
            &request.public_summary,
            &format!(
                "outcome={:?}; {}",
                request.outcome, request.restricted_detail
            ),
        )?;
        Ok(recorded)
    }

    pub async fn close_exercise(
        &self,
        exercise_id: Uuid,
        request: CloseExerciseRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        let mut exercises = self.exercises.write().await;
        let exercise = exercises
            .get_mut(&exercise_id)
            .ok_or(ExerciseError::NotFound)?;

        ensure_actor(
            &request.actor_role,
            &exercise.roles.incident_commander,
            "close exercise",
        )?;
        ensure_public_text(&request.public_summary, "closure summary")?;

        let classification = exercise.classification.ok_or_else(|| {
            ExerciseError::Validation("event must be classified first".to_string())
        })?;
        if classification.is_security_event() {
            if !matches!(
                exercise.phase,
                ExercisePhase::Verified | ExercisePhase::Retrospective
            ) {
                return Err(ExerciseError::InvalidPhase {
                    current: exercise.phase,
                    action: "close a security-incident exercise",
                });
            }
            if exercise.lessons.is_empty() {
                return Err(ExerciseError::NoLessons);
            }
            if exercise.lessons.iter().any(|lesson| {
                lesson.status != CorrectiveActionStatus::Completed
                    || !lesson
                        .effectiveness_recheck
                        .as_ref()
                        .is_some_and(|recheck| recheck.outcome == RecheckOutcome::Effective)
            }) {
                return Err(ExerciseError::EffectivenessRecheckPending);
            }
        } else if exercise.phase != ExercisePhase::RoutedToSupport {
            return Err(ExerciseError::InvalidPhase {
                current: exercise.phase,
                action: "close a support request",
            });
        }

        if exercise.notifications.iter().any(|item| !item.is_handled()) {
            return Err(ExerciseError::NotificationsPending);
        }

        let now = Utc::now();
        exercise.phase = ExercisePhase::Closed;
        exercise.closed_at = Some(now);
        push_log(
            exercise,
            now,
            ExerciseEventType::Closed,
            &request.actor_role,
            &request.public_summary,
            &request.restricted_detail,
        )?;
        Ok(exercise.clone())
    }
}
