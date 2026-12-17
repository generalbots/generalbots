use super::*;
use chrono::NaiveDate;
use crate::tracking::{
    apply_task_tracking, reschedule_remaining_work, TrackingIssue,
};

#[derive(Debug)]
pub enum TrackingServiceError {
    NotFound,
    Issues(Vec<TrackingIssue>),
    Storage(ProjectStoreError),
}

impl ProjectService {
    pub async fn set_project_status_date_durable(
        &self,
        project_id: Uuid,
        status_date: Option<NaiveDate>,
        expected_revision: Option<u64>,
    ) -> Result<Option<Project>, ProjectStoreError> {
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(project) = maps.0.get(&project_id) else {
                return Ok((None, false));
            };
            if project.status_date == status_date {
                return Ok((Some(project.clone()), false));
            }
            if let Some(project) = maps.0.get_mut(&project_id) {
                project.status_date = status_date;
            }
            Ok((Self::bump_project(maps, project_id), true))
        })
        .await
    }

    pub async fn set_project_status_date(
        &self,
        project_id: Uuid,
        status_date: Option<NaiveDate>,
    ) -> Option<Project> {
        self.set_project_status_date_durable(project_id, status_date, None)
            .await
            .unwrap_or_else(|error| {
                warn!("project set_project_status_date failed: {error}");
                None
            })
    }

    pub async fn update_task_tracking_durable(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        req: &UpdateTaskTrackingRequest,
        expected_revision: Option<u64>,
    ) -> Result<(ProjectTask, Vec<TrackingIssue>), TrackingServiceError> {
        let project = self
            .get_project(project_id)
            .await
            .ok_or(TrackingServiceError::NotFound)?;
        let mut task = self
            .get_task(task_id)
            .await
            .ok_or(TrackingServiceError::NotFound)?;
        if task.project_id != project_id {
            return Err(TrackingServiceError::NotFound);
        }
        let notes = apply_task_tracking(&project, &mut task, req)
            .map_err(TrackingServiceError::Issues)?;
        let status_date = req.status_date;
        let updated_task = task;
        let result = self
            .commit_staged(project_id, expected_revision, move |maps| {
                if !maps.1.contains_key(&task_id) {
                    return Ok((None, false));
                }
                maps.1.insert(task_id, updated_task);
                if let Some(date) = status_date {
                    if let Some(project) = maps.0.get_mut(&project_id) {
                        project.status_date = Some(date);
                    }
                }
                let saved = maps.1.get(&task_id).cloned();
                Self::bump_project(maps, project_id);
                Ok((saved, true))
            })
            .await
            .map_err(TrackingServiceError::Storage)?;
        match result {
            Some(task) => Ok((task, notes)),
            None => Err(TrackingServiceError::NotFound),
        }
    }

    pub async fn update_task_tracking(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        req: &UpdateTaskTrackingRequest,
    ) -> Result<(ProjectTask, Vec<TrackingIssue>), TrackingServiceError> {
        self.update_task_tracking_durable(project_id, task_id, req, None)
            .await
    }

    pub async fn reschedule_remaining_work_durable(
        &self,
        project_id: Uuid,
        status_date: NaiveDate,
        move_remaining_to: Option<NaiveDate>,
        expected_revision: Option<u64>,
    ) -> Result<(Project, Vec<Uuid>), TrackingServiceError> {
        let project = self
            .get_project(project_id)
            .await
            .ok_or(TrackingServiceError::NotFound)?;
        let mut tasks = self.get_tasks_for_project(project_id).await;
        let changed = reschedule_remaining_work(&project, &mut tasks, status_date, move_remaining_to);
        let changed_set: std::collections::HashSet<Uuid> = changed.iter().copied().collect();
        let updates: HashMap<Uuid, ProjectTask> = tasks
            .iter()
            .filter(|task| changed_set.contains(&task.id))
            .map(|task| (task.id, task.clone()))
            .collect();
        let end_date = tasks.iter().map(|task| task.end_date).max();
        let result = self
            .commit_staged(project_id, expected_revision, move |maps| {
                if !maps.0.contains_key(&project_id) {
                    return Ok((None, false));
                }
                for (task_id, task) in updates {
                    if maps.1.contains_key(&task_id) {
                        maps.1.insert(task_id, task);
                    }
                }
                if let Some(project) = maps.0.get_mut(&project_id) {
                    project.end_date = end_date;
                    project.status_date = Some(status_date);
                }
                Ok((Self::bump_project(maps, project_id), true))
            })
            .await
            .map_err(TrackingServiceError::Storage)?;
        match result {
            Some(project) => Ok((project, changed)),
            None => Err(TrackingServiceError::NotFound),
        }
    }

    pub async fn reschedule_remaining_work(
        &self,
        project_id: Uuid,
        status_date: NaiveDate,
        move_remaining_to: Option<NaiveDate>,
    ) -> Result<(Project, Vec<Uuid>), TrackingServiceError> {
        self.reschedule_remaining_work_durable(project_id, status_date, move_remaining_to, None)
            .await
    }
}
