//! PostgreSQL durable adapters for General Bots scale coordination.
//!
//! These adapters back the contracts committed in `botcontracts` and the
//! in-process reference adapters in `botscale` with the additive tables from
//! `migrations/6.10.12-scale-coordination`, `6.10.13-scale-runtime` and
//! `6.10.14-hyperscale-cells`.
//! Single-machine `--role all` remains on the local path; distributed roles use
//! these authoritative PostgreSQL paths.

pub mod auth;
pub mod cell;
pub mod cluster;
pub mod host_channel;
pub mod outbox;
pub mod partitioned_outbox;
pub mod placement;
pub mod placement_control;
pub mod runs;
pub mod scheduler;
pub mod worker;

use diesel::prelude::*;

pub type PgPool =
    diesel::r2d2::Pool<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

pub(crate) fn pool_get(pool: &PgPool) -> Result<diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>, String> {
    pool.get().map_err(|error| format!("scale postgres pool: {error}"))
}

pub(crate) fn begin(conn: &mut PgConnection) -> Result<(), String> {
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map(|_| ())
        .map_err(|error| format!("scale postgres begin: {error}"))
}

pub(crate) fn commit(conn: &mut PgConnection) -> Result<(), String> {
    diesel::sql_query("COMMIT")
        .execute(conn)
        .map(|_| ())
        .map_err(|error| format!("scale postgres commit: {error}"))
}

pub(crate) fn rollback(conn: &mut PgConnection) {
    let _ = diesel::sql_query("ROLLBACK").execute(conn);
}
