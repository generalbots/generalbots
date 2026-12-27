use super::*;

/// #4281 — compare dotted WBS segments numerically so `1.2`, `1.10` and
/// top-level `2`, `10` keep the task-sheet order after a reload.
pub(super) fn compare_wbs(left: &str, right: &str) -> std::cmp::Ordering {
    let mut left_parts = left.split('.');
    let mut right_parts = right.split('.');
    loop {
        match (left_parts.next(), right_parts.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(left_part), Some(right_part)) => {
                let order = match (left_part.parse::<u64>(), right_part.parse::<u64>()) {
                    (Ok(left_number), Ok(right_number)) => left_number
                        .cmp(&right_number)
                        .then_with(|| left_part.cmp(right_part)),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    (Err(_), Err(_)) => left_part.cmp(right_part),
                };
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

#[derive(QueryableByName)]
struct SnapshotRevisionRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
}

impl ProjectService {
    pub fn new() -> Self {
        Self::with_optional_pool(None)
    }

    /// DB-backed: state is written through to `project_snapshots` on every
    /// mutation and loaded back on [`ProjectService::load_from_db`].
    pub fn with_pool(pool: DbPool) -> Self {
        Self::with_optional_pool(Some(pool))
    }

    pub(super) fn with_optional_pool(pool: Option<DbPool>) -> Self {
        Self {
            projects: Arc::new(RwLock::new(HashMap::new())),
            tasks: Arc::new(RwLock::new(HashMap::new())),
            resources: Arc::new(RwLock::new(HashMap::new())),
            assignments: Arc::new(RwLock::new(HashMap::new())),
            retained_sources: Arc::new(RwLock::new(HashMap::new())),
            pool,
            commit_gate: Arc::new(tokio::sync::Mutex::new(())),
            org_revisions: Arc::new(RwLock::new(HashMap::new())),
            #[cfg(test)]
            test_store: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_test_store(store: Arc<test_store::TestSnapshotStore>) -> Self {
        let mut service = Self::with_optional_pool(None);
        service.test_store = Some(store);
        service
    }

    /// Hydrate the in-memory store from any previously persisted snapshots.
    /// Missing rows / parse failures are logged and skipped, never fatal.
    pub async fn load_from_db(&self) {
        #[cfg(test)]
        if let Some(store) = &self.test_store {
            self.hydrate_snapshot_rows(store.load_rows()).await;
            return;
        }
        let Some(pool) = self.pool.clone() else { return; };

        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Jsonb)]
            payload: serde_json::Value,
        }

        let loaded = tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|e| e.to_string())?;
            diesel::sql_query("SELECT org_id, payload FROM project_snapshots ORDER BY org_id")
                .load::<Row>(&mut conn)
                .map_err(|e| e.to_string())
        })
        .await;

        let rows = match loaded {
            Ok(Ok(rows)) => rows,
            Ok(Err(e)) => {
                warn!("project load failed: {e}");
                return;
            }
            Err(e) => {
                warn!("project load join failed: {e}");
                return;
            }
        };
        let rows = rows
            .into_iter()
            .map(|row| (row.org_id, row.payload))
            .collect();
        self.hydrate_snapshot_rows(rows).await;
    }

    async fn hydrate_snapshot_rows(&self, rows: Vec<(Uuid, serde_json::Value)>) {
        for (org_id, payload) in rows {
            let mut snap: OrgSnapshot = match serde_json::from_value(payload) {
                Ok(s) => s,
                Err(e) => {
                    warn!("project snapshot parse failed: {e}");
                    continue;
                }
            };
            crate::resource_units::normalize_snapshot_units(
                &mut snap.projects,
                &mut snap.resources,
                &mut snap.assignments,
            );
            // The snapshot revision is per organization even when the last
            // project in it was deleted; keep the counter so a later recreate
            // never collides with the durable row.
            {
                let mut revisions = self.org_revisions.write().await;
                let slot = revisions.entry(org_id).or_insert(0);
                if snap.revision > *slot {
                    *slot = snap.revision;
                }
            }
            {
                let mut projects = self.projects.write().await;
                for p in snap.projects {
                    projects.entry(p.id).or_insert(p);
                }
            }
            {
                let mut tasks = self.tasks.write().await;
                for t in snap.tasks {
                    tasks.entry(t.id).or_insert(t);
                }
            }
            {
                let mut resources = self.resources.write().await;
                for r in snap.resources {
                    resources.entry(r.id).or_insert(r);
                }
            }
            {
                let mut assignments = self.assignments.write().await;
                for a in snap.assignments {
                    assignments.entry(a.id).or_insert(a);
                }
            }
            {
                let mut retained = self.retained_sources.write().await;
                for source in snap.retained_sources {
                    retained.entry(source.project_id).or_insert(source);
                }
            }
        }
    }

    pub async fn persist_all_checked(&self) -> Result<(), ProjectStoreError> {
        let Some(pool) = self.pool.clone() else { return Ok(()); };
        let gate = self.commit_gate.lock().await;
        let grouped: HashMap<Uuid, (u64, OrgSnapshot)> = {
            let projects = self.projects.read().await;
            let tasks = self.tasks.read().await;
            let resources = self.resources.read().await;
            let assignments = self.assignments.read().await;
            let retained = self.retained_sources.read().await;
            let revisions = self.org_revisions.read().await;

            let mut by_org: HashMap<Uuid, OrgSnapshot> = HashMap::new();
            let mut project_org: HashMap<Uuid, Uuid> = HashMap::new();
            for p in projects.values() {
                project_org.insert(p.id, p.organization_id);
                by_org.entry(p.organization_id).or_default().projects.push(p.clone());
            }
            for source in retained.values() {
                if let Some(org) = project_org.get(&source.project_id) {
                    if *org == source.organization_id {
                        by_org.entry(*org).or_default().retained_sources.push(source.clone());
                    }
                }
            }
            let mut task_org: HashMap<Uuid, Uuid> = HashMap::new();
            for t in tasks.values() {
                if let Some(org) = project_org.get(&t.project_id) {
                    task_org.insert(t.id, *org);
                    by_org.entry(*org).or_default().tasks.push(t.clone());
                }
            }
            for r in resources.values() {
                if let Some(org) = project_org.get(&r.project_id) {
                    by_org.entry(*org).or_default().resources.push(r.clone());
                }
            }
            for a in assignments.values() {
                if let Some(org) = task_org.get(&a.task_id) {
                    by_org.entry(*org).or_default().assignments.push(a.clone());
                }
            }
            by_org
                .into_iter()
                .map(|(org, mut snap)| {
                    let next = revisions.get(&org).copied().unwrap_or(0).saturating_add(1);
                    snap.revision = next;
                    (org, (next, snap))
                })
                .collect()
        };
        let pending: Vec<(Uuid, u64)> = grouped
            .iter()
            .map(|(org, (next, _))| (*org, *next))
            .collect();
        let result = Self::write_org_rows(pool, grouped).await;
        if result.is_ok() {
            let mut revisions = self.org_revisions.write().await;
            for (org, next) in pending {
                revisions.insert(org, next);
            }
        }
        drop(gate);
        result
    }

    /// Write every supplied organization snapshot atomically in one SQL
    /// transaction. Serialization happens before the transaction starts, and
    /// the conditional upsert rejects an older revision instead of letting a
    /// late writer overwrite a newer snapshot. Only the affected rows are
    /// touched, so an unrelated organization is never rewritten.
    pub(super) async fn write_org_rows(
        pool: DbPool,
        grouped: HashMap<Uuid, (u64, OrgSnapshot)>,
    ) -> Result<(), ProjectStoreError> {
        struct OrgRow {
            org_id: Uuid,
            revision: u64,
            payload: serde_json::Value,
            bytes: usize,
        }
        let mut rows = Vec::with_capacity(grouped.len());
        for (org, (revision, snap)) in grouped {
            let payload = serde_json::to_value(&snap).map_err(|error| {
                ProjectStoreError::Storage(format!("snapshot serialization failed: {error}"))
            })?;
            let bytes = serde_json::to_vec(&payload)
                .map_err(|error| {
                    ProjectStoreError::Storage(format!("snapshot serialization failed: {error}"))
                })?
                .len();
            rows.push(OrgRow {
                org_id: org,
                revision,
                payload,
                bytes,
            });
        }
        let org_count = rows.len();
        let joined = tokio::task::spawn_blocking(move || -> Result<usize, ProjectStoreError> {
            let mut conn = pool.get().map_err(|error| {
                ProjectStoreError::TransientStorage(format!("connection error: {error}"))
            })?;
            let written_bytes = conn.transaction::<usize, ProjectStoreError, _>(|conn| {
                let mut written = 0usize;
                for row in rows {
                    let OrgRow {
                        org_id,
                        revision,
                        payload,
                        bytes,
                    } = row;
                    let affected = diesel::sql_query(
                        "INSERT INTO project_snapshots (org_id, payload, updated_at) \
                         VALUES ($1, $2, NOW()) \
                         ON CONFLICT (org_id) DO UPDATE SET payload = EXCLUDED.payload, updated_at = NOW() \
                         WHERE COALESCE((project_snapshots.payload->>'revision')::bigint, 0) < $3",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(org_id)
                    .bind::<diesel::sql_types::Jsonb, _>(payload)
                    .bind::<diesel::sql_types::BigInt, _>(revision as i64)
                    .execute(&mut *conn)?;
                    if affected == 0 {
                        let row = diesel::sql_query(
                            "SELECT COALESCE((payload->>'revision')::bigint, 0) AS revision \
                             FROM project_snapshots WHERE org_id = $1",
                        )
                        .bind::<diesel::sql_types::Uuid, _>(org_id)
                        .get_result::<SnapshotRevisionRow>(&mut *conn)?;
                        let actual = u64::try_from(row.revision).map_err(|_| {
                            ProjectStoreError::Storage(format!(
                                "negative snapshot revision {} for organization {org_id}",
                                row.revision
                            ))
                        })?;
                        return Err(ProjectStoreError::StaleSnapshot {
                            org_id,
                            attempted: revision,
                            actual,
                        });
                    }
                    written = written.saturating_add(bytes);
                }
                Ok(written)
            })?;
            Ok(written_bytes)
        })
        .await
        .map_err(|error| {
            ProjectStoreError::Storage(format!("project snapshot worker failed: {error}"))
        })??;
        log::info!(
            "project snapshot write completed org_rows={org_count} written_bytes={joined}"
        );
        Ok(())
    }

    pub async fn create_project(&self, project: Project) -> Project {
        match self.create_project_durable(project.clone()).await {
            Ok(created) => created,
            Err(error) => {
                warn!("project create failed: {error}");
                project
            }
        }
    }

    pub async fn get_project(&self, project_id: Uuid) -> Option<Project> {
        let projects = self.projects.read().await;
        projects.get(&project_id).cloned()
    }

    pub async fn get_projects_for_organization(&self, org_id: Uuid) -> Vec<Project> {
        let projects = self.projects.read().await;
        projects
            .values()
            .filter(|p| p.organization_id == org_id)
            .cloned()
            .collect()
    }

    pub async fn get_all_projects(&self) -> Vec<Project> {
        let projects = self.projects.read().await;
        projects.values().cloned().collect()
    }

    pub async fn update_project(&self, project: Project) -> Option<Project> {
        match self.update_project_durable(project, None).await {
            Ok(updated) => updated,
            Err(error) => {
                warn!("project update failed: {error}");
                None
            }
        }
    }

    pub async fn delete_project(&self, project_id: Uuid) -> bool {
        match self.delete_project_durable(project_id, None).await {
            Ok(removed) => removed,
            Err(error) => {
                warn!("project delete failed: {error}");
                false
            }
        }
    }

    pub async fn create_task(&self, task: ProjectTask) -> ProjectTask {
        match self.create_task_durable(task.clone(), None).await {
            Ok(created) => created,
            Err(error) => {
                warn!("project task create failed: {error}");
                task
            }
        }
    }

    pub async fn get_task(&self, task_id: Uuid) -> Option<ProjectTask> {
        let tasks = self.tasks.read().await;
        tasks.get(&task_id).cloned()
    }

    pub async fn get_tasks_for_project(&self, project_id: Uuid) -> Vec<ProjectTask> {
        let tasks = self.tasks.read().await;
        let mut project_tasks: Vec<ProjectTask> = tasks
            .values()
            .filter(|t| t.project_id == project_id)
            .cloned()
            .collect();
        project_tasks.sort_by(|a, b| {
            compare_wbs(&a.wbs, &b.wbs)
                .then_with(|| a.created_at.cmp(&b.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        project_tasks
    }

    pub async fn update_task(&self, task: ProjectTask) -> Option<ProjectTask> {
        match self.update_task_durable(task, None).await {
            Ok(updated) => updated,
            Err(error) => {
                warn!("project task update failed: {error}");
                None
            }
        }
    }

    pub async fn delete_task(&self, task_id: Uuid) -> bool {
        match self.delete_task_durable(task_id, None).await {
            Ok(removed) => removed,
            Err(error) => {
                warn!("project task delete failed: {error}");
                false
            }
        }
    }
}
