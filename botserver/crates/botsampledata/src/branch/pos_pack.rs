//! Module-scoped branch sample data enable/clear used by Settings (#4633).
//!
//! The Settings → Sample workday (`/api/settings/sample`) activates the
//! `store` group directly against the branch-scoped `botsampledata` pack, so
//! sample POS rows use the documented deterministic `gb-sample-*` contract
//! and are removed only through the ledger of registered row ids.

use diesel::prelude::*;
use uuid::Uuid;

use super::seed::EnableReport;
use super::store::PurgeReport;
use super::{PackScope, MODULES};

/// Both Settings and the CLI prepare the same app-owned schemas before
/// checking dependencies. Neither path starts the apps or their auto-seeds.
pub(super) fn prepare_schema(conn: &mut PgConnection, module: &str) -> Result<(), String> {
    match module {
        "pos" => botpos::storage::ensure_schema_on(conn),
        "retail" => botretail::ensure_schema(conn),
        "hr" => bottimeclock::ensure_fixture_schema_on(conn),
        _ => Ok(()),
    }
    .map_err(|error| format!("prepare {module} tables: {error}"))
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
    prepare_schema(conn, module)?;
    let run = super::store::ensure_run(conn, scope.branch_id, actor)?;
    let missing: Vec<&str> = spec
        .tables
        .iter()
        .copied()
        .filter(|table| super::seed::table_required_before_seed(module, table))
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
        assert_eq!(spec.planned_rows, 5);
        assert!(module_spec("missing-module").is_err());
        assert_eq!(super::super::MARKER, "gb-sample");
    }

    #[test]
    fn kyc_fixture_may_create_its_lazy_certificate_table() {
        assert!(!super::super::seed::table_required_before_seed("kyc", "identity_certificates"));
        assert!(super::super::seed::table_required_before_seed("kyc", "identity_profiles"));
        assert!(super::super::seed::table_required_before_seed("pos", "identity_certificates"));
    }

    #[test]
    fn pos_schema_is_idempotent_and_branch_scoped() {
        let schema = include_str!("../../../botpos/src/storage.rs");
        for table in ["pos_products", "pos_orders"] {
            let ddl = schema.split_once(&format!("CREATE TABLE IF NOT EXISTS {table} ("))
                .map(|(_, rest)| rest.split(")\"").next().unwrap_or_default()).unwrap_or_default();
            assert!(ddl.contains("branch_id UUID NOT NULL"));
            assert!(!ddl.to_ascii_lowercase().contains("secret"));
        }
    }
}
