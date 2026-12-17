use super::*;

/// #4281 — compare dotted WBS segments numerically so `1.2`, `1.10` and
/// top-level `2`, `10` keep the task-sheet order after a reload.
fn compare_wbs(left: &str, right: &str) -> std::cmp::Ordering {
    let mut left_parts = left.split('.');
    let mut right_parts = right.split('.');
    loop {
        match (left_parts.next(), right_parts.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(left_part), Some(right_part)) => {
                let order = match (left_part.parse::<u64>(), right_part.parse::<u64>()) {
                    (Ok(left_number), Ok(right_number)) => left_number.cmp(&right_number),
                    _ => left_part.cmp(right_part),
                };
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
        }
    }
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
            pool,
            commit_gate: Arc::new(tokio::sync::Mutex::new(())),
            org_revisions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Hydrate the in-memory store from any previously persisted snapshots.
    /// Missing rows / parse failures are logged and skipped, never fatal.
    pub async fn load_from_db(&self) {
        let Some(pool) = self.pool.clone() else { return; };

        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Jsonb)]
            payload: serde_json::Value,
        }

        let loaded = tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|e| e.to_string())?;
            diesel::sql_query("SELECT payload FROM project_snapshots")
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

        for row in rows {
            let snap: OrgSnapshot = match serde_json::from_value(row.payload) {
                Ok(s) => s,
                Err(e) => {
                    warn!("project snapshot parse failed: {e}");
                    continue;
                }
            };
            if let Some(org_id) = snap.projects.first().map(|p| p.organization_id) {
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
        }
    }

    /// Persist the whole in-memory store as one JSONB row per organization.
    /// Kept for compatibility; durable mutations call
    /// [`ProjectService::commit_org_snapshot`] and propagate errors instead.
    pub async fn persist_all(&self) {
        if let Err(error) = self.persist_all_checked().await {
            warn!("project persist_all failed: {error}");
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
            let revisions = self.org_revisions.read().await;

            let mut by_org: HashMap<Uuid, OrgSnapshot> = HashMap::new();
            let mut project_org: HashMap<Uuid, Uuid> = HashMap::new();
            for p in projects.values() {
                project_org.insert(p.id, p.organization_id);
                by_org.entry(p.organization_id).or_default().projects.push(p.clone());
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
        let result = Self::write_org_rows(pool, grouped).await;
        if result.is_ok() {
            let mut revisions = self.org_revisions.write().await;
            for (org, (next, _)) in grouped {
                revisions.insert(org, next);
            }
        }
        drop(gate);
        result
    }

    pub(super) async fn write_org_rows(
        pool: DbPool,
        grouped: HashMap<Uuid, (u64, OrgSnapshot)>,
    ) -> Result<(), ProjectStoreError> {
        let mut rows = Vec::with_capacity(grouped.len());
        for (org, (revision, snap)) in grouped {
            let payload = serde_json::to_value(&snap)
                .map_err(|error| ProjectStoreError::Storage(error.to_string()))?;
            rows.push((org, revision, payload));
        }
        let joined = tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|e| e.to_string())?;
            for (org, revision, payload) in rows {
                let affected = diesel::sql_query(
                    "INSERT INTO project_snapshots (org_id, payload, updated_at) \
                     VALUES ($1, $2, NOW()) \
                     ON CONFLICT (org_id) DO UPDATE SET payload = EXCLUDED.payload, updated_at = NOW() \
                     WHERE COALESCE((project_snapshots.payload->>'revision')::bigint, 0) < $3",
                )
                .bind::<diesel::sql_types::Uuid, _>(org)
                .bind::<diesel::sql_types::Jsonb, _>(payload)
                .bind::<diesel::sql_types::BigInt, _>(revision as i64)
                .execute(&mut conn)
                .map_err(|e| e.to_string())?;
                if affected == 0 {
                    return Err(format!("stale snapshot revision {revision} for org {org}"));
                }
            }
            Ok::<(), String>(())
        })
        .await
        .map_err(|error| ProjectStoreError::Storage(error.to_string()))?
        .map_err(ProjectStoreError::Storage);
        joined
    }

    pub async fn create_project(&self, project: Project) -> Project {
        {
            let mut projects = self.projects.write().await;
            projects.insert(project.id, project.clone());
        }
        self.persist_all().await;
        project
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
        let updated = {
            let mut projects = self.projects.write().await;
            match projects.get_mut(&project.id) {
                Some(slot) => {
                    *slot = project.clone();
                    Some(project)
                }
                None => None,
            }
        };
        self.persist_all().await;
        updated
    }

    pub async fn delete_project(&self, project_id: Uuid) -> bool {
        let removed = {
            let mut projects = self.projects.write().await;
            let mut tasks = self.tasks.write().await;
            let mut resources = self.resources.write().await;

            tasks.retain(|_, t| t.project_id != project_id);
            resources.retain(|_, r| r.project_id != project_id);
            projects.remove(&project_id).is_some()
        };
        self.persist_all().await;
        removed
    }

    pub async fn create_task(&self, task: ProjectTask) -> ProjectTask {
        {
            let mut tasks = self.tasks.write().await;
            tasks.insert(task.id, task.clone());
        }
        self.persist_all().await;
        task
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
        let updated = {
            let mut tasks = self.tasks.write().await;
            match tasks.get_mut(&task.id) {
                Some(slot) => {
                    *slot = task.clone();
                    Some(task)
                }
                None => None,
            }
        };
        self.persist_all().await;
        updated
    }

    pub async fn delete_task(&self, task_id: Uuid) -> bool {
        let removed = {
            let mut tasks = self.tasks.write().await;
            let mut assignments = self.assignments.write().await;

            assignments.retain(|_, a| a.task_id != task_id);
            tasks.remove(&task_id).is_some()
        };
        self.persist_all().await;
        removed
    }
}
