//! Common app pack modules (#4662).
//!
//! Every module is industry-neutral, deterministic (UUID v5 from branch,
//! module and key), idempotent (`ON CONFLICT (id) DO NOTHING`) and recorded in
//! the branch ledger so `disable` removes only registered sample rows. Missing
//! crate-owned tables are reported by `enable` before the module runs; a write
//! failure rolls back the whole module through a savepoint.

pub(super) use super::{branch_suffix, row_id, PackScope, MARKER};
use diesel::Connection;
pub(super) use diesel::prelude::*;
pub(super) use diesel::sql_query;
pub(super) use diesel::sql_types::{Integer, Text, Uuid as SqlUuid};
pub(super) use uuid::Uuid;

pub(super) mod analytics;
pub(super) mod automations;
pub(super) mod business;
pub(super) mod business_extra;
mod calendar;
pub(super) mod extras;
pub(super) mod collab;
pub(super) mod office;
pub(super) mod platform;
pub(super) mod work;
pub(super) mod workplace;

pub(super) fn seed(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
    module: &str,
) -> Result<usize, String> {
    atomic(conn, |conn| match module {
        "office" => office::seed(conn, scope, run),
        "automations" => automations::seed(conn, scope, run),
        "analytics" => analytics::seed_analytics(conn, scope, run),
        "database" => analytics::seed_database(conn, scope, run),
        "approvals" => work::seed_approvals(conn, scope, run),
        "attendant" => work::seed_attendant(conn, scope, run),
        "projects" => work::seed_projects(conn, scope, run),
        "tasks" => work::seed_tasks(conn, scope, run),
        "workspace" => workplace::seed_workspace(conn, scope, run),
        "translation" => workplace::seed_translation(conn, scope, run),
        "notes" => workplace::seed_notes(conn, scope, run),
        "goals" => workplace::seed_goals(conn, scope, run),
        "hr" => business::seed_hr(conn, scope, run),
        "learn" => business::seed_learn(conn, scope, run),
        "lists" => business::seed_lists(conn, scope, run),
        "banking" => business::seed_banking(conn, scope, run),
        "tax" => business::seed_tax(conn, scope, run),
        "kyc" => business_extra::seed_kyc(conn, scope, run),
        "fraud" => business_extra::seed_fraud(conn, scope, run),
        "retail" => business_extra::seed_retail(conn, scope, run),
        "integrations" => business_extra::seed_integrations(conn, scope, run),
        "research" => business_extra::seed_research(conn, scope, run),
        "meet" => platform::seed_meet(conn, scope, run),
        "canvas" => platform::seed_canvas(conn, scope, run),
        "memory" => platform::seed_memory(conn, scope, run),
        "monitoring" => platform::seed_monitoring(conn, scope, run),
        "vision" => platform::seed_vision(conn, scope, run),
        "media" => platform::seed_media(conn, scope, run),
        "video" => platform::seed_video(conn, scope, run),
        other => Err(format!("unknown common sample module {other}")),
    })
}

pub(super) fn seed_products_extra(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    atomic(conn, |conn| {
        let base = extras::products(conn, scope, run)?;
        let fixture = seed_products_fixture(conn, scope, run)?;
        Ok(base + fixture)
    })
}

fn seed_products_fixture(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    let catalog = botproducts::fixtures::scoped_sample_catalog(
        scope.branch_id,
        Some(scope.org_id),
        Some(scope.bot_id),
    )
    .map_err(|error| format!("products fixture: {error}"))?;
    let report = botproducts::fixtures::seed_sample_catalog(
        conn,
        scope.branch_id,
        Some(scope.org_id),
        Some(scope.bot_id),
    )
    .map_err(|error| format!("products fixture seed: {error}"))?;

    for category in &catalog.categories {
        record(conn, run, scope.branch_id, "products", "product_categories", category.id)?;
    }
    for product in &catalog.products {
        record(conn, run, scope.branch_id, "products", "products", product.id)?;
    }
    for service in &catalog.services {
        record(conn, run, scope.branch_id, "products", "services", service.id)?;
    }
    for price_list in &catalog.price_lists {
        record(conn, run, scope.branch_id, "products", "price_lists", price_list.id)?;
    }
    for item in &catalog.price_list_items {
        record(conn, run, scope.branch_id, "products", "price_list_items", item.id)?;
    }

    Ok(report.inserted)
}

pub(super) fn seed_people_extra(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    atomic(conn, |conn| extras::people(conn, scope, run))
}

pub(super) fn seed_calendar_extra(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    atomic(conn, |conn| {
        let rows = extras::calendar(conn, scope, run)?;
        Ok(rows + calendar::seed_schedule(conn, scope, run)?)
    })
}

pub(super) fn seed_billing_extra(
    conn: &mut PgConnection,
    scope: &PackScope,
    run: Uuid,
) -> Result<usize, String> {
    atomic(conn, |conn| extras::billing(conn, scope, run))
}

/// Runs one module or overlay delta inside a savepoint so a failure leaves no
/// partial rows or ledger entries behind.
pub(super) fn atomic<F>(conn: &mut PgConnection, task: F) -> Result<usize, String>
where
    F: FnOnce(&mut PgConnection) -> Result<usize, String>,
{
    // Diesel owns the transaction state.  Calling SAVEPOINT directly only
    // works when a caller already opened a transaction; the CLI and the
    // settings endpoint pass a plain pooled connection.  `transaction` starts
    // the outer transaction and automatically uses a savepoint for nested
    // calls, while preserving the seed error for the operator report.
    #[derive(Debug)]
    struct AtomicError(String);

    impl From<diesel::result::Error> for AtomicError {
        fn from(error: diesel::result::Error) -> Self {
            Self(error.to_string())
        }
    }

    conn.transaction::<usize, AtomicError, _>(|conn| {
        task(conn).map_err(AtomicError)
    })
    .map_err(|error| error.0)
}

pub(super) fn record(
    conn: &mut PgConnection,
    run: Uuid,
    branch: Uuid,
    module: &str,
    table: &str,
    id: Uuid,
) -> Result<(), String> {
    super::store::record_object(conn, run, branch, module, table, id)
}
