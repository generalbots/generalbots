use super::*;

/// #4267 — deterministic snapshot boundary used by the compiled MPP fixture
/// tests to prove that an imported plan, its source UIDs, resources,
/// assignments and dependencies survive a persist/restart/load cycle without
/// requiring a live PostgreSQL instance. The same `OrgSnapshot` shape is what
/// `with_pool` serializes to `project_snapshots`.
impl ProjectService {
    pub async fn export_snapshot_json(
        &self,
        org_id: Uuid,
    ) -> Result<serde_json::Value, ProjectStoreError> {
        let maps = (
            self.projects.read().await.clone(),
            self.tasks.read().await.clone(),
            self.resources.read().await.clone(),
            self.assignments.read().await.clone(),
            self.retained_sources.read().await.clone(),
        );
        let revision = self.org_revisions.read().await.get(&org_id).copied().unwrap_or(0);
        let snapshot = Self::snapshot_org(&maps, org_id, revision);
        serde_json::to_value(&snapshot).map_err(|error| {
            ProjectStoreError::Storage(format!("snapshot serialization failed: {error}"))
        })
    }

    pub async fn load_snapshot_json(
        &self,
        payload: serde_json::Value,
    ) -> Result<(), ProjectStoreError> {
        let mut snapshot: OrgSnapshot = serde_json::from_value(payload).map_err(|error| {
            ProjectStoreError::Storage(format!("snapshot parse failed: {error}"))
        })?;
        crate::resource_units::normalize_snapshot_units(
            &mut snapshot.projects,
            &mut snapshot.resources,
            &mut snapshot.assignments,
        );
        let org_id = snapshot
            .projects
            .first()
            .map(|project| project.organization_id);
        if let Some(org_id) = org_id {
            let mut revisions = self.org_revisions.write().await;
            let slot = revisions.entry(org_id).or_insert(0);
            if snapshot.revision > *slot {
                *slot = snapshot.revision;
            }
        }
        {
            let mut projects = self.projects.write().await;
            for project in snapshot.projects {
                projects.insert(project.id, project);
            }
        }
        {
            let mut tasks = self.tasks.write().await;
            for task in snapshot.tasks {
                tasks.insert(task.id, task);
            }
        }
        {
            let mut resources = self.resources.write().await;
            for resource in snapshot.resources {
                resources.insert(resource.id, resource);
            }
        }
        {
            let mut assignments = self.assignments.write().await;
            for assignment in snapshot.assignments {
                assignments.insert(assignment.id, assignment);
            }
        }
        {
            let mut retained = self.retained_sources.write().await;
            for source in snapshot.retained_sources {
                retained.insert(source.project_id, source);
            }
        }
        Ok(())
    }
}
