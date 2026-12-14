use super::validation::*;
use super::*;

mod detection;
mod handling;
mod lessons;
mod validation;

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
