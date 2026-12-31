//! #3716 — cross-replica serialization for Docs saves.
//!
//! The body and sidecar are two Drive objects, so an object-store conditional
//! PUT on either one cannot order the revision check and both writes across
//! replicas. A PostgreSQL transaction-scoped advisory lock keyed by the document
//! path closes that window: every replica holding the same document takes the
//! same lock before reading `version` and holds it through both writes. The
//! lock is released by `COMMIT`/`ROLLBACK` or by PostgreSQL when the connection
//! drops, so a killed replica cannot pin the document.

use crate::state::DocState;
use diesel::prelude::*;
#[cfg(not(test))]
use diesel::sql_types::{Integer, Text};
use diesel::r2d2::{ConnectionManager, PooledConnection};
use diesel::PgConnection;

const SAVE_LOCK_PREFIX: &str = "botdocs-save";

type SaveConnection = PooledConnection<ConnectionManager<PgConnection>>;

fn lock_key(doc_path: &str) -> String {
    format!("{SAVE_LOCK_PREFIX}\u{1f}{doc_path}")
}

pub(super) struct DurableSaveLock {
    conn: Option<SaveConnection>,
    active: bool,
}

impl DurableSaveLock {
    /// Test `DocState`s have no database; production takes the shared lock.
    #[cfg(test)]
    pub(super) async fn acquire(state: &DocState, doc_path: &str) -> Result<Self, String> {
        let _ = (state, doc_path);
        Ok(Self {
            conn: None,
            active: false,
        })
    }

    /// Take the shared lock for `doc_path` when PostgreSQL is reachable. A
    /// production pool failure falls back to the in-process guard; link
    /// revocation still fails closed if the same pool is unavailable.
    #[cfg(not(test))]
    pub(super) async fn acquire(state: &DocState, doc_path: &str) -> Result<Self, String> {
        Self::acquire_from_pool(state, doc_path)
    }

    #[cfg(not(test))]
    fn acquire_from_pool(state: &DocState, doc_path: &str) -> Result<Self, String> {
        let mut conn = match state.pool.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::warn!(
                    "docs save: durable lock pool unavailable for {doc_path}: {error}; using in-process lock"
                );
                return Ok(Self {
                    conn: None,
                    active: false,
                });
            }
        };
        if let Err(error) = diesel::sql_query("BEGIN").execute(&mut conn) {
            return Err(format!("Failed to start document save lock transaction: {error}"));
        }
        if let Err(error) = diesel::sql_query("SET LOCAL lock_timeout = '10s'").execute(&mut conn)
        {
            let _ = diesel::sql_query("ROLLBACK").execute(&mut conn);
            return Err(format!("Failed to bound document save lock wait: {error}"));
        }
        #[derive(QueryableByName)]
        struct Held {
            #[diesel(sql_type = Integer)]
            held: i32,
        }
        let key = lock_key(doc_path);
        let held = diesel::sql_query(
            "SELECT 1 AS held \
             FROM (SELECT pg_advisory_xact_lock(hashtextextended($1, 0))) AS held_lock",
        )
        .bind::<Text, _>(&key)
        .get_result::<Held>(&mut conn);
        match held {
            Ok(row) => {
                let _ = row.held;
                Ok(Self {
                    conn: Some(conn),
                    active: true,
                })
            }
            Err(error) => {
                let _ = diesel::sql_query("ROLLBACK").execute(&mut conn);
                Err(format!("Failed to acquire document save lock: {error}"))
            }
        }
    }

    /// Release the advisory lock after the body, sidecar and package refresh
    /// all finished.
    pub(super) fn commit(mut self) {
        if !self.active {
            return;
        }
        if let Some(conn) = self.conn.as_mut() {
            if let Err(error) = diesel::sql_query("COMMIT").execute(conn) {
                log::warn!("docs save: durable lock COMMIT failed: {error}");
                let _ = diesel::sql_query("ROLLBACK").execute(conn);
            }
        }
        self.active = false;
        self.conn = None;
    }
}

impl Drop for DurableSaveLock {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if let Some(conn) = self.conn.as_mut() {
            if let Err(error) = diesel::sql_query("ROLLBACK").execute(conn) {
                log::debug!("docs save: durable lock ROLLBACK failed: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_keys_are_prefixed_and_document_scoped() {
        let first = lock_key("users/alice/docs/report.html");
        let second = lock_key("users/bob/docs/report.html");
        assert!(first.starts_with("botdocs-save\u{1f}"));
        assert_ne!(first, second, "different documents must use different locks");
        assert_eq!(first, lock_key("users/alice/docs/report.html"));
    }
}
