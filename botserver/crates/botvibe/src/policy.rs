//! Vibe limits — the numbers that used to be `VIBE_*` variables (#3246).
//!
//! Three limits govern a Vibe workspace: how many projects of one kind a branch
//! may keep, how long one agent run may take, and the price used for a model
//! that is absent from the price table. None of them is read from the
//! environment. The order is:
//!
//! 1. **Project record** — `vibe_projects.payload.vibe_limits` holds the two
//!    run-scoped values for one project (edited from the Vibe UI).
//! 2. **Branch record** — `vibe_policy`, one row per branch, holds all three.
//!    The project cap belongs here because it constrains the branch, not one
//!    project.
//! 3. **Code default** — [`VibePolicy::default`], the values the old variables
//!    defaulted to ([`crate::settings`]).
//!
//! A value read back from the database is *normalised*, never trusted: a
//! hand-edited row cannot disable the disk guard or hand an agent loop an
//! unbounded deadline.

use diesel::{OptionalExtension, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::projects::Project;
use crate::settings::{LLM_COST_PER_1M_TOKENS, MAX_PROJECTS_PER_KIND, RUN_TIMEOUT_SECS};
use crate::types::DbPool;

/// Branch policy table. Created by [`crate::projects::ProjectRegistry::ensure_schema`]
/// next to `vibe_projects`, so no Diesel migration is required.
pub const POLICY_SCHEMA: &str = r"
CREATE TABLE IF NOT EXISTS vibe_policy (
    branch_id UUID PRIMARY KEY,
    max_projects_per_kind INTEGER NOT NULL DEFAULT 2,
    run_timeout_secs BIGINT NOT NULL DEFAULT 600,
    llm_cost_per_1m_tokens DOUBLE PRECISION NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
";

/// Key inside `vibe_projects.payload` that holds a project's own limits.
pub const PROJECT_LIMITS_KEY: &str = "vibe_limits";

pub const MIN_PROJECTS_PER_KIND: usize = 1;
pub const MAX_PROJECTS_PER_KIND_LIMIT: usize = 100;
pub const MIN_RUN_TIMEOUT_SECS: u64 = 30;
pub const MAX_RUN_TIMEOUT_SECS: u64 = 24 * 60 * 60;

/// Effective limits for one project plus the branch it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VibePolicy {
    /// Projects of one kind a branch may keep. A cap is a limit on growth: an
    /// attempt beyond it is refused with an explicit error (never an eviction).
    pub max_projects_per_kind: usize,
    /// Hard cap on one agent-loop run, in seconds.
    pub run_timeout_secs: u64,
    /// Cost per million tokens for a model absent from the price table.
    pub llm_cost_per_1m_tokens: f64,
}

impl Default for VibePolicy {
    /// Today's behaviour: the values the retired variables defaulted to.
    fn default() -> Self {
        Self {
            max_projects_per_kind: MAX_PROJECTS_PER_KIND,
            run_timeout_secs: RUN_TIMEOUT_SECS,
            llm_cost_per_1m_tokens: LLM_COST_PER_1M_TOKENS,
        }
    }
}

impl VibePolicy {
    /// Clamp every field into the supported range. Applied to what the database
    /// returns, so a corrupted row degrades to a safe limit instead of failing
    /// a run or lifting a guard.
    pub fn normalised(mut self) -> Self {
        self.max_projects_per_kind = self
            .max_projects_per_kind
            .clamp(MIN_PROJECTS_PER_KIND, MAX_PROJECTS_PER_KIND_LIMIT);
        self.run_timeout_secs = self
            .run_timeout_secs
            .clamp(MIN_RUN_TIMEOUT_SECS, MAX_RUN_TIMEOUT_SECS);
        if !self.llm_cost_per_1m_tokens.is_finite() || self.llm_cost_per_1m_tokens < 0.0 {
            self.llm_cost_per_1m_tokens = LLM_COST_PER_1M_TOKENS;
        }
        self
    }

    /// Reject an out-of-range value instead of silently clamping it: the caller
    /// that edits a limit must see why it was refused.
    pub fn validate(&self) -> Result<(), String> {
        if !(MIN_PROJECTS_PER_KIND..=MAX_PROJECTS_PER_KIND_LIMIT)
            .contains(&self.max_projects_per_kind)
        {
            return Err(format!(
                "max_projects_per_kind must be between {MIN_PROJECTS_PER_KIND} and {MAX_PROJECTS_PER_KIND_LIMIT}"
            ));
        }
        if !(MIN_RUN_TIMEOUT_SECS..=MAX_RUN_TIMEOUT_SECS).contains(&self.run_timeout_secs) {
            return Err(format!(
                "run_timeout_secs must be between {MIN_RUN_TIMEOUT_SECS} and {MAX_RUN_TIMEOUT_SECS}"
            ));
        }
        if !self.llm_cost_per_1m_tokens.is_finite() || self.llm_cost_per_1m_tokens < 0.0 {
            return Err("llm_cost_per_1m_tokens must be a non-negative number".into());
        }
        Ok(())
    }
}

/// Partial update from `PUT /api/vibe/policy` or `PUT …/projects/:id/limits`.
#[derive(Debug, Default, Deserialize)]
pub struct VibePolicyUpdate {
    /// Branch scope. Absent on the project endpoint (the project carries it).
    #[serde(default)]
    pub branch_id: Option<Uuid>,
    #[serde(default)]
    pub max_projects_per_kind: Option<usize>,
    #[serde(default)]
    pub run_timeout_secs: Option<u64>,
    #[serde(default)]
    pub llm_cost_per_1m_tokens: Option<f64>,
}

impl VibePolicyUpdate {
    /// Overlay the fields this request carries onto `policy`.
    pub fn apply_to(&self, policy: &mut VibePolicy) {
        if let Some(v) = self.max_projects_per_kind {
            policy.max_projects_per_kind = v;
        }
        if let Some(v) = self.run_timeout_secs {
            policy.run_timeout_secs = v;
        }
        if let Some(v) = self.llm_cost_per_1m_tokens {
            policy.llm_cost_per_1m_tokens = v;
        }
    }

    /// The two run-scoped keys a project record may hold. The project cap is
    /// branch-scoped, so it is never written into a project's payload.
    pub fn project_limits(&self) -> serde_json::Value {
        let mut limits = serde_json::Map::new();
        if let Some(v) = self.run_timeout_secs {
            limits.insert("run_timeout_secs".to_string(), serde_json::json!(v));
        }
        if let Some(v) = self.llm_cost_per_1m_tokens {
            limits.insert("llm_cost_per_1m_tokens".to_string(), serde_json::json!(v));
        }
        serde_json::Value::Object(limits)
    }
}

/// Overlay a project's own `payload.vibe_limits` onto a branch policy. Pure so
/// the order (record → branch → default) is testable without a database.
pub fn apply_project_record(policy: &mut VibePolicy, payload: &serde_json::Value) {
    let Some(limits) = payload.get(PROJECT_LIMITS_KEY) else {
        return;
    };
    if let Some(v) = limits.get("run_timeout_secs").and_then(|v| v.as_u64()) {
        policy.run_timeout_secs = v;
    }
    if let Some(v) = limits
        .get("llm_cost_per_1m_tokens")
        .and_then(|v| v.as_f64())
    {
        policy.llm_cost_per_1m_tokens = v;
    }
}

#[derive(diesel::QueryableByName)]
struct PolicyRow {
    #[diesel(sql_type = diesel::sql_types::Integer)]
    max_projects_per_kind: i32,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    run_timeout_secs: i64,
    #[diesel(sql_type = diesel::sql_types::Double)]
    llm_cost_per_1m_tokens: f64,
}

#[derive(diesel::QueryableByName)]
struct ProjectScopeRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    payload: serde_json::Value,
}

/// Branch policy, falling back to the code default when the row is missing or
/// the database is unavailable. Never fails: a run must not die because a limit
/// cannot be read.
pub fn load(pool: &DbPool, branch_id: Uuid) -> VibePolicy {
    if branch_id.is_nil() {
        return VibePolicy::default();
    }
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("vibe policy: pool unavailable, using defaults: {e}");
            return VibePolicy::default();
        }
    };
    let row = diesel::sql_query(
        "SELECT max_projects_per_kind, run_timeout_secs, llm_cost_per_1m_tokens \
         FROM vibe_policy WHERE branch_id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<PolicyRow>(&mut conn)
    .optional();
    match row {
        Ok(Some(row)) => VibePolicy {
            max_projects_per_kind: usize::try_from(row.max_projects_per_kind)
                .unwrap_or(MAX_PROJECTS_PER_KIND),
            run_timeout_secs: u64::try_from(row.run_timeout_secs).unwrap_or(RUN_TIMEOUT_SECS),
            llm_cost_per_1m_tokens: row.llm_cost_per_1m_tokens,
        }
        .normalised(),
        Ok(None) => VibePolicy::default(),
        Err(e) => {
            log::warn!("vibe policy: read for branch {branch_id} failed, using defaults: {e}");
            VibePolicy::default()
        }
    }
}

/// Store a branch policy (upsert). Returns the normalised record.
pub fn save(pool: &DbPool, branch_id: Uuid, policy: &VibePolicy) -> Result<VibePolicy, String> {
    if branch_id.is_nil() {
        return Err("a branch id is required to store Vibe limits".into());
    }
    policy.validate()?;
    let cap = i32::try_from(policy.max_projects_per_kind)
        .map_err(|_| "max_projects_per_kind does not fit the column".to_string())?;
    let timeout = i64::try_from(policy.run_timeout_secs)
        .map_err(|_| "run_timeout_secs does not fit the column".to_string())?;
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "INSERT INTO vibe_policy \
         (branch_id, max_projects_per_kind, run_timeout_secs, llm_cost_per_1m_tokens, updated_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (branch_id) DO UPDATE SET \
           max_projects_per_kind = EXCLUDED.max_projects_per_kind, \
           run_timeout_secs = EXCLUDED.run_timeout_secs, \
           llm_cost_per_1m_tokens = EXCLUDED.llm_cost_per_1m_tokens, \
           updated_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Integer, _>(cap)
    .bind::<diesel::sql_types::BigInt, _>(timeout)
    .bind::<diesel::sql_types::Double, _>(policy.llm_cost_per_1m_tokens)
    .execute(&mut conn)
    .map_err(|e| format!("store vibe policy: {e}"))?;
    Ok(policy.normalised())
}

/// Effective limits for a project: its own record over the branch record.
pub fn effective_for_project(pool: &DbPool, project: &Project) -> VibePolicy {
    let mut policy = load(pool, project.branch_id);
    apply_project_record(&mut policy, &project.payload);
    policy.normalised()
}

fn project_scope(pool: &DbPool, project_id: Uuid) -> Option<ProjectScopeRow> {
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("vibe policy: pool unavailable for project {project_id}: {e}");
            return None;
        }
    };
    match diesel::sql_query("SELECT branch_id, payload FROM vibe_projects WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .get_result::<ProjectScopeRow>(&mut conn)
        .optional()
    {
        Ok(row) => row,
        Err(e) => {
            log::warn!("vibe policy: project {project_id} lookup failed: {e}");
            None
        }
    }
}

/// Effective limits resolved from a project id (the agent loop and the metering
/// helpers know the id, not the record). Unknown or absent ids use the default.
pub fn for_project_id(pool: &DbPool, project_id: Uuid) -> VibePolicy {
    let Some(row) = project_scope(pool, project_id) else {
        return VibePolicy::default();
    };
    let mut policy = load(pool, row.branch_id);
    apply_project_record(&mut policy, &row.payload);
    policy.normalised()
}

/// Effective limits for a run: `None` (no project) means the code default.
pub fn for_run(pool: &DbPool, project_id: Option<&str>) -> VibePolicy {
    match project_id.and_then(|id| Uuid::parse_str(id).ok()) {
        Some(id) => for_project_id(pool, id),
        None => VibePolicy::default(),
    }
}

/// The project-limits write. `$2` is the JSON path (`{vibe_limits}`) and must be
/// cast to `text[]`: Postgres has no `jsonb_set(jsonb, text, jsonb, boolean)`
/// overload, and without the cast the save fails with
/// `function jsonb_set(jsonb, text, jsonb, boolean) does not exist` (#3246).
const SAVE_PROJECT_LIMITS_SQL: &str = "UPDATE vibe_projects \
     SET payload = jsonb_set(payload, $2::text[], $3, true), updated_at = NOW() \
     WHERE id = $1";

/// Write the two run-scoped limits into the project record, keeping the branch
/// cap where it lives. Returns the project's effective policy after the write.
pub fn save_project_limits(
    pool: &DbPool,
    project_id: Uuid,
    update: &VibePolicyUpdate,
) -> Result<VibePolicy, String> {
    let row =
        project_scope(pool, project_id).ok_or_else(|| format!("project {project_id} not found"))?;
    let mut policy = load(pool, row.branch_id);
    apply_project_record(&mut policy, &row.payload);
    update.apply_to(&mut policy);
    policy.validate()?;
    let limits = update.project_limits();
    // A request that carries no run-scoped value is a read: do not rewrite the
    // record (an empty `vibe_limits` would erase the existing overrides).
    if limits.as_object().is_some_and(|map| map.is_empty()) {
        return Ok(policy.normalised());
    }
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(SAVE_PROJECT_LIMITS_SQL)
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::Text, _>(format!("{{{PROJECT_LIMITS_KEY}}}"))
        .bind::<diesel::sql_types::Jsonb, _>(&limits)
        .execute(&mut conn)
        .map_err(|e| format!("store project limits: {e}"))?;
    Ok(policy.normalised())
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;
