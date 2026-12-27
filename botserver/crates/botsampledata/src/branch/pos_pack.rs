//! Module-scoped branch sample data enable/clear used by Settings (#4633).
//!
//! The Settings → Sample workday (`/api/settings/sample`) activates the
//! `store` group directly against the branch-scoped `botsampledata` pack, so
//! sample POS rows use the documented deterministic `gb-sample-*` contract
//! and are removed only through the ledger of registered row ids.

use diesel::prelude::*;
use diesel::sql_query;
use uuid::Uuid;

use super::seed::EnableReport;
use super::store::PurgeReport;
use super::{PackScope, MODULES};

/// POS tables live in `pos_products`/`pos_orders`. They are normally created
/// by the POS runtime; enabling samples first must still be safe on a fresh
/// branch, so create the same idempotent base tables before seeding.
const POS_SCHEMA_SQL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS pos_products (
        id UUID PRIMARY KEY,
        sku TEXT NOT NULL,
        name TEXT NOT NULL,
        price NUMERIC(18,2) NOT NULL DEFAULT 0,
        stock BIGINT NOT NULL DEFAULT 0,
        category VARCHAR(100) NOT NULL DEFAULT 'general',
        active BOOLEAN NOT NULL DEFAULT true,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        product_id UUID
    )",
    "CREATE TABLE IF NOT EXISTS pos_orders (
        id UUID PRIMARY KEY,
        items JSONB NOT NULL,
        tax NUMERIC(18,2) NOT NULL DEFAULT 0,
        total NUMERIC(18,2) NOT NULL DEFAULT 0,
        status VARCHAR(30) NOT NULL DEFAULT 'created',
        payment_method VARCHAR(50) NOT NULL DEFAULT 'cash',
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        client_reference TEXT
    )",
];

pub(super) fn ensure_pos_schema(conn: &mut PgConnection) -> Result<(), String> {
    for statement in POS_SCHEMA_SQL {
        sql_query(*statement)
            .execute(conn)
            .map_err(|error| format!("ensure POS sample schema: {error}"))?;
    }
    Ok(())
}

fn module_spec(module: &str) -> Result<&'static super::ModuleSpec, String> {
    MODULES
        .iter()
        .find(|spec| spec.name == module)
        .ok_or_else(|| format!("unknown sample module {module}"))
}

/// Enable one pack for a resolved branch. Tables are checked as a whole: a
/// missing table reports the module as skipped instead of leaving half a seed.
pub fn enable_module(
    conn: &mut PgConnection,
    scope: &PackScope,
    module: &str,
    actor: &str,
) -> Result<EnableReport, String> {
    let spec = module_spec(module)?;
    if module == "pos" {
        ensure_pos_schema(conn)?;
    }
    let run = super::store::ensure_run(conn, scope.branch_id, actor)?;
    let missing: Vec<&str> = spec
        .tables
        .iter()
        .copied()
        .filter(|table| !super::store::table_exists(conn, table))
        .collect();
    if !missing.is_empty() {
        return Ok(EnableReport {
            run_id: run,
            enabled: Vec::new(),
            skipped: vec![(
                module.to_string(),
                format!("missing table(s): {}", missing.join(", ")),
            )],
        });
    }
    let rows = super::seed::seed_module(conn, scope, run, module)?;
    Ok(EnableReport {
        run_id: run,
        enabled: vec![(module.to_string(), rows)],
        skipped: Vec::new(),
    })
}

/// Clear only the registered rows of one pack for the branch.
pub fn disable_module(
    conn: &mut PgConnection,
    branch_id: Uuid,
    module: &str,
    force: bool,
    actor: &str,
) -> Result<PurgeReport, String> {
    let _ = module_spec(module)?;
    super::store::purge_module(conn, branch_id, module, force, actor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pos_module_owns_branch_scoped_products_and_orders() {
        let spec = module_spec("pos").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(spec.tables, &["pos_products", "pos_orders"]);
        assert_eq!(spec.planned_rows, 6);
        assert!(module_spec("missing-module").is_err());
        assert_eq!(super::super::MARKER, "gb-sample");
    }

    #[test]
    fn pos_schema_is_idempotent_and_branch_scoped() {
        assert_eq!(POS_SCHEMA_SQL.len(), 2);
        assert!(POS_SCHEMA_SQL[0].contains("CREATE TABLE IF NOT EXISTS pos_products"));
        assert!(POS_SCHEMA_SQL[0].contains("branch_id UUID NOT NULL"));
        assert!(POS_SCHEMA_SQL[1].contains("CREATE TABLE IF NOT EXISTS pos_orders"));
        assert!(POS_SCHEMA_SQL[1].contains("branch_id UUID NOT NULL"));
        for statement in POS_SCHEMA_SQL {
            assert!(!statement.to_ascii_lowercase().contains("secret"));
        }
    }
}
