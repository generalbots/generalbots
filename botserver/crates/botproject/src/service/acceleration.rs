use super::*;
use crate::acceleration::{AccelerationAssignmentUpdate, AccelerationTaskUpdate};

impl ProjectService {
    /// #4293 — persist an explicitly approved acceleration revision atomically.
    /// Only unlocked future task dates and the selected assignments change;
    /// baselines, actuals and approved scope are preserved.
    pub async fn apply_acceleration_durable(
        &self,
        project_id: Uuid,
        expected_revision: u64,
        task_updates: Vec<AccelerationTaskUpdate>,
        assignment_updates: Vec<AccelerationAssignmentUpdate>,
    ) -> Result<Option<Project>, ProjectStoreError> {
        self.commit_staged(project_id, Some(expected_revision), move |maps| {
            if !maps.0.contains_key(&project_id) {
                return Ok((None, false));
            }
            for update in &task_updates {
                let Some(task) = maps.1.get_mut(&update.task_id) else {
                    continue;
                };
                if task.project_id != project_id
                    || task.percent_complete >= 100
                    || task.actual_start.is_some()
                    || task.actual_finish.is_some()
                    || !task.actual_work.is_empty()
                {
                    continue;
                }
                task.start_date = update.start_date;
                task.end_date = update.end_date;
                task.updated_at = Utc::now();
            }
            for update in &assignment_updates {
                let Some(assignment) = maps.3.get_mut(&update.assignment_id) else {
                    continue;
                };
                if assignment.task_id != update.task_id {
                    continue;
                }
                assignment.resource_id = update.resource_id;
                assignment.start_date = update.start_date;
                assignment.end_date = update.end_date;
                assignment.units = update.units;
                assignment.work_hours = update.work_hours;
                assignment.cost = update.cost;
            }
            let mut by_task: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
            for assignment in maps.3.values() {
                by_task
                    .entry(assignment.task_id)
                    .or_default()
                    .push(assignment.resource_id);
            }
            for task in maps.1.values_mut().filter(|task| task.project_id == project_id) {
                let mut resource_ids = by_task.get(&task.id).cloned().unwrap_or_default();
                resource_ids.sort();
                resource_ids.dedup();
                task.assigned_to = resource_ids;
            }
            Ok((Self::bump_project(maps, project_id), true))
        })
        .await
    }
}
