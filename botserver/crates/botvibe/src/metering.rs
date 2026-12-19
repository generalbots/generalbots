use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

pub use crate::metering_schema::{
    EnforceResult, LimitRow, MeterKind, MeterPlan, UsageRow, UsageSummary, METERING_SCHEMA,
};
pub use crate::schema::ensure_schema_sql;
use crate::types::DbPool;

pub type VMeteringRef = std::sync::Arc<VMetering>;

type Conn = diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

#[derive(diesel::QueryableByName)]
pub(crate) struct F64Cell {
    #[diesel(sql_type = diesel::sql_types::Float8)]
    pub(crate) value: f64,
}

#[derive(diesel::QueryableByName)]
struct I64Cell {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    value: i64,
}

const DEFAULT_WINDOW_SECONDS: i64 = 30 * 24 * 3600;

/// Parses the metering window (#2069 VIB-2).
///
/// A missing, blank, non-numeric, zero or negative value falls back to the
/// 30-day default: a negative window would place `period_start` in the future,
/// so every usage query would silently return nothing and no cap would ever be
/// enforced.
pub(crate) fn window_seconds_from(raw: Option<&str>) -> i64 {
    raw.and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_WINDOW_SECONDS)
}

/// Cap policy (#2069 VIB-2), separated from the two queries that feed it.
///
/// * `cap <= 0` (including a missing limit row) means "no cap": allowed.
/// * `used >= cap` is refused, naming the plan and both numbers.
/// * `NaN` compares false against everything, so it behaves as "no cap" —
///   documented, not a silent bypass of a real limit: a NaN cap can only come
///   from a corrupted `metering_limits` row.
pub(crate) fn cap_decision(
    plan: MeterPlan,
    meter: MeterKind,
    used: f64,
    cap: f64,
) -> Result<EnforceResult, String> {
    if cap <= 0.0 {
        return Ok(EnforceResult {
            allowed: true,
            metered: meter.as_str().to_string(),
        });
    }
    if used >= cap {
        return Err(format!(
            "metering '{}' cap reached: {used:.2} of {cap:.2} ({} plan) — upgrade to continue",
            meter.as_str(),
            plan.as_str()
        ));
    }
    Ok(EnforceResult {
        allowed: true,
        metered: meter.as_str().to_string(),
    })
}

#[derive(Clone)]
pub struct VMetering {
    pub(crate) pool: DbPool,
}

impl VMetering {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    pub(crate) fn conn(&self) -> Result<Conn, String> {
        self.pool.get().map_err(|e| format!("db pool: {e}"))
    }

    pub fn ensure_schema(&self) -> Result<(), String> {
        let mut conn = self.conn()?;
        ensure_schema_sql(&mut conn, METERING_SCHEMA, "metering schema")?;
        Ok(())
    }

    fn project_scope(&self, conn: &mut Conn, project_id: Uuid) -> Result<(Uuid, Uuid), String> {
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            branch_id: Uuid,
        }
        let row = diesel::sql_query("SELECT org_id, branch_id FROM vibe_projects WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(project_id)
            .get_result::<Row>(conn)
            .map_err(|e| format!("project lookup: {e}"))?;
        Ok((row.org_id, row.branch_id))
    }

    fn plan_for(&self, conn: &mut Conn, branch_id: Uuid) -> Result<MeterPlan, String> {
        if branch_id.is_nil() {
            return Ok(MeterPlan::Free);
        }
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Text)]
            plan_name: String,
        }
        // The plan is persisted in `billing_recurring.description`
        // ('Free Plan', 'shared - 14 Day Trial', 'private-cloud', ...);
        // there is no `plan_name` column in the table schema.
        let plan: Option<Row> = diesel::sql_query(
            "SELECT description AS plan_name FROM billing_recurring \
             WHERE branch_id = $1 AND status = 'active' \
             ORDER BY created_at DESC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Row>(conn)
        .optional()
        .map_err(|e| format!("plan lookup: {e}"))?;
        Ok(plan
            .map(|r| r.plan_name)
            .as_deref()
            .map(MeterPlan::parse)
            .unwrap_or(MeterPlan::Free))
    }

    pub(crate) fn window_seconds() -> i64 {
        window_seconds_from(None)
    }

    pub fn add_usage(
        &self,
        org_id: Uuid,
        project_id: Option<Uuid>,
        env: &str,
        meter: MeterKind,
        amount: f64,
    ) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "INSERT INTO metering_usage \
             (org_id, project_id, env, meter, amount, period_start, period_end) \
             VALUES ($1, $2, $3, $4, $5, NOW(), NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(project_id)
        .bind::<diesel::sql_types::Text, _>(env)
        .bind::<diesel::sql_types::Text, _>(meter.as_str())
        .bind::<diesel::sql_types::Float8, _>(amount)
        .execute(&mut conn)
        .map_err(|e| format!("meter add: {e}"))?;
        Ok(())
    }

    pub fn usage_by_project(&self, project_id: Uuid) -> Result<Vec<UsageRow>, String> {
        self.usage_by_project_at(project_id, Utc::now())
    }

    pub(crate) fn usage_by_project_at(
        &self,
        project_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Vec<UsageRow>, String> {
        let mut conn = self.conn()?;
        let window = Self::window_seconds();
        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Text)]
            meter: String,
            #[diesel(sql_type = diesel::sql_types::Float8)]
            amount: f64,
        }
        let rows = diesel::sql_query(
            "SELECT meter, SUM(CASE WHEN vm_instance_id IS NOT NULL THEN \
                 EXTRACT(EPOCH FROM (period_end - GREATEST(period_start, $3 - make_interval(secs => $2))))::float8 / 3600.0 \
                 ELSE amount END)::float8 AS amount FROM metering_usage \
             WHERE project_id = $1 AND period_end > $3 - make_interval(secs => $2) \
             AND (meter <> 'vm_hours' OR vm_instance_id IS NOT NULL) \
             GROUP BY meter ORDER BY meter",
        )
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::BigInt, _>(window)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .load::<Row>(&mut conn)
        .map_err(|e| format!("usage query: {e}"))?;
        Ok(rows
            .into_iter()
            .map(|r| UsageRow {
                meter: r.meter,
                amount: r.amount,
                period_start: now - chrono::Duration::seconds(window),
                period_end: now,
            })
            .collect())
    }

    pub fn summary(&self, project_id: Uuid) -> Result<UsageSummary, String> {
        self.summary_at(project_id, Utc::now())
    }

    pub(crate) fn summary_at(
        &self,
        project_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<UsageSummary, String> {
        let mut conn = self.conn()?;
        let (org, branch) = self.project_scope(&mut conn, project_id)?;
        let plan = self.plan_for(&mut conn, branch)?;
        Ok(UsageSummary {
            project_id,
            org_id: org,
            plan: plan.as_str().to_string(),
            window_seconds: Self::window_seconds(),
            rows: self.usage_by_project_at(project_id, now)?,
        })
    }

    pub fn limits(&self, org_id: Uuid) -> Result<Vec<LimitRow>, String> {
        let mut conn = self.conn()?;
        let rows = diesel::sql_query(
            "SELECT scope, meter, hard_limit, soft_limit FROM metering_limits \
             WHERE org_id = $1 ORDER BY scope, meter",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .load::<LimitRow>(&mut conn)
        .map_err(|e| format!("limits query: {e}"))?;
        Ok(rows)
    }

    pub fn set_limit(
        &self,
        org_id: Uuid,
        scope: MeterPlan,
        meter: MeterKind,
        hard: Option<f64>,
        soft: Option<f64>,
    ) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "INSERT INTO metering_limits (org_id, scope, meter, hard_limit, soft_limit) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (org_id, scope, meter) DO UPDATE \
             SET hard_limit = EXCLUDED.hard_limit, soft_limit = EXCLUDED.soft_limit, \
                 updated_at = NOW()",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Text, _>(scope.as_str())
        .bind::<diesel::sql_types::Text, _>(meter.as_str())
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Float8>, _>(hard)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Float8>, _>(soft)
        .execute(&mut conn)
        .map_err(|e| format!("set limit: {e}"))?;
        Ok(())
    }

    pub fn enforce_cap(
        &self,
        org_id: Uuid,
        branch_id: Uuid,
        meter: MeterKind,
    ) -> Result<EnforceResult, String> {
        self.enforce_cap_at(org_id, branch_id, meter, Utc::now())
    }

    pub(crate) fn enforce_cap_at(
        &self,
        org_id: Uuid,
        branch_id: Uuid,
        meter: MeterKind,
        now: DateTime<Utc>,
    ) -> Result<EnforceResult, String> {
        let mut conn = self.conn()?;
        let plan = self.plan_for(&mut conn, branch_id)?;
        let cap: Option<F64Cell> = diesel::sql_query(
            "SELECT hard_limit AS value FROM metering_limits \
             WHERE org_id = $1 AND scope = $2 AND meter = $3",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Text, _>(plan.as_str())
        .bind::<diesel::sql_types::Text, _>(meter.as_str())
        .get_result::<F64Cell>(&mut conn)
        .optional()
        .map_err(|e| format!("cap lookup: {e}"))?;
        let cap = cap.map(|c| c.value).unwrap_or(0.0);
        if cap <= 0.0 {
            return cap_decision(plan, meter, 0.0, cap);
        }
        let used: F64Cell = diesel::sql_query(
            "SELECT COALESCE(SUM(CASE WHEN vm_instance_id IS NOT NULL THEN \
                 EXTRACT(EPOCH FROM (period_end - GREATEST(period_start, $4 - make_interval(secs => $3))))::float8 / 3600.0 \
                 ELSE amount END), 0)::float8 AS value FROM metering_usage \
             WHERE org_id = $1 AND meter = $2 \
             AND (meter <> 'vm_hours' OR vm_instance_id IS NOT NULL) \
             AND period_end > $4 - make_interval(secs => $3)",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Text, _>(meter.as_str())
        .bind::<diesel::sql_types::BigInt, _>(Self::window_seconds())
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .get_result::<F64Cell>(&mut conn)
        .map_err(|e| format!("usage sum: {e}"))?;
        cap_decision(plan, meter, used.value, cap)
    }

    pub fn record_override(
        &self,
        org_id: Uuid,
        actor_user_id: Uuid,
        reason: &str,
        until: DateTime<Utc>,
    ) -> Result<(), String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "INSERT INTO metering_overrides (org_id, actor_user_id, reason, until) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Uuid, _>(actor_user_id)
        .bind::<diesel::sql_types::Text, _>(reason)
        .bind::<diesel::sql_types::Timestamptz, _>(until)
        .execute(&mut conn)
        .map_err(|e| format!("override: {e}"))?;
        Ok(())
    }

    pub fn add_for_project(
        &self,
        project_id: Uuid,
        env: &str,
        meter: MeterKind,
        amount: f64,
    ) -> Result<(), String> {
        let mut conn = self.conn()?;
        let (org, _branch) = self.project_scope(&mut conn, project_id)?;
        drop(conn);
        self.add_usage(org, Some(project_id), env, meter, amount)
    }

    pub fn enforce_for_project(
        &self,
        project_id: Uuid,
        meter: MeterKind,
    ) -> Result<EnforceResult, String> {
        let mut conn = self.conn()?;
        let (org, branch) = self.project_scope(&mut conn, project_id)?;
        drop(conn);
        self.enforce_cap(org, branch, meter)
    }

    pub fn plan_of_project(&self, project_id: Uuid) -> Result<MeterPlan, String> {
        let mut conn = self.conn()?;
        let (_org, branch) = self.project_scope(&mut conn, project_id)?;
        self.plan_for(&mut conn, branch)
    }

    pub fn project_count(&self, org_id: Uuid, project_type: &str) -> Result<i64, String> {
        let mut conn = self.conn()?;
        diesel::sql_query(
            "SELECT COUNT(*) AS value FROM vibe_projects \
             WHERE org_id = $1 AND project_type = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Text, _>(project_type)
        .get_result::<I64Cell>(&mut conn)
        .map(|c| c.value)
        .map_err(|e| format!("project count: {e}"))
    }

    pub fn enforce_project_creation(
        &self,
        org_id: Uuid,
        branch_id: Uuid,
        project_type: &str,
    ) -> Result<(), String> {
        // Dev/testing escape hatch; mirrors the flag the cloud signup path
        // honors (botcloud::api::handle_signup). Never set in production.
        if std::env::var("SAAS_DISABLE_CAPACITY_CHECK").as_deref() == Ok("1") {
            return Ok(());
        }
        if org_id.is_nil() {
            return Ok(());
        }
        let mut conn = self.conn()?;
        let plan = self.plan_for(&mut conn, branch_id)?;
        match plan {
            MeterPlan::PrivateCloud => Ok(()),
            MeterPlan::Free => {
                // #1291 — kind renamed custom→apps; legacy rows keep "custom".
                let is_apps = project_type.eq_ignore_ascii_case("apps")
                    || project_type.eq_ignore_ascii_case("custom");
                if is_apps {
                    return Err("apps projects require the private-cloud plan".to_string());
                }
                let count = self.project_count(org_id, project_type)?;
                if count >= 1 {
                    return Err(format!(
                        "free plan allows at most 1 '{project_type}' project (currently {count})"
                    ));
                }
                Ok(())
            }
            MeterPlan::Shared => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "metering_tests.rs"]
mod metering_tests;
