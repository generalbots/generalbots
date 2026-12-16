//! VM-hour accounting from confirmed running intervals.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::vm_lifecycle::VmLifecycle;
use super::metering::{MeterKind, VMetering, VMeteringRef};

/// Advance the checkpoint and record its interval in one transaction. The VM
/// row lock makes competing sampler/stop transactions settle each interval
/// once. Legacy rows start measuring at their next confirmed observation.
pub(crate) fn record_observation(
    conn: &mut PgConnection,
    vm_id: Uuid,
    status: &str,
    error: Option<&str>,
    account_running_time: bool,
    observed_at: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "WITH sample AS (
            SELECT vm.id, vm.project_id, vm.env, vm.status, vm.usage_checkpoint_at,
                   COALESCE(project.org_id, vm.org_id) AS org_id
            FROM vm_instances AS vm
            LEFT JOIN vibe_projects AS project ON project.id = vm.project_id
            WHERE vm.id = $1 FOR UPDATE OF vm
         ), settled AS (
            INSERT INTO metering_usage
                (org_id, project_id, env, meter, amount, period_start, period_end, vm_instance_id)
            SELECT org_id, project_id, env, $6,
                   EXTRACT(EPOCH FROM ($5 - usage_checkpoint_at))::float8 / 3600.0,
                   usage_checkpoint_at, $5, id
            FROM sample
            WHERE $4 AND status = 'running' AND usage_checkpoint_at < $5
         )
         UPDATE vm_instances AS vm
         SET status = $2, error = $3,
             updated_at = CASE WHEN vm.status IS DISTINCT FROM $2
                                    OR vm.error IS DISTINCT FROM $3 THEN $5 ELSE updated_at END,
             usage_checkpoint_at = CASE WHEN $2 = 'running'
                 THEN GREATEST($5, sample.usage_checkpoint_at) ELSE NULL END
         FROM sample WHERE vm.id = sample.id",
    )
    .bind::<diesel::sql_types::Uuid, _>(vm_id)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(error)
    .bind::<diesel::sql_types::Bool, _>(account_running_time)
    .bind::<diesel::sql_types::Timestamptz, _>(observed_at)
    .bind::<diesel::sql_types::Text, _>(MeterKind::VmHours.as_str())
    .execute(conn)
    .map_err(|error| format!("record VM observation: {error}"))?;
    Ok(())
}

impl VMetering {
    pub fn sample_running_vm_hours(&self) -> Result<(), String> {
        let lifecycle = VmLifecycle::new(self.pool.clone());
        for vm in lifecycle.list_all()? {
            if vm.status == "running" {
                if let Err(error) = lifecycle.sample_running_usage(&vm) {
                    log::warn!("Vibe metering: could not sample VM {}: {error}", vm.id);
                }
            }
        }
        Ok(())
    }

    pub fn spawn_vm_hours_sampler(metering: VMeteringRef, every_secs: u64) {
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(tokio::time::Duration::from_secs(every_secs)).await;
                let metering = metering.clone();
                match tokio::task::spawn_blocking(move || metering.sample_running_vm_hours()).await {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => log::warn!("Vibe metering sampler: {error}"),
                    Err(error) => log::warn!("Vibe metering sampler task: {error}"),
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::connection::SimpleConnection;

    #[test]
    #[ignore = "requires isolated PostgreSQL via BOTVIBE_TEST_DATABASE_URL"]
    fn samples_stop_retries_and_restarts_settle_each_interval_once() -> Result<(), Box<dyn std::error::Error>> {
        let mut conn = PgConnection::establish(&std::env::var("BOTVIBE_TEST_DATABASE_URL")?)?;
        // Temporary tables shadow any permanent application data in this
        // connection. Each observation uses a separate committed statement.
        conn.batch_execute(
            "CREATE TEMP TABLE vm_instances (
                id UUID PRIMARY KEY, project_id UUID, env TEXT, org_id UUID, status TEXT,
                error TEXT, updated_at TIMESTAMPTZ, usage_checkpoint_at TIMESTAMPTZ
             );
             CREATE TEMP TABLE vibe_projects (id UUID PRIMARY KEY, org_id UUID);
             CREATE TEMP TABLE metering_usage (
                org_id UUID, project_id UUID, env TEXT, meter TEXT, amount FLOAT8,
                period_start TIMESTAMPTZ, period_end TIMESTAMPTZ, vm_instance_id UUID
             );",
        )?;
        let start = DateTime::from_timestamp(1_800_000_000, 0).ok_or("invalid fixture time")?;
        let vm_id = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO vm_instances (id, project_id, env, org_id, status, updated_at)
             VALUES ($1, $1, 'development', $1, 'created', $2)",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm_id)
        .bind::<diesel::sql_types::Timestamptz, _>(start)
        .execute(&mut conn)?;

        for (minutes, status, settle) in [
            (0, "running", true), (60, "running", true), (120, "running", true),
            (150, "stopped", true), (180, "stopped", true),
        ] {
            record_observation(
                &mut conn, vm_id, status, None, settle, start + chrono::Duration::minutes(minutes),
            )?;
        }
        let total = |conn: &mut PgConnection| {
            diesel::sql_query("SELECT SUM(amount)::float8 AS value FROM metering_usage")
                .get_result::<crate::metering::F64Cell>(conn)
                .map(|sum| sum.value)
        };
        assert_eq!(total(&mut conn)?, 2.5);
        record_observation(&mut conn, vm_id, "running", None, true, start + chrono::Duration::hours(4))?;
        record_observation(&mut conn, vm_id, "stopped", None, true, start + chrono::Duration::hours(5))?;
        assert_eq!(total(&mut conn)?, 3.5);
        Ok(())
    }
}
