use diesel::connection::SimpleConnection;
use uuid::Uuid;

use super::*;

pub(super) fn reset_fixture(conn: &mut PgConnection) -> Result<(), Box<dyn std::error::Error>> {
    conn.batch_execute(
        "DROP TABLE IF EXISTS metering_usage, metering_limits, vm_instances,
             vibe_projects, billing_recurring CASCADE;
         CREATE TABLE vm_instances (
            id UUID PRIMARY KEY, project_id UUID NOT NULL, env TEXT NOT NULL,
            org_id UUID NOT NULL, status TEXT NOT NULL, error TEXT,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), usage_checkpoint_at TIMESTAMPTZ
         );
         CREATE TABLE vibe_projects (
            id UUID PRIMARY KEY, org_id UUID NOT NULL, branch_id UUID NOT NULL
         );
         CREATE TABLE metering_usage (
            id UUID PRIMARY KEY DEFAULT md5(random()::text || clock_timestamp()::text)::uuid,
            org_id UUID NOT NULL, project_id UUID, env TEXT NOT NULL, meter TEXT NOT NULL,
            amount DOUBLE PRECISION NOT NULL, period_start TIMESTAMPTZ NOT NULL,
            period_end TIMESTAMPTZ NOT NULL, vm_instance_id UUID
         );
         CREATE TABLE metering_limits (
            org_id UUID NOT NULL, scope TEXT NOT NULL, meter TEXT NOT NULL,
            hard_limit DOUBLE PRECISION, soft_limit DOUBLE PRECISION
         );
         CREATE TABLE billing_recurring (
            branch_id UUID NOT NULL, status TEXT NOT NULL, description TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
         );",
    )?;
    Ok(())
}

pub(super) fn observe_with_account(
    conn: &mut PgConnection,
    vm_id: Uuid,
    status: &str,
    error: Option<&str>,
    account_running_time: bool,
    observed_at: DateTime<Utc>,
) -> Result<(), Box<dyn std::error::Error>> {
    conn.transaction::<(), diesel::result::Error, _>(|tx| {
        record_observation(tx, vm_id, status, error, account_running_time, observed_at)
            .map_err(|_| diesel::result::Error::RollbackTransaction)
    })?;
    Ok(())
}

pub(super) fn observe_in_transaction(
    conn: &mut PgConnection,
    vm_id: Uuid,
    status: &str,
    observed_at: DateTime<Utc>,
) -> Result<(), Box<dyn std::error::Error>> {
    observe_with_account(conn, vm_id, status, None, true, observed_at)
}

#[derive(diesel::QueryableByName)]
pub(super) struct CountCell {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub(super) count: i64,
}
