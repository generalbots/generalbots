use super::*;

impl ProjectService {
    pub async fn add_dependency(
        &self,
        task_id: Uuid,
        predecessor_id: Uuid,
        dependency_type: DependencyType,
        lag_days: i32,
    ) -> Option<ProjectTask> {
        self.add_dependency_durable(
            task_id,
            predecessor_id,
            dependency_type,
            lag_days,
            None,
            None,
        )
        .await
        .unwrap_or_else(|error| {
            warn!("project add_dependency failed: {error}");
            None
        })
    }

    pub async fn add_dependency_exact(
        &self,
        task_id: Uuid,
        predecessor_id: Uuid,
        dependency_type: DependencyType,
        lag_days: i32,
        lag_working_ticks: Option<i32>,
    ) -> Option<ProjectTask> {
        self.add_dependency_durable(
            task_id,
            predecessor_id,
            dependency_type,
            lag_days,
            lag_working_ticks,
            None,
        )
        .await
        .unwrap_or_else(|error| {
            warn!("project add_dependency_exact failed: {error}");
            None
        })
    }

    pub async fn remove_dependency(&self, task_id: Uuid, predecessor_id: Uuid) -> Option<ProjectTask> {
        self.remove_dependency_durable(task_id, predecessor_id, None)
            .await
            .unwrap_or_else(|error| {
                warn!("project remove_dependency failed: {error}");
                None
            })
    }

    pub async fn create_resource(&self, resource: Resource) -> Resource {
        match self.create_resource_durable(resource.clone(), None).await {
            Ok(created) => created,
            Err(error) => {
                warn!("project create_resource failed: {error}");
                resource
            }
        }
    }

    pub async fn get_resources_for_project(&self, project_id: Uuid) -> Vec<Resource> {
        let resources = self.resources.read().await;
        resources
            .values()
            .filter(|r| r.project_id == project_id)
            .cloned()
            .collect()
    }

    pub async fn get_resource(&self, resource_id: Uuid) -> Option<Resource> {
        let resources = self.resources.read().await;
        resources.get(&resource_id).cloned()
    }

    pub async fn delete_resource(&self, resource_id: Uuid) -> bool {
        match self.delete_resource_durable(resource_id, None).await {
            Ok(removed) => removed,
            Err(error) => {
                warn!("project delete_resource failed: {error}");
                false
            }
        }
    }

    pub async fn get_assignments_for_task(&self, task_id: Uuid) -> Vec<ResourceAssignment> {
        let assignments = self.assignments.read().await;
        assignments
            .values()
            .filter(|a| a.task_id == task_id)
            .cloned()
            .collect()
    }

    pub async fn get_assignments_for_project(&self, project_id: Uuid) -> Vec<ResourceAssignment> {
        // #4272 — scope the bulk read by both the task's project and the
        // resource's project so work from another project can never leak into
        // a resource-load total. Real assignment rows are returned even when
        // the task's assignee display field is empty.
        let task_ids: std::collections::HashSet<Uuid> = {
            let tasks = self.tasks.read().await;
            tasks
                .values()
                .filter(|t| t.project_id == project_id)
                .map(|t| t.id)
                .collect()
        };
        let foreign_resource_ids: std::collections::HashSet<Uuid> = {
            let resources = self.resources.read().await;
            resources
                .values()
                .filter(|r| r.project_id != project_id)
                .map(|r| r.id)
                .collect()
        };
        let assignments = self.assignments.read().await;
        assignments
            .values()
            .filter(|a| {
                task_ids.contains(&a.task_id)
                    && !foreign_resource_ids.contains(&a.resource_id)
            })
            .cloned()
            .collect()
    }

    /// Insert a whole imported snapshot (project + tasks + resources +
    /// assignments) through the staged durable path. Callers that need the
    /// error use [`ProjectService::import_data_durable`] directly.
    pub async fn import_data(&self, result: ImportResult) -> ImportResult {
        match self.import_data_durable(result.clone()).await {
            Ok(stored) => stored,
            Err(error) => {
                warn!("project import_data failed: {error}");
                result
            }
        }
    }

    pub async fn assign_resource(
        &self,
        task_id: Uuid,
        resource_id: Uuid,
        units: f32,
        work_hours: f32,
    ) -> Option<ResourceAssignment> {
        self.assign_resource_durable(task_id, resource_id, units, work_hours, None)
            .await
            .unwrap_or_else(|error| {
                warn!("project assign_resource failed: {error}");
                None
            })
    }

    pub async fn update_task_progress(&self, task_id: Uuid, percent_complete: u8) -> Option<ProjectTask> {
        self.update_task_progress_durable(task_id, percent_complete, None)
            .await
            .unwrap_or_else(|error| {
                warn!("project update_task_progress failed: {error}");
                None
            })
    }
}
