//! VM-hour accounting from confirmed running intervals.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;
use crate::vm_lifecycle::VmLifecycle;
use super::metering::{MeterKind, VMetering, VMeteringRef};
mod sql;
pub(crate) use sql::RECORD_OBSERVATION_SQL;
/// Advance the checkpoint and record its interval in one transaction.
pub(crate) fn record_observation(
    conn: &mut PgConnection,
    vm_id: Uuid,
    status: &str,
    error: Option<&str>,
    account_running_time: bool,
    observed_at: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(RECORD_OBSERVATION_SQL)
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

#[cfg(test)] mod fixture;
#[cfg(test)] mod tests {
    use super::*;
    use super::fixture::{observe_in_transaction, observe_with_account, reset_fixture, CountCell};
    use diesel::connection::{Connection, SimpleConnection};
    use std::sync::{Arc, Barrier};

    fn settle_interval(
        checkpoint: Option<DateTime<Utc>>,
        previous_status: &str,
        account_running_time: bool,
        observed_at: DateTime<Utc>,
    ) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        if !account_running_time || previous_status != "running" {
            return None;
        }
        let start = checkpoint?;
        (start < observed_at).then_some((start, observed_at))
    }

    fn clipped_hours(
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        now: DateTime<Utc>,
        window_seconds: i64,
    ) -> f64 {
        let lower = now - chrono::Duration::seconds(window_seconds);
        let clipped_start = if start > lower { start } else { lower };
        if end <= clipped_start {
            0.0
        } else {
            (end - clipped_start).num_milliseconds() as f64 / 3_600_000.0
        }
    }

    #[test]
    fn accounting_model_settles_once_and_excludes_downtime() -> Result<(), String> {
        let start = DateTime::from_timestamp(1_800_000_000, 0)
            .ok_or_else(|| "invalid fixture time".to_string())?;
        let mut status = "created";
        let mut checkpoint: Option<DateTime<Utc>> = None;
        let mut entries: Vec<(DateTime<Utc>, DateTime<Utc>)> = Vec::new();
        for (minutes, next_status, account) in [
            (0, "running", true),
            (60, "running", true),
            (60, "running", true),
            (120, "running", true),
            (150, "stopped", true),
            (180, "stopped", true),
            (240, "running", true),
            (300, "running", true),
            (330, "stopped", true),
        ] {
            let observed = start + chrono::Duration::minutes(minutes);
            if let Some(entry) = settle_interval(checkpoint, status, account, observed) {
                entries.push(entry);
            }
            status = next_status;
            checkpoint = if next_status == "running" {
                Some(observed)
            } else {
                None
            };
        }
        let total: f64 = entries
            .iter()
            .map(|(a, b)| (*b - *a).num_milliseconds() as f64 / 3_600_000.0)
            .sum();
        assert!((total - 4.0).abs() < 1e-9, "expected 4h total, got {total}");
        // First continuous run: 2.5h while inside the 30-day window.
        let first_run_end = entries
            .get(2)
            .map(|(_, end)| *end)
            .ok_or_else(|| "first run end".to_string())?;
        let inside_now = first_run_end + chrono::Duration::minutes(30);
        let inside_total: f64 = entries
            .iter()
            .filter(|entry| entry.1 <= first_run_end)
            .map(|entry| clipped_hours(entry.0, entry.1, inside_now, 30 * 24 * 3600))
            .sum();
        assert!((inside_total - 2.5).abs() < 1e-9);
        // Boundary crossing clips the part outside the moving window.
        let boundary_now = start + chrono::Duration::days(30) + chrono::Duration::hours(2);
        let boundary_total: f64 = entries
            .iter()
            .filter(|entry| entry.1 <= first_run_end)
            .map(|entry| clipped_hours(entry.0, entry.1, boundary_now, 30 * 24 * 3600))
            .sum();
        assert!((boundary_total - 0.5).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn failed_skipped_and_unaccounted_observations_never_settle() -> Result<(), String> {
        let start = DateTime::from_timestamp(1_800_000_000, 0)
            .ok_or_else(|| "invalid fixture time".to_string())?;
        let later = start + chrono::Duration::minutes(60);
        assert_eq!(settle_interval(None, "created", false, later), None);
        assert_eq!(settle_interval(None, "failed", false, later), None);
        assert_eq!(settle_interval(None, "skipped", false, later), None);
        assert_eq!(settle_interval(Some(start), "running", false, later), None);
        assert_eq!(settle_interval(Some(start), "stopped", true, later), None);
        assert_eq!(settle_interval(Some(later), "running", true, later), None);
        assert_eq!(
            settle_interval(Some(start), "running", true, later),
            Some((start, later))
        );
        Ok(())
    }

    #[test]
    fn record_observation_sql_guards_running_checkpoint_and_account_flag() {
        assert!(RECORD_OBSERVATION_SQL.contains("FOR UPDATE OF vm"));
        assert!(RECORD_OBSERVATION_SQL.contains(
            "WHERE $4 AND status = 'running' AND usage_checkpoint_at < $5"
        ));
        assert!(RECORD_OBSERVATION_SQL.contains(
            "THEN GREATEST($5, sample.usage_checkpoint_at) ELSE NULL END"
        ));
        assert!(RECORD_OBSERVATION_SQL.contains("EXTRACT(EPOCH FROM ($5 - usage_checkpoint_at))"));
    }

    #[test]
    fn samples_stop_retries_and_restarts_settle_each_interval_once(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let url = match std::env::var("BOTVIBE_TEST_DATABASE_URL") {
            Ok(value) if !value.trim().is_empty() => value,
            _ => {
                if std::env::var("BOTVIBE_REQUIRE_TEST_DATABASE").as_deref() == Ok("1") {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Other,
                        "BOTVIBE_REQUIRE_TEST_DATABASE=1 but BOTVIBE_TEST_DATABASE_URL is unset",
                    )
                    .into());
                }
                eprintln!("skipping VM-hour PostgreSQL fixture: BOTVIBE_TEST_DATABASE_URL is unset");
                return Ok(());
            }
        };
        let mut conn = PgConnection::establish(&url)?;
        reset_fixture(&mut conn)?;
        let start = DateTime::from_timestamp(1_800_000_000, 0).ok_or("invalid fixture time")?;
        let org = Uuid::new_v4();
        let branch = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let vm_id = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO vibe_projects (id, org_id, branch_id) VALUES ($1, $2, $3)",
        )
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)?;
        diesel::sql_query(
            "INSERT INTO vm_instances
                (id, project_id, env, org_id, status, updated_at)
             VALUES ($1, $2, 'development', $3, 'created', $4)",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm_id)
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Timestamptz, _>(start)
        .execute(&mut conn)?;
        diesel::sql_query(
            "INSERT INTO billing_recurring (branch_id, status, description)
             VALUES ($1, 'active', 'shared')",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)?;
        diesel::sql_query(
            "INSERT INTO metering_limits (org_id, scope, meter, hard_limit)
             VALUES ($1, 'shared', 'vm_hours', 100)",
        )
        .bind::<diesel::sql_types::Uuid, _>(org)
        .execute(&mut conn)?;

        let manager = diesel::r2d2::ConnectionManager::<PgConnection>::new(url.as_str());
        let pool = diesel::r2d2::Pool::builder().max_size(4).build(manager)?;
        let metering = VMetering::new(pool);

        let raw_sum = |conn: &mut PgConnection| -> Result<f64, Box<dyn std::error::Error>> {
            let cell = diesel::sql_query(
                "SELECT COALESCE(SUM(amount), 0)::float8 AS value FROM metering_usage",
            )
            .get_result::<crate::metering::F64Cell>(conn)?;
            Ok(cell.value)
        };
        let vm_sum = |conn: &mut PgConnection,
                      vm: Uuid|
         -> Result<f64, Box<dyn std::error::Error>> {
            let cell = diesel::sql_query(
                "SELECT COALESCE(SUM(amount), 0)::float8 AS value FROM metering_usage
                 WHERE vm_instance_id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(vm)
            .get_result::<crate::metering::F64Cell>(conn)?;
            Ok(cell.value)
        };
        let view_sum =
            |metering: &VMetering, now: DateTime<Utc>| -> Result<f64, Box<dyn std::error::Error>> {
                let rows = metering
                    .usage_by_project_at(project_id, now)
                    .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
                let amount = rows
                    .into_iter()
                    .find(|row| row.meter == "vm_hours")
                    .map(|row| row.amount)
                    .unwrap_or(0.0);
                let summary = metering
                    .summary_at(project_id, now)
                    .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
                let summary_amount = summary
                    .rows
                    .iter()
                    .find(|row| row.meter == "vm_hours")
                    .map(|row| row.amount)
                    .unwrap_or(0.0);
                assert!((summary_amount - amount).abs() < 1e-9);
                Ok(amount)
            };
        let set_cap =
            |conn: &mut PgConnection, limit: f64| -> Result<(), Box<dyn std::error::Error>> {
                diesel::sql_query(
                    "UPDATE metering_limits SET hard_limit = $1
                     WHERE org_id = $2 AND meter = 'vm_hours'",
                )
                .bind::<diesel::sql_types::Float8, _>(limit)
                .bind::<diesel::sql_types::Uuid, _>(org)
                .execute(conn)?;
                Ok(())
            };
        let cap_allows = |now: DateTime<Utc>| -> Result<bool, Box<dyn std::error::Error>> {
            metering
                .enforce_cap_at(org, branch, MeterKind::VmHours, now)
                .map(|result| result.allowed)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error).into())
        };

        for (minutes, status) in [
            (0, "running"),
            (60, "running"),
            (60, "running"),
            (120, "running"),
            (150, "stopped"),
            (180, "stopped"),
        ] {
            observe_in_transaction(
                &mut conn,
                vm_id,
                status,
                start + chrono::Duration::minutes(minutes),
            )?;
        }
        let inside_now = start + chrono::Duration::minutes(150);
        assert!((raw_sum(&mut conn)? - 2.5).abs() < 1e-9);
        assert!((view_sum(&metering, inside_now)? - 2.5).abs() < 1e-9);
        set_cap(&mut conn, 2.5)?;
        assert!(metering
            .enforce_cap_at(org, branch, MeterKind::VmHours, inside_now)
            .is_err());
        set_cap(&mut conn, 2.6)?;
        assert!(cap_allows(inside_now)?);

        // Boundary crossing clips outside-window usage/caps (2.5h -> 0.5h).
        let boundary_now = start + chrono::Duration::days(30) + chrono::Duration::hours(2);
        assert!((view_sum(&metering, boundary_now)? - 0.5).abs() < 1e-9);
        set_cap(&mut conn, 0.5)?;
        assert!(metering
            .enforce_cap_at(org, branch, MeterKind::VmHours, boundary_now)
            .is_err());
        set_cap(&mut conn, 0.6)?;
        assert!(cap_allows(boundary_now)?);

        // Restart after downtime settles only the new running interval.
        for (minutes, status) in [(240, "running"), (300, "running"), (330, "stopped")] {
            observe_in_transaction(
                &mut conn,
                vm_id,
                status,
                start + chrono::Duration::minutes(minutes),
            )?;
        }
        let after_restart = start + chrono::Duration::minutes(360);
        assert!((raw_sum(&mut conn)? - 4.0).abs() < 1e-9);
        assert!((view_sum(&metering, after_restart)? - 4.0).abs() < 1e-9);
        set_cap(&mut conn, 4.0)?;
        assert!(metering
            .enforce_cap_at(org, branch, MeterKind::VmHours, after_restart)
            .is_err());
        set_cap(&mut conn, 4.1)?;
        assert!(cap_allows(after_restart)?);

        // Failed provisioning, skipped instances and unaccounted observations
        // never settle time.
        let failed_vm = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO vm_instances
                (id, project_id, env, org_id, status, updated_at)
             VALUES ($1, $2, 'development', $3, 'created', $4)",
        )
        .bind::<diesel::sql_types::Uuid, _>(failed_vm)
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Timestamptz, _>(start)
        .execute(&mut conn)?;
        observe_with_account(
            &mut conn,
            failed_vm,
            "failed",
            Some("provisioning failed"),
            false,
            start + chrono::Duration::minutes(61),
        )?;
        observe_with_account(
            &mut conn,
            failed_vm,
            "skipped",
            None,
            false,
            start + chrono::Duration::minutes(62),
        )?;
        observe_with_account(
            &mut conn,
            failed_vm,
            "running",
            None,
            false,
            start + chrono::Duration::minutes(63),
        )?;
        assert!(vm_sum(&mut conn, failed_vm)?.abs() < 1e-9);
        assert!((raw_sum(&mut conn)? - 4.0).abs() < 1e-9);

        // Concurrent sample/stop on separate transactions settle once.
        diesel::sql_query("DELETE FROM metering_usage").execute(&mut conn)?;
        let vm2 = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO vm_instances
                (id, project_id, env, org_id, status, updated_at)
             VALUES ($1, $2, 'development', $3, 'created', $4)",
        )
        .bind::<diesel::sql_types::Uuid, _>(vm2)
        .bind::<diesel::sql_types::Uuid, _>(project_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Timestamptz, _>(start)
        .execute(&mut conn)?;
        observe_in_transaction(&mut conn, vm2, "running", start)?;
        let concurrent_at = start + chrono::Duration::minutes(60);
        let barrier = Arc::new(Barrier::new(3));
        let mut handles = Vec::new();
        for status in ["running", "stopped"] {
            let thread_url = url.clone();
            let thread_barrier = Arc::clone(&barrier);
            let status = status.to_string();
            handles.push(std::thread::spawn(move || -> Result<(), String> {
                let mut thread_conn =
                    PgConnection::establish(&thread_url).map_err(|error| error.to_string())?;
                let _ = thread_barrier.wait();
                thread_conn
                    .transaction::<(), diesel::result::Error, _>(|tx| {
                        record_observation(tx, vm2, &status, None, true, concurrent_at)
                            .map_err(|_| diesel::result::Error::RollbackTransaction)
                    })
                    .map_err(|error| error.to_string())?;
                Ok(())
            }));
        }
        let _ = barrier.wait();
        for handle in handles {
            handle
                .join()
                .map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::Other, "concurrent thread panicked")
                })?
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
        }
        assert!((raw_sum(&mut conn)? - 1.0).abs() < 1e-9);
        let concurrent_rows =
            diesel::sql_query("SELECT COUNT(*)::bigint AS count FROM metering_usage")
                .get_result::<CountCell>(&mut conn)?;
        assert_eq!(concurrent_rows.count, 1);
        // Retrying both operations in the same interval adds nothing.
        observe_in_transaction(&mut conn, vm2, "running", concurrent_at)?;
        observe_in_transaction(&mut conn, vm2, "stopped", concurrent_at)?;
        assert!((raw_sum(&mut conn)? - 1.0).abs() < 1e-9);
        conn.batch_execute(
            "DROP TABLE IF EXISTS metering_usage, metering_limits, vm_instances,
                 vibe_projects, billing_recurring CASCADE;",
        )?;
        Ok(())
    }
}
