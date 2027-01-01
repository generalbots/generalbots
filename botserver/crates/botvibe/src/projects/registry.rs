//! `projects::registry` — split per #1443 (AGENTS.md 450-line rule).

use super::*;

#[derive(Debug, Default, Deserialize)]
pub struct ListProjectsQuery {
    pub branch_id: Option<Uuid>,
    pub project_type: Option<String>,
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// List across every branch instead of scoping to `branch_id`.
    ///
    /// `branch_id: None` means "the nil branch" for org callers (the #1267
    /// fallback), so it cannot double as "unscoped" — that would expose other
    /// orgs' projects. Platform/service admins set this explicitly.
    #[serde(default)]
    pub all_branches: bool,
}

fn set_payload_publish_root(payload: &mut serde_json::Value, raw: &str) -> Result<(), String> {
    let normalized = crate::deploy_source::validate_publish_root(raw)?;
    let object = payload
        .as_object_mut()
        .ok_or_else(|| "project payload must be an object".to_string())?;
    if normalized.is_empty() {
        object.remove(crate::deploy_source::PUBLISH_ROOT_KEY);
    } else {
        object.insert(
            crate::deploy_source::PUBLISH_ROOT_KEY.to_string(),
            serde_json::json!(normalized),
        );
    }
    Ok(())
}

fn validate_payload_publish_root(payload: &mut serde_json::Value) -> Result<(), String> {
    let Some(value) = payload.get(crate::deploy_source::PUBLISH_ROOT_KEY).cloned() else {
        return Ok(());
    };
    match value {
        serde_json::Value::Null => {
            if let Some(object) = payload.as_object_mut() {
                object.remove(crate::deploy_source::PUBLISH_ROOT_KEY);
            }
            Ok(())
        }
        serde_json::Value::String(raw) => set_payload_publish_root(payload, &raw),
        _ => Err("publish_root must be a relative path string".to_string()),
    }
}

#[derive(Debug)]
enum CreateProjectError {
    Database(diesel::result::Error),
    Entitlement(botbilling::entitlements::EntitlementError),
}

impl From<diesel::result::Error> for CreateProjectError {
    fn from(error: diesel::result::Error) -> Self { Self::Database(error) }
}

impl From<botbilling::entitlements::EntitlementError> for CreateProjectError {
    fn from(error: botbilling::entitlements::EntitlementError) -> Self { Self::Entitlement(error) }
}

/// DB-backed project registry.
#[derive(Clone)]
pub struct ProjectRegistry {
    pub(crate) pool: DbPool,
}

/// #2648 — resolve the tenant (branch) that owns a project by its bare name.
///
/// Name-addressed tools (the codegraph handlers) need the same tenant-scoped
/// container name the VM lifecycle generates. Callers that already hold a
/// `Project` must use its `branch_id` instead: this lookup is inherently
/// ambiguous when two branches own the same name, so it picks the oldest row
/// deterministically and falls back to the nil branch when the name is unknown.
pub fn branch_id_for_name(pool: &DbPool, name: &str) -> Uuid {
    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
    }
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("branch lookup for '{name}' failed: {e}");
            return Uuid::nil();
        }
    };
    match diesel::sql_query(
        "SELECT branch_id FROM vibe_projects WHERE name = $1 ORDER BY created_at LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(name)
    .get_result::<BranchRow>(&mut conn)
    {
        Ok(row) => row.branch_id,
        Err(e) => {
            log::warn!("branch lookup for '{name}' failed: {e}");
            Uuid::nil()
        }
    }
}

impl ProjectRegistry {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    /// #1371 — read-only pool access for handlers composing registry-backed
    /// flows (website Run reuses the publish path against the same pool).
    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    pub(crate) fn conn(
        &self,
    ) -> Result<
        diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
        String,
    > {
        self.pool.get().map_err(|e| format!("db pool: {e}"))
    }

    /// Idempotent schema bootstrap (mirror of the 6.5.49 migration).
    pub fn ensure_schema(&self) -> Result<(), String> {
        let mut conn = self.conn()?;
        ensure_schema_sql(&mut conn, VIBE_PROJECTS_SCHEMA, "vibe_projects schema")?;
        // #3246 — the branch-scoped limits table travels with the projects
        // table: both are created here, so no Diesel migration is needed.
        ensure_schema_sql(
            &mut conn,
            crate::policy::POLICY_SCHEMA,
            "vibe_policy schema",
        )?;
        Ok(())
    }

    pub fn create(&self, req: &CreateProjectRequest) -> Result<Project, String> {
        if let Some(depth) = req.clone_depth {
            if !(1..=1000).contains(&depth) {
                return Err("clone_depth must be between 1 and 1000".into());
            }
        }
        if let Some(secs) = req.clone_timeout_secs {
            if !(60..=86_400).contains(&secs) {
                return Err("clone_timeout_secs must be between 60 and 86400".into());
            }
        }
        if let Some(secs) = req.import_push_timeout_secs {
            if !(60..=86_400).contains(&secs) {
                return Err("import_push_timeout_secs must be between 60 and 86400".into());
            }
        }
        let mut conn = self.conn()?;
        let org_id = req.org_id.unwrap_or_else(Uuid::nil);
        let branch_id = req.branch_id.unwrap_or_else(Uuid::nil);

        let default_limits = serde_json::json!({
            "run_timeout_secs": crate::settings::RUN_TIMEOUT_SECS,
            "llm_cost_per_1m_tokens": crate::settings::LLM_COST_PER_1M_TOKENS
        });

        // #1372 — reject unknown kinds instead of silently coercing them to
        // `apps` (which provisions a VM on Run).
        let project_type = ProjectKind::parse_strict(req.project_type.as_deref().unwrap_or("bot"))?;
        let repository = req.repository.clone().unwrap_or_else(|| req.name.clone());
        let framework = req.framework.clone().unwrap_or_else(String::new);
        let custom_domain = req.custom_domain.clone().unwrap_or_else(String::new);
        // #1503 — git is the default source control (github = external
        // import, native = legacy rows only).
        let source_control = match req.source_control.as_deref() {
            Some("github") => "github",
            // #1951 — an imported project is cloned from the caller's repo and
            // then pushed into internal Git, so it is a git-mode project from
            // that point on.
            Some("import") => "import",
            _ => "git",
        };
        let environment = req
            .environment
            .clone()
            .unwrap_or_else(|| "development".to_string());
        // #1271 — github-mode projects carry their clone URL in the payload
        // so the create handler can clone the external repository into the
        // workspace (instead of seeding the built-in template).
        let mut payload = match req.payload.clone() {
            Some(serde_json::Value::Object(map)) => serde_json::Value::Object(map),
            Some(serde_json::Value::Null) | None => serde_json::json!({}),
            Some(_) => return Err("project payload must be an object".to_string()),
        };
        validate_payload_publish_root(&mut payload)?;
        if let Some(root) = req.publish_root.as_deref() {
            set_payload_publish_root(&mut payload, root)?;
        }
        crate::proxy_sites::validate_payload_site_config(&payload)?;
        if let Some(cfg) = req.site_config.as_ref() {
            crate::proxy_sites::validate_site_config_value(cfg)?;
            payload["site_config"] = cfg.clone();
        }
        if let Some(clone_url) = req.clone_url.as_deref() {
            if !clone_url.trim().is_empty() {
                payload["clone_url"] = serde_json::json!(clone_url);
            }
        }
        // #4522 — checkout controls travel in the payload so retries keep the
        // same large-repository policy (timeouts + optional shallow depth).
        if let Some(depth) = req.clone_depth {
            payload["clone_depth"] = serde_json::json!(depth);
        } else if req.shallow_clone == Some(true) {
            payload["clone_depth"] = serde_json::json!(1);
        }
        if let Some(secs) = req.clone_timeout_secs {
            payload["clone_timeout_secs"] = serde_json::json!(secs);
        }
        if let Some(secs) = req.import_push_timeout_secs {
            payload["import_push_timeout_secs"] = serde_json::json!(secs);
        }
        // #1445 G3 — the user's intent is stored in the payload so a later
        // re-seed of an empty workspace (run_project_app) scaffolds from the
        // REAL description instead of a generic brief.
        if let Some(desc) = req.description.as_deref() {
            if !desc.trim().is_empty() {
                payload["description"] = serde_json::json!(desc);
            }
        }

        let id = Uuid::new_v4();
        let created = conn.transaction::<Project, CreateProjectError, _>(|tx| {
            let is_metered_app = project_type == ProjectKind::Apps && !org_id.is_nil();
            if is_metered_app {
                botbilling::entitlements::lock_org_entitlement_tx(
                    tx,
                    org_id,
                    botbilling::entitlements::EntitlementResource::Apps,
                )?;
            }
            // Keep the idempotent lookup and app quota lock through insertion.
            let existing = diesel::sql_query(
                "SELECT id, org_id, branch_id, name, project_type, repository, framework, \
                 custom_domain, source_control, status, environment, payload, limits, created_at, updated_at \
                 FROM vibe_projects WHERE branch_id = $1 AND name = $2",
            )
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Text, _>(&req.name)
            .get_result::<ProjectRow>(tx)
            .optional()?;
            if let Some(row) = existing {
                return Ok(row.into_project());
            }
            if is_metered_app {
                botbilling::entitlements::assert_org_entitlement_tx(
                    tx,
                    org_id,
                    Some(branch_id),
                    botbilling::entitlements::EntitlementResource::Apps,
                )?;
            }
            diesel::sql_query(
                "INSERT INTO vibe_projects \
                 (id, org_id, branch_id, name, project_type, repository, framework, custom_domain, \
                  source_control, status, environment, payload, limits, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW(), NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(org_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Text, _>(&req.name)
            .bind::<diesel::sql_types::Text, _>(project_type.as_str())
            .bind::<diesel::sql_types::Text, _>(&repository)
            .bind::<diesel::sql_types::Text, _>(&framework)
            .bind::<diesel::sql_types::Text, _>(&custom_domain)
            .bind::<diesel::sql_types::Text, _>(source_control)
            .bind::<diesel::sql_types::Text, _>("pending")
            .bind::<diesel::sql_types::Text, _>(&environment)
            .bind::<diesel::sql_types::Jsonb, _>(&payload)
            .bind::<diesel::sql_types::Jsonb, _>(&default_limits)
            .execute(tx)?;

            Ok(Project {
                id,
                org_id,
                branch_id,
                name: req.name.clone(),
                project_type: project_type.as_str().to_string(),
                repository,
                framework: req.framework.clone(),
                custom_domain: req.custom_domain.clone(),
                source_control: source_control.to_string(),
                status: "pending".to_string(),
                environment,
                payload,
                limits: default_limits,
                created_at: Utc::now(),
                updated_at: Utc::now(),
            })
        });
        created.map_err(|error| match error {
            CreateProjectError::Database(error) => format!("create project: {error}"),
            CreateProjectError::Entitlement(error) => error.to_string(),
        })
    }

    pub fn list(&self, query: &ListProjectsQuery) -> Result<Vec<Project>, String> {
        let mut conn = self.conn()?;
        let branch_id = query.branch_id.unwrap_or_else(Uuid::nil);
        let limit = query.limit.unwrap_or(100).min(500);
        let offset = query.offset.unwrap_or(0).max(0);

        let mut sql = String::from(
            "SELECT id, org_id, branch_id, name, project_type, repository, framework, \
             custom_domain, source_control, status, environment, payload, limits, created_at, updated_at \
             FROM vibe_projects WHERE 1=1",
        );
        if !query.all_branches {
            sql.push_str(" AND branch_id = $1");
        }
        // $1 is the branch predicate only when it is present; without it the
        // optional filters shift down one slot, so the index is derived from
        // `binds.len()` rather than hardcoded.
        let base = if query.all_branches { 1 } else { 2 };
        let mut binds: Vec<String> = Vec::new();
        if let Some(ref pt) = query.project_type {
            sql.push_str(" AND project_type = $");
            sql.push_str(&(base + binds.len()).to_string());
            binds.push(pt.clone());
        }
        if let Some(ref st) = query.status {
            sql.push_str(" AND status = $");
            sql.push_str(&(base + binds.len()).to_string());
            binds.push(st.clone());
        }
        sql.push_str(" ORDER BY created_at DESC LIMIT $");
        let limit_idx = base + binds.len();
        sql.push_str(&limit_idx.to_string());
        sql.push_str(" OFFSET $");
        sql.push_str(&(limit_idx + 1).to_string());

        let mut query_builder = diesel::sql_query(sql).into_boxed::<diesel::pg::Pg>();
        if !query.all_branches {
            query_builder = query_builder.bind::<diesel::sql_types::Uuid, _>(branch_id);
        }
        for b in &binds {
            query_builder = query_builder.bind::<diesel::sql_types::Text, _>(b.clone());
        }
        query_builder = query_builder
            .bind::<diesel::sql_types::BigInt, _>(limit)
            .bind::<diesel::sql_types::BigInt, _>(offset);

        query_builder
            .load::<ProjectRow>(&mut conn)
            .map(|rows| rows.into_iter().map(ProjectRow::into_project).collect())
            .map_err(|e| format!("list projects: {e}"))
    }

    pub fn get(&self, id: Uuid) -> Result<Option<Project>, String> {
        let mut conn = self.conn()?;
        let row = diesel::sql_query(
            "SELECT id, org_id, branch_id, name, project_type, repository, framework, \
             custom_domain, source_control, status, environment, payload, limits, created_at, updated_at \
             FROM vibe_projects WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .get_result::<ProjectRow>(&mut conn)
        .optional()
        .map_err(|e| format!("get project: {e}"))?;
        Ok(row.map(ProjectRow::into_project))
    }

    pub fn update(&self, id: Uuid, req: &UpdateProjectRequest) -> Result<bool, String> {
        if let Some(limits) = req.limits.as_ref() {
            super::validate_project_limits(limits)?;
        }
        let mut payload_bind: Option<serde_json::Value> = None;
        let mut payload_merge = false;
        let mut payload_clear_publish_root = false;
        if let Some(cfg) = req.site_config.as_ref() {
            crate::proxy_sites::validate_site_config_value(cfg)?;
        }
        if let Some(p) = req.payload.as_ref() {
            let mut payload = p.clone();
            validate_payload_publish_root(&mut payload)?;
            crate::proxy_sites::validate_payload_site_config(&payload)?;
            if let Some(root) = req.publish_root.as_deref() {
                set_payload_publish_root(&mut payload, root)?;
            }
            if let Some(cfg) = req.site_config.as_ref() {
                let Some(object) = payload.as_object_mut() else {
                    return Err("project payload must be an object".to_string());
                };
                object.insert("site_config".to_string(), cfg.clone());
            }
            payload_bind = Some(payload);
        } else {
            let mut patch = serde_json::Map::new();
            if let Some(cfg) = req.site_config.as_ref() {
                patch.insert("site_config".to_string(), cfg.clone());
            }
            if let Some(root) = req.publish_root.as_deref() {
                let normalized = crate::deploy_source::validate_publish_root(root)?;
                if normalized.is_empty() {
                    payload_clear_publish_root = true;
                } else {
                    patch.insert(
                        crate::deploy_source::PUBLISH_ROOT_KEY.to_string(),
                        serde_json::json!(normalized),
                    );
                }
            }
            if !patch.is_empty() {
                payload_bind = Some(serde_json::Value::Object(patch));
                payload_merge = true;
            }
        }
        let mut conn = self.conn()?;
        let mut assignments: Vec<String> = Vec::new();
        let mut binds: Vec<String> = Vec::new();

        if let Some(ref name) = req.name {
            binds.push(name.clone());
            assignments.push(format!("name = ${}", binds.len()));
        }
        if let Some(ref pt) = req.project_type {
            // #1372 — same strictness on update: an invalid kind must not
            // flip an existing project onto the VM path.
            let kind = ProjectKind::parse_strict(pt)?;
            binds.push(kind.as_str().to_string());
            assignments.push(format!("project_type = ${}", binds.len()));
        }
        if let Some(ref repo) = req.repository {
            binds.push(repo.clone());
            assignments.push(format!("repository = ${}", binds.len()));
        }
        if let Some(ref fw) = req.framework {
            binds.push(fw.clone());
            assignments.push(format!("framework = ${}", binds.len()));
        }
        if let Some(ref cd) = req.custom_domain {
            binds.push(cd.clone());
            assignments.push(format!("custom_domain = ${}", binds.len()));
        }
        if let Some(ref sc) = req.source_control {
            // #1503 — github (external import) stays opt-in; everything else
            // defaults to git (Forgejo-backed) — native is legacy-only.
            let sc = match sc.as_str() {
                "git" | "github" => sc.clone(),
                _ => "git".to_string(),
            };
            binds.push(sc);
            assignments.push(format!("source_control = ${}", binds.len()));
        }
        if let Some(ref env) = req.environment {
            binds.push(env.clone());
            assignments.push(format!("environment = ${}", binds.len()));
        }
        if let Some(ref st) = req.status {
            binds.push(st.clone());
            assignments.push(format!("status = ${}", binds.len()));
        }
        if payload_bind.is_some() || payload_clear_publish_root {
            let base = if payload_clear_publish_root {
                "COALESCE(payload, '{}'::jsonb) - 'publish_root'"
            } else {
                "COALESCE(payload, '{}'::jsonb)"
            };
            if payload_bind.is_some() {
                if payload_merge {
                    assignments.push(format!(
                        "payload = {base} || ${}::jsonb",
                        binds.len() + 1
                    ));
                } else {
                    assignments.push(format!("payload = ${}", binds.len() + 1));
                }
            } else {
                assignments.push(format!("payload = {base}"));
            }
        }

        if assignments.is_empty() && req.limits.is_none() {
            return Ok(false);
        }
        if assignments.is_empty() {
            let limits = req
                .limits
                .as_ref()
                .ok_or_else(|| "project limits missing".to_string())?;
            super::validate_project_limits(limits)?;
            return diesel::sql_query(
                "UPDATE vibe_projects SET limits = $2, updated_at = NOW() WHERE id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Jsonb, _>(limits)
            .execute(&mut conn)
            .map(|n| n > 0)
            .map_err(|e| format!("update project limits: {e}"));
        }
        assignments.push("updated_at = NOW()".to_string());

        let mut sql = String::from("UPDATE vibe_projects SET ");
        sql.push_str(&assignments.join(", "));
        sql.push_str(&format!(
            " WHERE id = ${}",
            binds.len() + (payload_bind.is_some() as usize) + 1
        ));

        let mut query_builder = diesel::sql_query(sql).into_boxed::<diesel::pg::Pg>();
        for b in &binds {
            query_builder = query_builder.bind::<diesel::sql_types::Text, _>(b.clone());
        }
        if let Some(p) = payload_bind {
            query_builder = query_builder.bind::<diesel::sql_types::Jsonb, _>(p);
        }
        query_builder = query_builder.bind::<diesel::sql_types::Uuid, _>(id);

        let affected = query_builder
            .execute(&mut conn)
            .map_err(|e| format!("update project: {e}"))?;
        let mut changed = affected > 0;
        if let Some(limits) = req.limits.as_ref() {
            super::validate_project_limits(limits)?;
            changed |= diesel::sql_query(
                "UPDATE vibe_projects SET limits = $2, updated_at = NOW() WHERE id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Jsonb, _>(limits)
            .execute(&mut conn)
            .map_err(|e| format!("update project limits: {e}"))?
                > 0;
        }
        Ok(changed)
    }

    /// #4522 — persist a checkout status transition and merge checkout
    /// metadata into `payload` without clobbering user fields. A previous
    /// `checkout_failure` is removed before the new patch is applied.
    pub fn update_checkout_state(
        &self,
        id: Uuid,
        status: &str,
        patch: &serde_json::Value,
    ) -> Result<bool, String> {
        let mut conn = self.conn()?;
        let affected = diesel::sql_query(
            "UPDATE vibe_projects \
             SET status = $2, \
                 payload = (payload - 'checkout_failure') || $3::jsonb, \
                 updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Jsonb, _>(patch)
        .execute(&mut conn)
        .map_err(|e| format!("update project checkout state: {e}"))?;
        Ok(affected > 0)
    }

    pub fn delete(&self, id: Uuid) -> Result<bool, String> {
        let mut conn = self.conn()?;
        let affected = diesel::sql_query("DELETE FROM vibe_projects WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .execute(&mut conn)
            .map_err(|e| format!("delete project: {e}"))?;
        Ok(affected > 0)
    }
}

pub type ProjectRegistryRef = Arc<ProjectRegistry>;
