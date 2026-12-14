use super::*;
use std::collections::HashSet;

pub(super) fn validate_prepare(request: &PrepareExerciseRequest) -> Result<(), ExerciseError> {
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
        (
            "alternate incident commander",
            &roles.alternate_incident_commander,
        ),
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

pub(super) fn ensure_phase(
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

pub(super) fn ensure_actor(
    actor: &str,
    expected: &str,
    action: &'static str,
) -> Result<(), ExerciseError> {
    if actor == expected {
        Ok(())
    } else {
        Err(ExerciseError::UnauthorizedActor {
            actor: actor.to_string(),
            action,
        })
    }
}

pub(super) fn ensure_decision_owner(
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

pub(super) fn push_log(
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

pub(super) fn ensure_public_text(value: &str, field: &str) -> Result<(), ExerciseError> {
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

pub(super) fn ensure_non_empty(value: &str, field: &str) -> Result<(), ExerciseError> {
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
