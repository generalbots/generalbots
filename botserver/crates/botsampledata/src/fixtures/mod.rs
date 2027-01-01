//! Canonical deterministic sample fixtures shared by the boot seed
//! (`seed_all_apps`) and the branch sample pack.
//!
//! Every row id is a branch-scoped UUIDv5 derived from
//! `gb-sample:{branch}:{module}:{key}` through [`crate::branch::row_id`], so
//! the boot path and an operator-enabled branch pack converge on the same
//! rows and rerunning either path never duplicates data. No fixture performs
//! network I/O, starts a VM, sends a message or calls a paid model.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Text};
use uuid::Uuid;

pub mod automations;
pub mod meet;
pub mod tasks;

#[cfg(test)]
mod tests;

/// The tenant/branch/actor scope every fixture row is bound to.
#[derive(Debug, Clone, Copy)]
pub struct FixtureScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
}

/// One deterministic row created by a fixture. The branch pack registers each
/// row in its `sample_data_objects` ledger so `disable` can remove exactly the
/// rows it created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureRow {
    pub table: &'static str,
    pub id: Uuid,
}

pub(crate) fn row_id(branch_id: Uuid, module: &str, key: &str) -> Uuid {
    crate::branch::row_id(branch_id, module, key)
}

pub(crate) fn table_exists(conn: &mut PgConnection, name: &str) -> bool {
    #[derive(diesel::QueryableByName)]
    struct Exists {
        #[diesel(sql_type = Bool)]
        exists: bool,
    }
    let result: Result<Exists, _> = sql_query("SELECT to_regclass($1) IS NOT NULL AS exists")
        .bind::<Text, _>(format!("public.{name}"))
        .get_result(conn);
    result.map(|row| row.exists).unwrap_or(false)
}

pub(crate) fn require_tables(conn: &mut PgConnection, tables: &[&str]) -> Result<(), String> {
    let missing: Vec<&str> = tables
        .iter()
        .copied()
        .filter(|table| !table_exists(conn, table))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("missing table(s): {}", missing.join(", ")))
    }
}
