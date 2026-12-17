use super::*;
use crate::tracking::{
    apply_task_tracking, reschedule_remaining_work, TrackingIssue,
};

#[derive(Debug)]
pub enum TrackingServiceError {
    NotFound,
    Issues(Vec<TrackingIssue>),
}

impl ProjectService {
    pub async fn set_project_status_date(
        &self,
        project_id: Uuid,
        status_date: Option<NaiveDate>,
    ) -> Option<Project> {
        let mut project = self.get_project(project_id).await?;
        project.status_date = status_date;
        project.updated_at = Utc::now();
        self.update_project(project).await
    }

    pub async fn update_task_tracking(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        req: &UpdateTaskTrackingRequest,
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
        let updated = self
            .update_task(task)
            .await
            .ok_or(TrackingServiceError::NotFound)?;
        if let Some(status) = req.status_date {
            let mut updated_project = project;
            updated_project.status_date = Some(status);
            updated_project.updated_at = Utc::now();
            let _ = self.update_project(updated_project).await;
        }
        Ok((updated, notes))
    }

    pub async fn reschedule_remaining_work(
        &self,
        project_id: Uuid,
        status_date: NaiveDate,
        move_remaining_to: Option<NaiveDate>,
    ) -> Result<(Project, Vec<Uuid>), TrackingServiceError> {
        let mut project = self
            .get_project(project_id)
            .await
            .ok_or(TrackingServiceError::NotFound)?;
        let mut tasks = self.get_tasks_for_project(project_id).await;
        let changed = reschedule_remaining_work(&project, &mut tasks, status_date, move_remaining_to);
        let changed_set: std::collections::HashSet<Uuid> = changed.iter().copied().collect();
        for task in &tasks {
            if changed_set.contains(&task.id) {
                let _ = self.update_task(task.clone()).await;
            }
        }
        if let Some(finish) = tasks.iter().map(|task| task.end_date).max() {
            project.end_date = Some(finish);
        }
        project.status_date = Some(status_date);
        project.updated_at = Utc::now();
        let project = self
            .update_project(project)
            .await
            .ok_or(TrackingServiceError::NotFound)?;
        Ok((project, changed))
    }
}
