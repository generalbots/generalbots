//! Offline Rust botcheck regression for issue #4422.
//!
//! Executes the shipped POS modules (`pos.js`, `pos-checkout.js` and
//! `pos-recovery.js`) inside QuickJS against a minimal DOM and a deterministic
//! sandbox order store. No browser, server, database, Node, payment or fiscal
//! action is used. The three acceptance scenarios and the source contracts are
//! checked without a new JavaScript test entry.

use rquickjs::{Context, Runtime};
use std::fs;
use std::path::PathBuf;

const HARNESS_JS: &str = include_str!("../business/pos_receipt_recovery_support/harness.js");
const SCENARIOS_JS: &str = include_str!("../business/pos_receipt_recovery_support/scenarios.js");
const POS_JS: &str = include_str!("../../../../../botui/ui/suite/pos/pos.js");
const CHECKOUT_JS: &str = include_str!("../../../../../botui/ui/suite/pos/pos-checkout.js");
const RECOVERY_JS: &str = include_str!("../../../../../botui/ui/suite/pos/pos-recovery.js");
const MAX_JOBS: usize = 20_000;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn run_scenario(name: &str) {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let script = format!(
        "globalThis.__RESULT__ = '';\n\
         (async function () {{\n\
             try {{\n\
                 await globalThis.__scenarios[{name:?}]();\n\
                 globalThis.__RESULT__ = 'OK';\n\
             }} catch (error) {{\n\
                 globalThis.__RESULT__ = 'FAIL:' + (error && error.stack ? error.stack : String(error));\n\
             }}\n\
         }})();"
    );
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(HARNESS_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        ctx.eval::<(), _>(POS_JS)
            .map_err(|error| format!("load pos.js: {error}"))?;
        ctx.eval::<(), _>(CHECKOUT_JS)
            .map_err(|error| format!("load pos-checkout.js: {error}"))?;
        ctx.eval::<(), _>(RECOVERY_JS)
            .map_err(|error| format!("load pos-recovery.js: {error}"))?;
        ctx.eval::<(), _>(SCENARIOS_JS)
            .map_err(|error| format!("load scenarios: {error}"))?;
        ctx.eval::<(), _>(script.as_str())
            .map_err(|error| format!("run scenario {name}: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        panic!("{error}");
    }
    context
        .with(|ctx| ctx.drain_jobs())
        .unwrap_or_else(|error| panic!("scenario raised inside a Promise job: {error}"));
    let result = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read scenario result");
    assert_eq!(result, "OK", "scenario {name} failed: {result}");
}

#[test]
fn equal_total_carts_never_select_the_first_receipt() {
    run_scenario("equal_total_lost_response");
    run_scenario("ambiguous_and_legacy_total_only");
}

#[test]
fn identical_reference_replays_and_changed_purchase_conflicts() {
    run_scenario("replay_and_conflict");
}

#[test]
fn unavailable_confirmation_keeps_the_cart_recoverable() {
    run_scenario("unavailable_confirmation_recovers");
}

#[test]
fn late_results_cannot_clear_edited_sample_or_newer_cart() {
    run_scenario("late_results_cannot_clear_edited_or_sample_cart");
}

#[test]
fn server_replay_is_branch_scoped_exact_reference_and_compared_as_a_snapshot() {
    let handlers = read("botserver/crates/botpos/src/handlers.rs");
    contains(
        &handlers,
        "\"SELECT {ORDER_COLUMNS} FROM pos_orders WHERE branch_id = $1 AND client_reference = $2\"",
        "reference lookup filters branch and exact reference",
    );
    contains(
        &handlers,
        ".bind::<diesel::sql_types::Uuid, _>(branch)",
        "reference lookup binds the verified branch",
    );
    contains(
        &handlers,
        ".bind::<diesel::sql_types::Text, _>(reference)",
        "reference lookup binds the exact reference",
    );
    contains(
        &handlers,
        "if !order_snapshot_matches(&existing, items, tax, total, payment_method)?",
        "existing order is accepted only on full snapshot match",
    );
    contains(
        &handlers,
        "\"client_reference already used for a different order\"",
        "reused key conflict message",
    );
    contains(
        &handlers,
        "WHERE branch_id = $1 AND client_reference = $2",
        "order listing filters by branch and exact reference",
    );
    assert!(
        !handlers.contains("WHERE total ="),
        "no total-only order lookup in server handlers"
    );

    let snapshot = read("botserver/crates/botpos/src/order_snapshot.rs");
    for needle in [
        "pub(crate) fn order_snapshot_matches(",
        "let stored_total = stored_decimal(&existing.total, \"total\")?;",
        "let stored_tax = stored_decimal(&existing.tax, \"tax\")?;",
        "let requested_items = normalized_items(items)?;",
        "let stored_items = normalized_items(&existing.items)?;",
        "stored_total == total",
        "stored_tax == tax",
        "existing.payment_method == payment_method",
        "stored_items == requested_items",
        "if *existing_price != price {",
        "*quantity = quantity.checked_add(item.quantity)",
    ] {
        contains(&snapshot, needle, "server purchase snapshot comparison");
    }

    let checkout = read("botserver/crates/botpos/src/checkout.rs");
    contains(
        &checkout,
        "existing_order_with_snapshot(\n                tx,",
        "transaction recheck uses the snapshot helper",
    );
    contains(
        &checkout,
        "existing_order_with_snapshot(conn, branch, reference, items, tax, total, payment_method)",
        "pre-insert and post-error lookups share the same snapshot helper",
    );
    contains(
        &checkout,
        "let replay_total = requested_total.unwrap_or(subtotal + tax);",
        "a changed submitted total cannot replay the previous receipt",
    );
    assert_eq!(checkout.matches("replay_total,").count(), 3,
        "all three retry paths compare the same total");
    assert_eq!(
        checkout.matches("lookup_existing(").count(),
        3,
        "definition plus pre-insert and post-error calls use lookup_existing"
    );
    let storage = read("botserver/crates/botpos/src/storage.rs");
    contains(
        &storage,
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_client_ref\n         ON pos_orders (branch_id, client_reference)",
        "unique branch-scoped reference index",
    );
}

#[test]
fn client_recovery_uses_exact_reference_and_guards_late_results() {
    let pos = read("botui/ui/suite/pos/pos.js");
    for needle in [
        "const order = this.buildOrder();",
        "// Persist the immutable pending attempt and exact reference before the request leaves.",
        "this.state.pendingOrder = { order, at: Date.now() }; if (typeof this.persistCart === 'function') this.persistCart();",
        "const reference = pending.order.client_reference || this.state.checkoutReference || '';",
        "const url = '/api/pos/orders' + (reference ? '?client_reference=' + encodeURIComponent(reference) : '');",
        "const match = reference ? orders.find((o) => String(o.client_reference || '') === String(reference)) : null;",
    ] {
        contains(&pos, needle, "pos.js recovery contract");
    }
    let checkout = read("botui/ui/suite/pos/pos-checkout.js");
    for needle in [
        "if (error.code === 'pos-reference-conflict') this.state.checkoutReference = null;",
        "this.state.pendingOrder = { order, at: Date.now() };",
        "if (typeof this.persistCart === 'function') this.persistCart();",
        "await this.checkSaleStatus();",
    ] {
        contains(&checkout, needle, "pos-checkout.js pending/conflict contract");
    }
    let recovery = read("botui/ui/suite/pos/pos-recovery.js");
    for needle in [
        "var reference = pending.order.client_reference || this.state.checkoutReference || '';",
        "var sequence = ++statusSequence;",
        "var cartSnapshot = JSON.stringify(cloneCart(this.state.cart));",
        "if (sequence !== statusSequence) return;",
        "if (this.state.pendingOrder !== pending) return;",
        "if (JSON.stringify(cloneCart(this.state.cart)) !== cartSnapshot) {",
        "return String(order.client_reference || '') === String(reference);",
        "this.state.checkoutReference = null;",
    ] {
        contains(&recovery, needle, "pos-recovery.js exact-reference and late-result guards");
    }
    assert!(
        !recovery.contains("Math.abs(") && !recovery.contains(".total -"),
        "client recovery never compares totals"
    );
    assert!(
        !recovery.contains("sampleMode") && !recovery.contains("toggleSampleMode") && !recovery.contains("sample-1"),
        "POS uses the ordinary branch catalog instead of a local sample mode (#4633)"
    );
}

#[test]
fn pos_sale_branch_isolation_is_enforced_in_schema_catalog_and_writes() {
    let migration = read(
        "botserver/migrations/6.10.20-products-branch-sku-unique/up.sql",
    );
    for needle in [
        "DROP INDEX IF EXISTS idx_products_org_sku;",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_products_branch_sku",
        "ON products (branch_id, sku)",
        "WHERE sku IS NOT NULL;",
    ] {
        contains(&migration, needle, "branch-scoped products SKU migration");
    }
    assert!(
        !migration.contains("CREATE UNIQUE INDEX IF NOT EXISTS idx_products_org_sku"),
        "legacy org-wide SKU uniqueness must not be recreated"
    );
    let down = read(
        "botserver/migrations/6.10.20-products-branch-sku-unique/down.sql",
    );
    contains(&down, "DROP INDEX IF EXISTS idx_products_branch_sku;", "down drops branch index");
    contains(&down, "idx_products_org_sku", "down restores legacy index");

    let storage = read("botserver/crates/botpos/src/storage.rs");
    contains(
        &storage,
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_products_branch_sku\n         ON pos_products (branch_id, sku)",
        "register SKUs are unique per branch",
    );
    contains(
        &storage,
        "ALTER TABLE pos_products DROP CONSTRAINT IF EXISTS pos_products_sku_key",
        "legacy global register SKU constraint is removed",
    );

    let product_map = read("botserver/crates/botpos/src/product_map.rs");
    for needle in [
        "FROM pos_products WHERE branch_id = $1 ORDER BY name ASC",
        "FROM pos_products \\\n         WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        "FROM products \\\n         WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        "FROM products \\\n         WHERE branch_id = $1 AND sku = $2 FOR UPDATE",
        "FROM products WHERE branch_id = $1",
    ] {
        contains(&product_map, needle, "catalog and mapping lookup stays branch-scoped");
    }

    let validation = read("botserver/crates/botpos/src/validation.rs");
    for needle in [
        "lock_pos_product(tx, branch, item.product_id)?",
        "lock_product_by_id(tx, branch, product_id)?",
        "lock_products_by_sku(tx, branch, &pos.sku)?",
    ] {
        contains(&validation, needle, "checkout authority resolves inside the sale branch");
    }

    let checkout = read("botserver/crates/botpos/src/checkout.rs");
    for needle in [
        "UPDATE products SET stock_quantity = $3, updated_at = $4 \\\n                             WHERE id = $1 AND branch_id = $2",
        "UPDATE pos_products SET stock = $3 \\\n                             WHERE id = $1 AND branch_id = $2",
        "INSERT INTO inventory_movements",
    ] {
        contains(&checkout, needle, "stock updates and movements stay in the sale branch");
    }
    assert!(
        checkout.matches(".bind::<SqlUuid, _>(branch)").count() >= 5,
        "order, stock updates, movements and register mirrors bind the verified branch"
    );

    let catalog = read("botserver/crates/botpos/src/catalog.rs");
    contains(
        &catalog,
        "crate::product_map::load_products_for_branch(&mut conn, branch)",
        "register catalog loads only the verified branch's products",
    );
    contains(
        &catalog,
        "crate::product_map::find_product_by_id(&mut conn, branch, product_id)",
        "explicit mapping is resolved inside the verified branch",
    );
}

#[test]
fn pos_checkout_merges_alias_lines_and_rejects_duplicate_branch_sku() {
    let product_map = read("botserver/crates/botpos/src/product_map.rs");
    contains(
        &product_map,
        "pub(crate) fn find_pos_product_by_sku(",
        "register SKU lookup helper exists",
    );
    contains(
        &product_map,
        "FROM pos_products \\\n         WHERE branch_id = $1 AND sku = $2 LIMIT 1",
        "duplicate register SKU check stays inside the caller branch",
    );

    let catalog = read("botserver/crates/botpos/src/catalog.rs");
    contains(
        &catalog,
        "crate::product_map::find_pos_product_by_sku(&mut conn, branch, &req.sku)",
        "register creation checks duplicates only in its own branch",
    );
    contains(
        &catalog,
        "diesel::result::DatabaseErrorKind::UniqueViolation",
        "branch SKU race maps to a recoverable conflict",
    );
    contains(
        &catalog,
        "SKU {sku} already exists in this branch",
        "duplicate SKU conflict names the branch scope",
    );

    let validation = read("botserver/crates/botpos/src/validation.rs");
    for needle in [
        "enum AuthorityKey",
        "AuthorityKey::Managed(product.id)",
        "pub(crate) fn merge_loaded_lines(",
        "candidate.authority_key() == key && candidate.unit_price == line.unit_price",
        "candidate.quantity.checked_add(line.quantity)",
        "Item quantity is too large.",
    ] {
        contains(&validation, needle, "alias register rows merge onto one authoritative item");
    }
    let validation_tests = read("botserver/crates/botpos/src/validation_tests.rs");
    contains(
        &validation_tests,
        "fn finite_stock_is_checked_after_alias_lines_are_merged()",
        "offline test covers alias lines against combined stock",
    );
    contains(
        &validation_tests,
        "fn stale_price_is_rejected_without_changing_quantity()",
        "offline test covers stale price rejection",
    );
    contains(
        &validation_tests,
        "fn out_of_stock_and_unlimited_are_distinguished()",
        "offline test covers out-of-stock vs unlimited",
    );

    let checkout = read("botserver/crates/botpos/src/checkout.rs");
    contains(
        &checkout,
        "let loaded = merge_loaded_lines(loaded).map_err(TxError::Api)?;",
        "checkout validates merged lines inside the sale transaction",
    );
    assert_eq!(
        checkout.matches("UPDATE products SET stock_quantity").count(),
        1,
        "one authoritative stock update path per validated line"
    );
    assert_eq!(
        checkout.matches("INSERT INTO inventory_movements").count(),
        1,
        "one movement path per validated line"
    );

    let branch_scope = read("botserver/crates/botpos/src/branch_scope.rs");
    contains(
        &branch_scope,
        "branch_for_opaque_session(tenant::branch_from_request(headers, &mut conn))",
        "opaque sessions use the resolved active branch",
    );
    contains(
        &branch_scope,
        "StatusCode::FORBIDDEN",
        "an opaque session without an active branch fails closed",
    );
    assert!(
        !branch_scope.contains(
            "tenant::branch_from_request(headers, &mut conn).unwrap_or_else(Uuid::nil)"
        ),
        "opaque sessions must never fall into the global nil branch"
    );
}
