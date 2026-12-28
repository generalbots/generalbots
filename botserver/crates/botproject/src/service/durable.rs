use std::collections::HashSet;

use super::with_pool::compare_wbs;
use super::*;

fn sort_snapshot_tasks(tasks: &mut [ProjectTask]) {
    tasks.sort_by(|left, right| {
        compare_wbs(&left.wbs, &right.wbs)
            .then_with(|| left.created_at.cmp(&right.created_at))
            .then_with(|| left.id.cmp(&right.id))
    });
}

fn sort_snapshot_resources(resources: &mut [Resource]) {
    resources.sort_by(|left, right| {
        left.meta
            .source
            .sibling_order
            .unwrap_or(u32::MAX)
            .cmp(&right.meta.source.sibling_order.unwrap_or(u32::MAX))
            .then_with(|| left.id.cmp(&right.id))
    });
}

fn sort_snapshot_assignments(assignments: &mut [ResourceAssignment]) {
    assignments.sort_by(|left, right| {
        left.meta
            .source
            .sibling_order
            .unwrap_or(u32::MAX)
            .cmp(&right.meta.source.sibling_order.unwrap_or(u32::MAX))
            .then_with(|| left.id.cmp(&right.id))
    });
}

pub(super) type Maps = (
    HashMap<Uuid, Project>,
    HashMap<Uuid, ProjectTask>,
    HashMap<Uuid, Resource>,
    HashMap<Uuid, ResourceAssignment>,
    HashMap<Uuid, RetainedProjectSource>,
);

impl ProjectService {
    pub(super) fn snapshot_org(
        maps: &Maps,
        org_id: Uuid,
        revision: u64,
    ) -> OrgSnapshot {
        let (projects, tasks, resources, assignments, retained_sources) = maps;
        let project_ids: HashSet<Uuid> = projects
            .values()
            .filter(|project| project.organization_id == org_id)
            .map(|project| project.id)
            .collect();
        let mut snap = OrgSnapshot {
            revision,
            ..OrgSnapshot::default()
        };
        snap.projects = projects
            .values()
            .filter(|project| project.organization_id == org_id)
            .cloned()
            .collect();
        snap.tasks = tasks
            .values()
            .filter(|task| project_ids.contains(&task.project_id))
            .cloned()
            .collect();
        let task_ids: HashSet<Uuid> = snap.tasks.iter().map(|task| task.id).collect();
        snap.resources = resources
            .values()
            .filter(|resource| project_ids.contains(&resource.project_id))
            .cloned()
            .collect();
        snap.assignments = assignments
            .values()
            .filter(|assignment| task_ids.contains(&assignment.task_id))
            .cloned()
            .collect();
        snap.retained_sources = retained_sources
            .values()
            .filter(|source| {
                source.organization_id == org_id && project_ids.contains(&source.project_id)
            })
            .cloned()
            .collect();
        snap
    }

    pub(super) fn bump_project(maps: &mut Maps, project_id: Uuid) -> Option<Project> {
        let project = maps.0.get_mut(&project_id)?;
        project.revision = project.revision.saturating_add(1);
        project.updated_at = Utc::now();
        Some(project.clone())
    }

    async fn persist_staged_org(
        &self,
        staged: &Maps,
        org_id: Uuid,
    ) -> Result<(), ProjectStoreError> {
        let next_revision = {
            let revisions = self.org_revisions.read().await;
            revisions.get(&org_id).copied().unwrap_or(0).saturating_add(1)
        };
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            let snap = Self::snapshot_org(staged, org_id, next_revision);
            let mut grouped = HashMap::new();
            grouped.insert(org_id, (next_revision, snap));
            store.write_org_rows(grouped)?;
            let mut revisions = self.org_revisions.write().await;
            revisions.insert(org_id, next_revision);
            return Ok(());
        }
        if let Some(pool) = self.pool.clone() {
            let snap = Self::snapshot_org(staged, org_id, next_revision);
            let mut grouped = HashMap::new();
            grouped.insert(org_id, (next_revision, snap));
            Self::write_org_rows(pool, grouped).await?;
        }
        let mut revisions = self.org_revisions.write().await;
        revisions.insert(org_id, next_revision);
        Ok(())
    }

    async fn publish_staged(&self, staged: Maps) {
        *self.projects.write().await = staged.0;
        *self.tasks.write().await = staged.1;
        *self.resources.write().await = staged.2;
        *self.assignments.write().await = staged.3;
        *self.retained_sources.write().await = staged.4;
    }

    /// Stage a mutation on cloned maps, write only the affected organization's
    /// snapshot first, and publish the maps only after durable storage agrees.
    /// The closure returns `(value, changed)`; an idempotent replay with
    /// `changed = false` performs no write and no revision bump.
    pub(super) async fn commit_staged<T, F>(
        &self,
        project_id: Uuid,
        expected_revision: Option<u64>,
        apply: F,
    ) -> Result<T, ProjectStoreError>
    where
        F: FnOnce(&mut Maps) -> Result<(T, bool), ProjectStoreError>,
    {
        let _gate = self.commit_gate.lock().await;
        self.commit_staged_locked(project_id, expected_revision, apply)
            .await
    }

    async fn commit_staged_locked<T, F>(
        &self,
        project_id: Uuid,
        expected_revision: Option<u64>,
        apply: F,
    ) -> Result<T, ProjectStoreError>
    where
        F: FnOnce(&mut Maps) -> Result<(T, bool), ProjectStoreError>,
    {
        let mut staged: Maps = {
            let projects = self.projects.read().await.clone();
            let tasks = self.tasks.read().await.clone();
            let resources = self.resources.read().await.clone();
            let assignments = self.assignments.read().await.clone();
            let retained_sources = self.retained_sources.read().await.clone();
            (projects, tasks, resources, assignments, retained_sources)
        };
        let pre_org = staged.0.get(&project_id).map(|project| project.organization_id);
        if let Some(expected) = expected_revision {
            let project = staged
                .0
                .get(&project_id)
                .ok_or(ProjectStoreError::NotFound)?;
            if project.revision != expected {
                return Err(ProjectStoreError::Conflict {
                    project_id,
                    expected,
                    actual: project.revision,
                });
            }
        }
        let (value, changed) = apply(&mut staged)?;
        if !changed {
            return Ok(value);
        }
        let org_id = staged
            .0
            .get(&project_id)
            .map(|project| project.organization_id)
            .or(pre_org);
        if let Some(org_id) = org_id {
            if let Err(error) = self.persist_staged_org(&staged, org_id).await {
                if matches!(&error, ProjectStoreError::StaleSnapshot { .. }) {
                    self.refresh_org_from_store(org_id).await;
                }
                return Err(error);
            }
        }
        self.publish_staged(staged).await;
        Ok(value)
    }

    /// Replace one organization's in-memory rows with its latest durable
    /// snapshot after a stale-write rejection so readers never keep serving
    /// the superseded revision.
    async fn replace_org_snapshot(&self, org_id: Uuid, mut snapshot: OrgSnapshot) {
        crate::resource_units::normalize_snapshot_units(
            &mut snapshot.projects,
            &mut snapshot.resources,
            &mut snapshot.assignments,
        );
        let snapshot_revision = snapshot.revision;
        let stale_project_ids: HashSet<Uuid> = {
            let projects = self.projects.read().await;
            projects
                .values()
                .filter(|project| project.organization_id == org_id)
                .map(|project| project.id)
                .collect()
        };
        let stale_task_ids: HashSet<Uuid> = {
            let tasks = self.tasks.read().await;
            tasks
                .values()
                .filter(|task| stale_project_ids.contains(&task.project_id))
                .map(|task| task.id)
                .collect()
        };
        {
            let mut projects = self.projects.write().await;
            projects.retain(|_, project| project.organization_id != org_id);
            for project in snapshot.projects {
                projects.insert(project.id, project);
            }
        }
        {
            let mut tasks = self.tasks.write().await;
            tasks.retain(|id, task| {
                !stale_task_ids.contains(id)
                    && !stale_project_ids.contains(&task.project_id)
            });
            for task in snapshot.tasks {
                tasks.insert(task.id, task);
            }
        }
        {
            let mut resources = self.resources.write().await;
            resources.retain(|_, resource| {
                !stale_project_ids.contains(&resource.project_id)
            });
            for resource in snapshot.resources {
                resources.insert(resource.id, resource);
            }
        }
        {
            let mut assignments = self.assignments.write().await;
            assignments.retain(|_, assignment| {
                !stale_task_ids.contains(&assignment.task_id)
            });
            for assignment in snapshot.assignments {
                assignments.insert(assignment.id, assignment);
            }
        }
        {
            let mut retained = self.retained_sources.write().await;
            retained.retain(|project_id, _| !stale_project_ids.contains(project_id));
            for source in snapshot.retained_sources {
                retained.insert(source.project_id, source);
            }
        }
        let mut revisions = self.org_revisions.write().await;
        let slot = revisions.entry(org_id).or_insert(0);
        if snapshot_revision > *slot {
            *slot = snapshot_revision;
        }
    }

    /// Read the newest durable snapshot for one organization so a service
    /// whose conditional write lost a race can replace its stale in-memory
    /// state with the committed revision.
    async fn load_org_snapshot(
        pool: DbPool,
        org_id: Uuid,
    ) -> Result<Option<OrgSnapshot>, ProjectStoreError> {
        #[derive(QueryableByName)]
        struct PayloadRow {
            #[diesel(sql_type = diesel::sql_types::Jsonb)]
            payload: serde_json::Value,
        }

        let loaded = tokio::task::spawn_blocking(
            move || -> Result<Option<serde_json::Value>, ProjectStoreError> {
                let mut conn = pool.get().map_err(|error| {
                    ProjectStoreError::TransientStorage(format!(
                        "connection error: {error}"
                    ))
                })?;
                let mut rows = diesel::sql_query(
                    "SELECT payload FROM project_snapshots WHERE org_id = $1",
                )
                .bind::<diesel::sql_types::Uuid, _>(org_id)
                .load::<PayloadRow>(&mut conn)?;
                Ok(rows.pop().map(|row| row.payload))
            },
        )
        .await
        .map_err(|error| {
            ProjectStoreError::Storage(format!("project snapshot worker failed: {error}"))
        })??;

        let Some(payload) = loaded else {
            return Ok(None);
        };
        let mut snapshot: OrgSnapshot = serde_json::from_value(payload).map_err(|error| {
            ProjectStoreError::Storage(format!("snapshot parse failed: {error}"))
        })?;
        crate::resource_units::normalize_snapshot_units(
            &mut snapshot.projects,
            &mut snapshot.resources,
            &mut snapshot.assignments,
        );
        Ok(Some(snapshot))
    }

    async fn refresh_org_from_store(&self, org_id: Uuid) {
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            let payload = store
                .load_rows()
                .into_iter()
                .find(|(row_org, _)| *row_org == org_id)
                .map(|(_, payload)| payload);
            if let Some(payload) = payload {
                match serde_json::from_value::<OrgSnapshot>(payload) {
                    Ok(snapshot) => {
                        self.replace_org_snapshot(org_id, snapshot).await;
                    }
                    Err(error) => {
                        warn!("project snapshot refresh parse failed: {error}");
                    }
                }
            }
            return;
        }
        if let Some(pool) = self.pool.clone() {
            match Self::load_org_snapshot(pool, org_id).await {
                Ok(Some(snapshot)) => {
                    self.replace_org_snapshot(org_id, snapshot).await;
                }
                Ok(None) => {}
                Err(error) => {
                    warn!("project snapshot refresh failed: {error}");
                }
            }
        }
    }

    pub async fn create_project_durable(
        &self,
        project: Project,
    ) -> Result<Project, ProjectStoreError> {
        let id = project.id;
        self.commit_staged(id, None, move |maps| {
            // A retried create must acknowledge the already durable snapshot
            // instead of resetting its revision while leaving the existing
            // child rows in place.  The latter would publish a mixed project
            // snapshot after a client lost the first response.
            if let Some(existing) = maps.0.get(&id).cloned() {
                return Ok((existing, false));
            }
            let mut created = project;
            created.revision = 1;
            maps.0.insert(id, created.clone());
            Ok((created, true))
        })
        .await
    }

    pub async fn update_project_durable(
        &self,
        project: Project,
        expected_revision: Option<u64>,
    ) -> Result<Option<Project>, ProjectStoreError> {
        let id = project.id;
        self.commit_staged(id, expected_revision, move |maps| {
            if !maps.0.contains_key(&id) {
                return Ok((None, false));
            }
            maps.0.insert(id, project);
            Ok((Self::bump_project(maps, id), true))
        })
        .await
    }

    pub async fn delete_project_durable(
        &self,
        project_id: Uuid,
        expected_revision: Option<u64>,
    ) -> Result<bool, ProjectStoreError> {
        self.commit_staged(project_id, expected_revision, move |maps| {
            if !maps.0.contains_key(&project_id) {
                return Ok((false, false));
            }
            let task_ids: HashSet<Uuid> = maps
                .1
                .values()
                .filter(|task| task.project_id == project_id)
                .map(|task| task.id)
                .collect();
            maps.1.retain(|_, task| task.project_id != project_id);
            maps.2.retain(|_, resource| resource.project_id != project_id);
            maps.3.retain(|_, assignment| !task_ids.contains(&assignment.task_id));
            maps.4.remove(&project_id);
            Ok((maps.0.remove(&project_id).is_some(), true))
        })
        .await
    }

    /// Store a whole imported/published snapshot (project + tasks + resources +
    /// assignments) in one staged, durable call. Re-publishing the same
    /// idempotency key replays the stored rows without writing again; replacing
    /// an existing project swaps all of its children atomically so a failed
    /// write leaves the last saved project intact.
    pub async fn import_data_durable(
        &self,
        result: ImportResult,
    ) -> Result<ImportResult, ProjectStoreError> {
        self.import_data_durable_checked(result, None).await
    }

    /// P01 — durable import with optional retained original source bytes.
    pub async fn import_data_durable_with_source(
        &self,
        result: ImportResult,
        retained_source: Option<RetainedSourceInput>,
    ) -> Result<ImportResult, ProjectStoreError> {
        self.import_data_durable_checked_with_source(result, None, retained_source)
            .await
    }

    /// Same durable import with an optional project revision check for
    /// replacing an existing active project. Idempotent replay is checked
    /// before the revision so a lost response can be retried with the same key.
    pub async fn import_data_durable_checked(
        &self,
        result: ImportResult,
        expected_revision: Option<u64>,
    ) -> Result<ImportResult, ProjectStoreError> {
        self.import_data_durable_checked_with_source(result, expected_revision, None)
            .await
    }

    /// P01 — same durable import, atomically storing exact uploaded source
    /// bytes together with the project snapshot when provided.
    pub async fn import_data_durable_checked_with_source(
        &self,
        result: ImportResult,
        expected_revision: Option<u64>,
        retained_source: Option<RetainedSourceInput>,
    ) -> Result<ImportResult, ProjectStoreError> {
        let project_id = result.project.id;
        let org_id = result.project.organization_id;
        crate::resource_units::validate_resource_units(
            &result.project,
            &result.resources,
            &result.assignments,
        )
        .map_err(|error| ProjectStoreError::InvalidResourceUnits(error.to_string()))?;
        let import_key = result.project.settings.import_key.clone();
        let has_retained_source = retained_source.is_some();
        let _gate = self.commit_gate.lock().await;
        let mut maps: Maps = {
            let projects = self.projects.read().await.clone();
            let tasks = self.tasks.read().await.clone();
            let resources = self.resources.read().await.clone();
            let assignments = self.assignments.read().await.clone();
            let retained_sources = self.retained_sources.read().await.clone();
            (projects, tasks, resources, assignments, retained_sources)
        };
        if let Some(key) = import_key.as_deref() {
            if let Some(existing) = maps
                .0
                .values()
                .find(|project| {
                    project.organization_id == org_id
                        && project.settings.import_key.as_deref() == Some(key)
                })
                .cloned()
            {
                let task_ids: HashSet<Uuid> = maps
                    .1
                    .values()
                    .filter(|task| task.project_id == existing.id)
                    .map(|task| task.id)
                    .collect();
                let mut tasks: Vec<ProjectTask> = maps
                    .1
                    .values()
                    .filter(|task| task.project_id == existing.id)
                    .cloned()
                    .collect();
                sort_snapshot_tasks(&mut tasks);
                let mut resources: Vec<Resource> = maps
                    .2
                    .values()
                    .filter(|resource| resource.project_id == existing.id)
                    .cloned()
                    .collect();
                sort_snapshot_resources(&mut resources);
                let mut assignments: Vec<ResourceAssignment> = maps
                    .3
                    .values()
                    .filter(|assignment| task_ids.contains(&assignment.task_id))
                    .cloned()
                    .collect();
                sort_snapshot_assignments(&mut assignments);
                let mut replay = result;
                replay.project = existing;
                replay.tasks = tasks;
                replay.resources = resources;
                replay.assignments = assignments;
                return Ok(replay);
            }
        }
        if let Some(expected) = expected_revision {
            let project = maps
                .0
                .get(&project_id)
                .ok_or(ProjectStoreError::NotFound)?;
            if project.revision != expected {
                return Err(ProjectStoreError::Conflict {
                    project_id,
                    expected,
                    actual: project.revision,
                });
            }
        }
        let previous_revision = maps
            .0
            .get(&project_id)
            .map(|project| project.revision)
            .unwrap_or(0);
        let old_task_ids: HashSet<Uuid> = maps
            .1
            .values()
            .filter(|task| task.project_id == project_id)
            .map(|task| task.id)
            .collect();
        maps.1.retain(|_, task| task.project_id != project_id);
        maps.2.retain(|_, resource| resource.project_id != project_id);
        maps.3
            .retain(|_, assignment| !old_task_ids.contains(&assignment.task_id));
        if !has_retained_source && previous_revision > 0 {
            maps.4.remove(&project_id);
        }
        let mut staged_result = result;
        staged_result.project.revision = if previous_revision == 0 {
            1
        } else {
            previous_revision.saturating_add(1)
        };
        staged_result.project.updated_at = Utc::now();
        maps.0.insert(project_id, staged_result.project.clone());
        for task in &staged_result.tasks {
            maps.1.insert(task.id, task.clone());
        }
        for resource in &staged_result.resources {
            maps.2.insert(resource.id, resource.clone());
        }
        for assignment in &staged_result.assignments {
            maps.3.insert(assignment.id, assignment.clone());
        }
        if let Some(source) = retained_source {
            maps.4.insert(
                project_id,
                RetainedProjectSource::from_input(
                    project_id,
                    org_id,
                    staged_result.project.revision,
                    source,
                ),
            );
        }
        self.persist_staged_org(&maps, org_id).await?;
        self.publish_staged(maps).await;
        Ok(staged_result)
    }

    pub async fn create_task_durable(
        &self,
        task: ProjectTask,
        expected_revision: Option<u64>,
    ) -> Result<ProjectTask, ProjectStoreError> {
        let project_id = task.project_id;
        let task_id = task.id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            if !maps.0.contains_key(&project_id) {
                return Err(ProjectStoreError::NotFound);
            }
            maps.1.insert(task_id, task.clone());
            Self::bump_project(maps, project_id);
            Ok((task, true))
        })
        .await
    }

    pub async fn update_task_durable(
        &self,
        task: ProjectTask,
        expected_revision: Option<u64>,
    ) -> Result<Option<ProjectTask>, ProjectStoreError> {
        let project_id = task.project_id;
        let task_id = task.id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            if !maps.1.contains_key(&task_id) {
                return Ok((None, false));
            }
            maps.1.insert(task_id, task);
            Self::bump_project(maps, project_id);
            Ok((maps.1.get(&task_id).cloned(), true))
        })
        .await
    }

    /// P03 — rename one task by patching exactly one `Task/Name` span in the
    /// retained Project XML candidate, updating the task, project revision and
    /// retained candidate atomically. MPP/non-XML, missing/stale/corrupt
    /// sources, missing task UIDs and ambiguous/mismatching XML nodes refuse.
    pub async fn rename_task_preserving_xml_durable(
        &self,
        project_id: Uuid,
        task_id: Uuid,
        new_name: String,
        expected_revision: Option<u64>,
    ) -> Result<TaskXmlRenameResult, ProjectStoreError> {
        if new_name.trim().is_empty() {
            return Err(ProjectStoreError::TaskXmlRename(
                TaskXmlRenameRefusal::EmptyName,
            ));
        }
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(project) = maps.0.get(&project_id).cloned() else {
                return Err(ProjectStoreError::NotFound);
            };
            let Some(task) = maps.1.get(&task_id).cloned() else {
                return Err(ProjectStoreError::NotFound);
            };
            if task.project_id != project_id {
                return Err(ProjectStoreError::NotFound);
            }
            let Some(record) = maps.4.get(&project_id).cloned() else {
                return Err(ProjectStoreError::TaskXmlRename(
                    TaskXmlRenameRefusal::MissingSource,
                ));
            };
            if !record.bound_to(project_id, project.organization_id) {
                return Err(ProjectStoreError::TaskXmlRename(
                    TaskXmlRenameRefusal::MissingSource,
                ));
            }
            if record.source_kind != "ms_project_xml" {
                return Err(ProjectStoreError::TaskXmlRename(
                    TaskXmlRenameRefusal::UnsupportedSourceKind,
                ));
            }
            let source = record.current_source_snapshot().map_err(|message| {
                ProjectStoreError::TaskXmlRename(
                    TaskXmlRenameRefusal::RetainedSourceCorrupt(message),
                )
            })?;
            if source.revision != project.revision {
                return Err(ProjectStoreError::TaskXmlRename(
                    TaskXmlRenameRefusal::StaleSource {
                        project_revision: project.revision,
                        source_revision: source.revision,
                    },
                ));
            }
            let Some(task_uid) = task.meta.source.source_uid else {
                return Err(ProjectStoreError::TaskXmlRename(
                    TaskXmlRenameRefusal::MissingTaskSourceUid,
                ));
            };
            let outcome = crate::project_xml_patch::patch_task_name(
                Some(&source.bytes),
                crate::import::ImportFormat::MsProjectXml,
                task_uid,
                &task.name,
                &new_name,
            )
            .map_err(|refusal| {
                ProjectStoreError::TaskXmlRename(TaskXmlRenameRefusal::Patch(refusal))
            })?;
            if !outcome.changed {
                let result = TaskXmlRenameResult {
                    project_id,
                    task,
                    revision: project.revision,
                    changed: false,
                    escaped_name: outcome.escaped_name,
                    source_kind: record.source_kind,
                    filename: record.filename,
                    source_revision: source.revision,
                    source_byte_len: source.bytes.len(),
                    source_checksum: source_checksum(&source.bytes),
                    original_upload_preserved: true,
                    preserved_download_format: PRESERVED_XML_DOWNLOAD_FORMAT.to_string(),
                    preserved_download_route: format!(
                        "/api/projects/{project_id}/export?format={PRESERVED_XML_DOWNLOAD_FORMAT}"
                    ),
                };
                return Ok((result, false));
            }
            let new_revision = project.revision.saturating_add(1);
            let checksum = source_checksum(&outcome.bytes);
            let byte_len = outcome.bytes.len();
            let mut updated_task = task;
            updated_task.name = new_name;
            updated_task.updated_at = Utc::now();
            maps.1.insert(task_id, updated_task.clone());
            let patched_record = record.with_patched_candidate(outcome.bytes, new_revision);
            let source_kind = patched_record.source_kind.clone();
            let filename = patched_record.filename.clone();
            maps.4.insert(project_id, patched_record);
            let Some(project_mut) = maps.0.get_mut(&project_id) else {
                return Err(ProjectStoreError::NotFound);
            };
            project_mut.revision = new_revision;
            project_mut.updated_at = Utc::now();
            Ok((
                TaskXmlRenameResult {
                    project_id,
                    task: updated_task,
                    revision: new_revision,
                    changed: true,
                    escaped_name: outcome.escaped_name,
                    source_kind,
                    filename,
                    source_revision: new_revision,
                    source_byte_len: byte_len,
                    source_checksum: checksum,
                    original_upload_preserved: true,
                    preserved_download_format: PRESERVED_XML_DOWNLOAD_FORMAT.to_string(),
                    preserved_download_route: format!(
                        "/api/projects/{project_id}/export?format={PRESERVED_XML_DOWNLOAD_FORMAT}"
                    ),
                },
                true,
            ))
        })
        .await
    }

    pub async fn delete_task_durable(
        &self,
        task_id: Uuid,
        expected_revision: Option<u64>,
    ) -> Result<bool, ProjectStoreError> {
        let project_id = {
            let tasks = self.tasks.read().await;
            tasks.get(&task_id).map(|task| task.project_id)
        };
        let Some(project_id) = project_id else { return Ok(false); };
        self.commit_staged(project_id, expected_revision, move |maps| {
            if !maps.1.contains_key(&task_id) {
                return Ok((false, false));
            }
            maps.3.retain(|_, assignment| assignment.task_id != task_id);
            let removed = maps.1.remove(&task_id).is_some();
            Self::bump_project(maps, project_id);
            Ok((removed, removed))
        })
        .await
    }

    pub async fn update_task_progress_durable(
        &self,
        task_id: Uuid,
        percent_complete: u8,
        expected_revision: Option<u64>,
    ) -> Result<Option<ProjectTask>, ProjectStoreError> {
        let Some(task) = self.get_task(task_id).await else {
            return Ok(None);
        };
        let project_id = task.project_id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(task) = maps.1.get_mut(&task_id) else {
                return Ok((None, false));
            };
            task.percent_complete = percent_complete.min(100);
            task.status = if percent_complete == 0 {
                TaskStatus::NotStarted
            } else if percent_complete >= 100 {
                TaskStatus::Completed
            } else {
                TaskStatus::InProgress
            };
            task.updated_at = Utc::now();
            let updated = task.clone();
            Self::bump_project(maps, project_id);
            Ok((Some(updated), true))
        })
        .await
    }

    pub async fn add_dependency_durable(
        &self,
        task_id: Uuid,
        predecessor_id: Uuid,
        dependency_type: DependencyType,
        lag_days: i32,
        lag_working_ticks: Option<i32>,
        expected_revision: Option<u64>,
    ) -> Result<Option<ProjectTask>, ProjectStoreError> {
        let Some(task) = self.get_task(task_id).await else {
            return Ok(None);
        };
        let project_id = task.project_id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            {
                let Some(predecessor) = maps.1.get(&predecessor_id) else {
                    return Err(ProjectStoreError::InvalidDependency(
                        "Predecessor task not found; the dependency was not saved.".to_string(),
                    ));
                };
                if predecessor.project_id != project_id {
                    return Err(ProjectStoreError::InvalidDependency(
                        "Predecessor belongs to another project; the dependency was not saved."
                            .to_string(),
                    ));
                }
                if predecessor_id == task_id {
                    return Err(ProjectStoreError::InvalidDependency(
                        "A task cannot depend on itself.".to_string(),
                    ));
                }
                let mut adjacency: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
                for item in maps
                    .1
                    .values()
                    .filter(|item| item.project_id == project_id)
                {
                    for dep in &item.dependencies {
                        adjacency.entry(dep.predecessor_id).or_default().push(item.id);
                    }
                }
                let mut stack = vec![task_id];
                let mut visited: std::collections::HashSet<Uuid> = std::collections::HashSet::new();
                while let Some(current) = stack.pop() {
                    if !visited.insert(current) {
                        continue;
                    }
                    if current == predecessor_id {
                        return Err(ProjectStoreError::InvalidDependency(
                            "Dependency would create a cycle; the edge was not saved."
                                .to_string(),
                        ));
                    }
                    if let Some(nexts) = adjacency.get(&current) {
                        stack.extend(nexts.iter().copied());
                    }
                }
            }
            let Some(task) = maps.1.get_mut(&task_id) else {
                return Ok((None, false));
            };
            let dependency = TaskDependency {
                predecessor_id,
                dependency_type,
                lag_days,
                lag_working_ticks,
            };
            if let Some(existing) = task
                .dependencies
                .iter_mut()
                .find(|dep| dep.predecessor_id == predecessor_id)
            {
                *existing = dependency;
            } else {
                task.dependencies.push(dependency);
            }
            task.updated_at = Utc::now();
            let updated = task.clone();
            Self::bump_project(maps, project_id);
            Ok((Some(updated), true))
        })
        .await
    }

    pub async fn remove_dependency_durable(
        &self,
        task_id: Uuid,
        predecessor_id: Uuid,
        expected_revision: Option<u64>,
    ) -> Result<Option<ProjectTask>, ProjectStoreError> {
        let Some(task) = self.get_task(task_id).await else {
            return Ok(None);
        };
        let project_id = task.project_id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(task) = maps.1.get_mut(&task_id) else {
                return Ok((None, false));
            };
            task.dependencies.retain(|dep| dep.predecessor_id != predecessor_id);
            task.updated_at = Utc::now();
            let updated = task.clone();
            Self::bump_project(maps, project_id);
            Ok((Some(updated), true))
        })
        .await
    }

    pub async fn create_resource_durable(
        &self,
        resource: Resource,
        expected_revision: Option<u64>,
    ) -> Result<Resource, ProjectStoreError> {
        let project_id = resource.project_id;
        let resource_id = resource.id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            if !maps.0.contains_key(&project_id) {
                return Err(ProjectStoreError::NotFound);
            }
            maps.2.insert(resource_id, resource.clone());
            Self::bump_project(maps, project_id);
            Ok((resource, true))
        })
        .await
    }

    pub async fn update_resource_durable(
        &self,
        resource: Resource,
        expected_revision: Option<u64>,
    ) -> Result<Option<Resource>, ProjectStoreError> {
        let project_id = resource.project_id;
        let resource_id = resource.id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(existing) = maps.2.get(&resource_id) else {
                return Ok((None, false));
            };
            if existing.project_id != project_id {
                return Ok((None, false));
            }
            maps.2.insert(resource_id, resource.clone());
            Self::bump_project(maps, project_id);
            Ok((Some(resource), true))
        })
        .await
    }

    pub async fn delete_resource_durable(
        &self,
        resource_id: Uuid,
        expected_revision: Option<u64>,
    ) -> Result<bool, ProjectStoreError> {
        let Some(resource) = self.get_resource(resource_id).await else {
            return Ok(false);
        };
        let project_id = resource.project_id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            if !maps.2.contains_key(&resource_id) {
                return Ok((false, false));
            }
            maps.3.retain(|_, assignment| assignment.resource_id != resource_id);
            for task in maps.1.values_mut() {
                if task.project_id == project_id {
                    task.assigned_to.retain(|id| *id != resource_id);
                }
            }
            let removed = maps.2.remove(&resource_id).is_some();
            Self::bump_project(maps, project_id);
            Ok((removed, removed))
        })
        .await
    }

    pub async fn assign_resource_durable(
        &self,
        task_id: Uuid,
        resource_id: Uuid,
        units: f32,
        work_hours: f32,
        expected_revision: Option<u64>,
    ) -> Result<Option<ResourceAssignment>, ProjectStoreError> {
        let Some(task_snapshot) = self.get_task(task_id).await else {
            return Ok(None);
        };
        let project_id = task_snapshot.project_id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(task) = maps.1.get(&task_id).cloned() else {
                return Ok((None, false));
            };
            let Some(resource) = maps.2.get(&resource_id).cloned() else {
                return Ok((None, false));
            };
            // #4272 — reject a cross-project resource so project-scoped load
            // totals cannot include another project's work.
            if resource.project_id != project_id {
                return Ok((None, false));
            }
            let cost = work_hours * resource.standard_rate.unwrap_or(0.0) as f32;
            let existing_id = maps
                .3
                .values()
                .find(|assignment| {
                    assignment.task_id == task_id && assignment.resource_id == resource_id
                })
                .map(|assignment| assignment.id);
            let assignment = ResourceAssignment {
                id: existing_id.unwrap_or_else(Uuid::new_v4),
                task_id,
                resource_id,
                units,
                work_hours,
                start_date: task.start_date,
                end_date: task.end_date,
                cost: f64::from(cost),
                meta: AssignmentMeta {
                    units_version: Some(crate::resource_units::units_version_for_type(
                        resource.resource_type,
                    )),
                    units_present: Some(true),
                    work_present: Some(work_hours.is_finite() && work_hours > 0.0),
                    ..AssignmentMeta::default()
                },
            };
            maps.3.insert(assignment.id, assignment.clone());
            if let Some(task) = maps.1.get_mut(&task_id) {
                if !task.assigned_to.contains(&resource_id) {
                    task.assigned_to.push(resource_id);
                }
            }
            Self::bump_project(maps, project_id);
            Ok((Some(assignment), true))
        })
        .await
    }

    pub async fn remove_assignment_durable(
        &self,
        task_id: Uuid,
        assignment_id: Uuid,
        expected_revision: Option<u64>,
    ) -> Result<Option<ResourceAssignment>, ProjectStoreError> {
        let Some(task_snapshot) = self.get_task(task_id).await else {
            return Ok(None);
        };
        let project_id = task_snapshot.project_id;
        self.commit_staged(project_id, expected_revision, move |maps| {
            let Some(assignment) = maps.3.get(&assignment_id).cloned() else {
                return Ok((None, false));
            };
            if assignment.task_id != task_id {
                return Ok((None, false));
            }
            maps.3.remove(&assignment_id);
            let still_assigned = maps.3.values().any(|other| {
                other.task_id == task_id && other.resource_id == assignment.resource_id
            });
            if !still_assigned {
                if let Some(task) = maps.1.get_mut(&task_id) {
                    task.assigned_to
                        .retain(|id| *id != assignment.resource_id);
                }
            }
            Self::bump_project(maps, project_id);
            Ok((Some(assignment), true))
        })
        .await
    }

    /// #4275 — apply one contractor revision as a single durable write with a
    /// rollback record. A repeated apply key returns the current snapshot
    /// without creating another revision.
    pub async fn apply_revision_durable(
        &self,
        project_id: Uuid,
        expected_revision: Option<u64>,
        apply_key: String,
        output: crate::revision::RevisionApplyOutput,
    ) -> Result<crate::revision::RevisionApplyResult, ProjectStoreError> {
        self.apply_revision_durable_with_source(
            project_id,
            expected_revision,
            apply_key,
            output,
            None,
        )
        .await
    }

    /// P01 — apply one revision and atomically retain its uploaded source
    /// bytes bound to the new project revision, or preserve the prior retained
    /// source when the caller did not supply a file (programmatic revision).
    pub async fn apply_revision_durable_with_source(
        &self,
        project_id: Uuid,
        expected_revision: Option<u64>,
        apply_key: String,
        output: crate::revision::RevisionApplyOutput,
        retained_source: Option<RetainedSourceInput>,
    ) -> Result<crate::revision::RevisionApplyResult, ProjectStoreError> {
        let expected_base =
            expected_revision.ok_or(ProjectStoreError::BaseRevisionRequired)?;
        crate::resource_units::validate_resource_units(
            &output.project,
            &output.resources,
            &output.assignments,
        )
        .map_err(|error| ProjectStoreError::InvalidResourceUnits(error.to_string()))?;
        self.commit_staged(project_id, Some(expected_base), move |maps| {
            let crate::revision::RevisionApplyOutput {
                project: next_project,
                tasks: next_tasks,
                resources: next_resources,
                assignments: next_assignments,
                applied_changes,
                warnings,
            } = output;
            let Some(existing) = maps.0.get(&project_id).cloned() else {
                return Err(ProjectStoreError::NotFound);
            };
            if existing
                .settings
                .applied_revision_keys
                .iter()
                .any(|key| key == &apply_key)
            {
                let mut tasks: Vec<ProjectTask> = maps
                    .1
                    .values()
                    .filter(|task| task.project_id == project_id)
                    .cloned()
                    .collect();
                sort_snapshot_tasks(&mut tasks);
                let mut resources: Vec<Resource> = maps
                    .2
                    .values()
                    .filter(|resource| resource.project_id == project_id)
                    .cloned()
                    .collect();
                sort_snapshot_resources(&mut resources);
                let task_ids: HashSet<Uuid> = maps
                    .1
                    .values()
                    .filter(|task| task.project_id == project_id)
                    .map(|task| task.id)
                    .collect();
                let mut assignments: Vec<ResourceAssignment> = maps
                    .3
                    .values()
                    .filter(|assignment| task_ids.contains(&assignment.task_id))
                    .cloned()
                    .collect();
                sort_snapshot_assignments(&mut assignments);
                return Ok((
                    crate::revision::RevisionApplyResult {
                        project: existing.clone(),
                        tasks,
                        resources,
                        assignments,
                        revision: existing.revision,
                        idempotent: true,
                        rollback_id: None,
                        applied_changes: crate::revision::RevisionChangeSummary::default(),
                        warnings,
                    },
                    false,
                ));
            }
            let previous_tasks: Vec<ProjectTask> = maps
                .1
                .values()
                .filter(|task| task.project_id == project_id)
                .cloned()
                .collect();
            let previous_task_ids: HashSet<Uuid> =
                previous_tasks.iter().map(|task| task.id).collect();
            let previous_resources: Vec<Resource> = maps
                .2
                .values()
                .filter(|resource| resource.project_id == project_id)
                .cloned()
                .collect();
            let previous_assignments: Vec<ResourceAssignment> = maps
                .3
                .values()
                .filter(|assignment| previous_task_ids.contains(&assignment.task_id))
                .cloned()
                .collect();
            let mut previous_project = existing.clone();
            previous_project.revision_rollbacks.clear();
            let rollback_id = Uuid::new_v4();
            let applied_revision = existing.revision.saturating_add(1);
            let rollback = ProjectRevisionRollback {
                id: rollback_id,
                created_at: Utc::now(),
                applied_revision,
                previous_revision: existing.revision,
                source_plan_id: next_project.settings.source_plan_id.clone(),
                import_key: Some(apply_key.clone()),
                previous_project: Box::new(previous_project),
                previous_tasks,
                previous_resources,
                previous_assignments,
            };
            let mut merged = next_project;
            merged.id = project_id;
            merged.organization_id = existing.organization_id;
            merged.owner_id = existing.owner_id;
            merged.created_at = existing.created_at;
            merged.revision = applied_revision;
            merged.updated_at = Utc::now();
            merged.settings.applied_revision_keys = existing.settings.applied_revision_keys.clone();
            if !merged
                .settings
                .applied_revision_keys
                .iter()
                .any(|key| key == &apply_key)
            {
                merged.settings.applied_revision_keys.push(apply_key);
            }
            merged.revision_rollbacks = existing.revision_rollbacks.clone();
            merged.revision_rollbacks.push(rollback);

            maps.1.retain(|_, task| task.project_id != project_id);
            maps.2
                .retain(|_, resource| resource.project_id != project_id);
            maps.3
                .retain(|_, assignment| !previous_task_ids.contains(&assignment.task_id));
            let mut stored_tasks = Vec::with_capacity(next_tasks.len());
            for mut task in next_tasks {
                task.project_id = project_id;
                maps.1.insert(task.id, task.clone());
                stored_tasks.push(task);
            }
            let mut stored_resources = Vec::with_capacity(next_resources.len());
            for mut resource in next_resources {
                resource.project_id = project_id;
                maps.2.insert(resource.id, resource.clone());
                stored_resources.push(resource);
            }
            let mut stored_assignments = Vec::with_capacity(next_assignments.len());
            for assignment in next_assignments {
                maps.3.insert(assignment.id, assignment.clone());
                stored_assignments.push(assignment);
            }
            if let Some(source) = retained_source {
                maps.4.insert(
                    project_id,
                    RetainedProjectSource::from_input(
                        project_id,
                        merged.organization_id,
                        applied_revision,
                        source,
                    ),
                );
            }
            maps.0.insert(project_id, merged.clone());
            Ok((
                crate::revision::RevisionApplyResult {
                    revision: applied_revision,
                    project: merged,
                    tasks: stored_tasks,
                    resources: stored_resources,
                    assignments: stored_assignments,
                    idempotent: false,
                    rollback_id: Some(rollback_id),
                    applied_changes,
                    warnings,
                },
                true,
            ))
        })
        .await
    }

    /// #4275 — restore the snapshot captured before a revision apply.
    pub async fn restore_revision_rollback_durable(
        &self,
        project_id: Uuid,
        rollback_id: Uuid,
        expected_revision: Option<u64>,
    ) -> Result<Option<crate::revision::RevisionApplyResult>, ProjectStoreError> {
        let expected_base =
            expected_revision.ok_or(ProjectStoreError::BaseRevisionRequired)?;
        self.commit_staged(project_id, Some(expected_base), move |maps| {
            let Some(existing) = maps.0.get(&project_id).cloned() else {
                return Ok((None, false));
            };
            let Some(rollback) = existing
                .revision_rollbacks
                .iter()
                .find(|record| record.id == rollback_id)
                .cloned()
            else {
                return Ok((None, false));
            };
            let old_task_ids: HashSet<Uuid> = maps
                .1
                .values()
                .filter(|task| task.project_id == project_id)
                .map(|task| task.id)
                .collect();
            let mut restored = (*rollback.previous_project).clone();
            restored.id = project_id;
            restored.organization_id = existing.organization_id;
            restored.owner_id = existing.owner_id;
            restored.revision = existing.revision.saturating_add(1);
            restored.updated_at = Utc::now();
            restored.revision_rollbacks = existing
                .revision_rollbacks
                .iter()
                .filter(|record| record.id != rollback_id)
                .cloned()
                .collect();
            crate::resource_units::validate_resource_units(
                &restored,
                &rollback.previous_resources,
                &rollback.previous_assignments,
            )
            .map_err(|error| ProjectStoreError::InvalidResourceUnits(error.to_string()))?;

            maps.1.retain(|_, task| task.project_id != project_id);
            maps.2
                .retain(|_, resource| resource.project_id != project_id);
            maps.3
                .retain(|_, assignment| !old_task_ids.contains(&assignment.task_id));
            let mut stored_tasks = Vec::with_capacity(rollback.previous_tasks.len());
            for mut task in rollback.previous_tasks {
                task.project_id = project_id;
                maps.1.insert(task.id, task.clone());
                stored_tasks.push(task);
            }
            let mut stored_resources = Vec::with_capacity(rollback.previous_resources.len());
            for mut resource in rollback.previous_resources {
                resource.project_id = project_id;
                maps.2.insert(resource.id, resource.clone());
                stored_resources.push(resource);
            }
            let mut stored_assignments = Vec::with_capacity(rollback.previous_assignments.len());
            for assignment in rollback.previous_assignments {
                maps.3.insert(assignment.id, assignment.clone());
                stored_assignments.push(assignment);
            }
            // P01 — a rollback restores an older plan state; it no longer
            // corresponds to the last uploaded source file, so do not serve
            // those bytes as the original of the rolled-back project.
            maps.4.remove(&project_id);
            maps.0.insert(project_id, restored.clone());
            Ok((
                Some(crate::revision::RevisionApplyResult {
                    revision: restored.revision,
                    project: restored,
                    tasks: stored_tasks,
                    resources: stored_resources,
                    assignments: stored_assignments,
                    idempotent: false,
                    rollback_id: None,
                    applied_changes: crate::revision::RevisionChangeSummary::default(),
                    warnings: Vec::new(),
                }),
                true,
            ))
        })
        .await
    }
}
