use super::*;
use std::collections::HashSet;

/// In-memory store for synthetic tabletop exercises.
#[derive(Debug, Clone)]
pub struct IncidentExerciseService {
    exercises: Arc<RwLock<HashMap<Uuid, IncidentExercise>>>,
}

impl IncidentExerciseService {
    pub fn new() -> Self {
        Self {
            exercises: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn prepare_exercise(
        &self,
        request: PrepareExerciseRequest,
    ) -> Result<IncidentExercise, ExerciseError> {
        validate_prepare(&request)?;

        let now = Utc::now();
        let incident_commander = request.roles.incident_commander.clone();
        let mut exercise = IncidentExercise {
            id: Uuid::new_v4(),
            title: request.title,
            scenario: request.scenario,
            severity_criteria: request.severity_criteria,
            roles: request.roles,
            phase: ExercisePhase::Prepared,
            severity: None,
            classification: None,
            escalation: None,
            communication_review: None,
            recovery_authorization: None,
            service_verification: None,
            notifications: request.notifications,
            lessons: Vec::new(),
            private_log: Vec::new(),
            created_at: now,
            updated_at: now,
            closed_at: None,
        };

        push_log(
            &mut exercise,
            now,
            ExerciseEventType::Prepared,
            &incident_commander,
            "Synthetic tabletop scenario, severity criteria and role owners recorded.",
            "Restricted exercise package retained in the private operator record.",
        )?;

        let id = exercise.id;
        let mut exercises = self.exercises.write().await;
        exercises.insert(id, exercise.clone());
        log::info!(
            "prepared synthetic incident-response exercise {id} owned by {incident_commander}"
        );
        Ok(exercise)
    }

    pub async fn get_exercise(&self, exercise_id: Uuid) -> Option<IncidentExercise> {
        let exercises = self.exercises.read().await;
        exercises.get(&exercise_id).cloned()
    }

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
            &format!(
                "Synthetic event classified as {}.",
                classification.as_str()
            ),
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
        let classification = exercise
            .classification
            .ok_or_else(|| ExerciseError::Validation("event must be classified first".to_string()))?;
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

        let now = Utc::now();
        let obligation = exercise
            .notifications
            .iter_mut()
            .find(|item| item.id == request.obligation_id)
            .ok_or_else(|| ExerciseError::Validation("notification obligation not found".to_string()))?;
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
            &format!("outcome={:?}; {}", request.outcome, request.restricted_detail),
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

        let classification = exercise
            .classification
            .ok_or_else(|| ExerciseError::Validation("event must be classified first".to_string()))?;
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

    /// The only view of the log that is safe to attach to an audit evidence
    /// bundle. It excludes restricted details and rejects unsafe summaries when
    /// they are recorded.
    pub async fn sanitized_timeline(
        &self,
        exercise_id: Uuid,
    ) -> Result<Vec<SanitizedTimelineEntry>, ExerciseError> {
        let exercises = self.exercises.read().await;
        let exercise = exercises.get(&exercise_id).ok_or(ExerciseError::NotFound)?;
        Ok(exercise
            .private_log
            .iter()
            .map(|entry| SanitizedTimelineEntry {
                at: entry.at,
                phase: entry.phase,
                event: entry.event,
                actor_role: entry.actor_role.clone(),
                summary: entry.public_summary.clone(),
            })
            .collect())
    }
}

impl Default for IncidentExerciseService {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_prepare(request: &PrepareExerciseRequest) -> Result<(), ExerciseError> {
    ensure_public_text(&request.title, "exercise title")?;
    ensure_public_text(&request.scenario.title, "scenario title")?;
    ensure_public_text(&request.scenario.narrative, "scenario narrative")?;
    if !request.scenario.synthetic {
        return Err(ExerciseError::Validation(
            "the tabletop scenario must be synthetic".to_string(),
        ));
    }
    if !request.scenario.involves_protected_information {
        return Err(ExerciseError::Validation(
            "the scenario must involve protected information".to_string(),
        ));
    }
    if request.scenario.affected_scope.is_empty() {
        return Err(ExerciseError::Validation(
            "the scenario needs an affected scope".to_string(),
        ));
    }
    for scope in &request.scenario.affected_scope {
        ensure_public_text(scope, "affected scope")?;
    }
    if request.scenario.synthetic_events.is_empty() {
        return Err(ExerciseError::Validation(
            "the scenario needs at least one synthetic event".to_string(),
        ));
    }
    for event in &request.scenario.synthetic_events {
        ensure_public_text(event, "synthetic event")?;
    }
    if request.severity_criteria.is_empty() {
        return Err(ExerciseError::Validation(
            "the exercise needs predefined severity criteria".to_string(),
        ));
    }
    let mut severities = HashSet::new();
    for criterion in &request.severity_criteria {
        ensure_public_text(&criterion.condition, "severity criterion")?;
        if !severities.insert(criterion.severity.as_str()) {
            return Err(ExerciseError::Validation(
                "each severity may have only one criterion".to_string(),
            ));
        }
    }
    validate_roles(&request.roles)?;

    let mut obligation_ids = HashSet::new();
    for obligation in &request.notifications {
        if !obligation_ids.insert(obligation.id) {
            return Err(ExerciseError::Validation(
                "notification obligations must have unique ids".to_string(),
            ));
        }
        ensure_public_text(&obligation.authority, "notification authority")?;
        ensure_public_text(&obligation.recipient_role, "notification recipient role")?;
        ensure_non_empty(
            &obligation.approval_reference,
            "notification approval reference",
        )?;
    }
    Ok(())
}

fn validate_roles(roles: &ExerciseRoles) -> Result<(), ExerciseError> {
    for (field, value) in [
        ("triage owner", &roles.triage_owner),
        ("incident commander", &roles.incident_commander),
        ("alternate incident commander", &roles.alternate_incident_commander),
        ("notification liaison", &roles.notification_liaison),
    ] {
        ensure_public_text(value, field)?;
    }
    if roles.incident_commander == roles.alternate_incident_commander {
        return Err(ExerciseError::Validation(
            "the incident commander and alternate must be different roles".to_string(),
        ));
    }
    for kind in DecisionKind::ALL {
        let owner = roles.owner_for(kind).ok_or_else(|| {
            ExerciseError::Validation(format!(
                "the exercise does not name an owner for {}",
                kind.as_str()
            ))
        })?;
        ensure_public_text(owner, kind.as_str())?;
    }
    Ok(())
}

fn ensure_phase(
    exercise: &IncidentExercise,
    expected: ExercisePhase,
    action: &'static str,
) -> Result<(), ExerciseError> {
    if exercise.phase == expected {
        Ok(())
    } else {
        Err(ExerciseError::InvalidPhase {
            current: exercise.phase,
            action,
        })
    }
}

fn ensure_actor(actor: &str, expected: &str, action: &'static str) -> Result<(), ExerciseError> {
    if actor == expected {
        Ok(())
    } else {
        Err(ExerciseError::UnauthorizedActor {
            actor: actor.to_string(),
            action,
        })
    }
}

fn ensure_decision_owner(
    exercise: &IncidentExercise,
    kind: DecisionKind,
    actor: &str,
) -> Result<(), ExerciseError> {
    match exercise.roles.owner_for(kind) {
        Some(owner) => ensure_actor(actor, owner, kind.as_str()),
        None => Err(ExerciseError::Validation(format!(
            "the exercise does not name an owner for {}",
            kind.as_str()
        ))),
    }
}

fn push_log(
    exercise: &mut IncidentExercise,
    at: DateTime<Utc>,
    event: ExerciseEventType,
    actor_role: &str,
    public_summary: &str,
    restricted_detail: &str,
) -> Result<(), ExerciseError> {
    ensure_public_text(public_summary, "public timeline summary")?;
    exercise.private_log.push(ExerciseLogEntry {
        id: Uuid::new_v4(),
        at,
        event,
        phase: exercise.phase,
        actor_role: actor_role.to_string(),
        public_summary: public_summary.to_string(),
        restricted_detail: restricted_detail.to_string(),
    });
    exercise.updated_at = at;
    Ok(())
}

fn ensure_public_text(value: &str, field: &str) -> Result<(), ExerciseError> {
    ensure_non_empty(value, field)?;
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    let marker = [
        "token=",
        "secret=",
        "password=",
        "bearer ",
        "api_key=",
        "http://",
        "https://",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if trimmed.contains('@') || marker || has_ipv4(trimmed) {
        return Err(ExerciseError::Validation(format!(
            "{field} must not contain contact, host, token or link details"
        )));
    }
    Ok(())
}

fn ensure_non_empty(value: &str, field: &str) -> Result<(), ExerciseError> {
    if value.trim().is_empty() {
        return Err(ExerciseError::Validation(format!(
            "{field} must not be empty"
        )));
    }
    Ok(())
}

fn has_ipv4(value: &str) -> bool {
    value
        .split(|character: char| !character.is_ascii_digit() && character != '.')
        .any(|candidate| {
            let octets: Vec<&str> = candidate.split('.').collect();
            octets.len() == 4
                && octets.iter().all(|octet| {
                    !octet.is_empty()
                        && octet.len() <= 3
                        && octet
                            .parse::<u16>()
                            .map(|number| number <= 255)
                            .unwrap_or(false)
                })
        })
}
