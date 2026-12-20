//! Offline Rust regression checks for #4395: products stock adjustments and
//! movement history commit together under concurrent adjustments.
//!
//! These read the shipped source files only; no server, database, browser,
//! Node or Python process is started.

use std::fs;
use std::path::PathBuf;

fn read(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let path = root.join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle}");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "unexpected {label}: {needle}");
}

fn slice_between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let start_at = source
        .find(start)
        .unwrap_or_else(|| panic!("missing start marker: {start}"));
    let rest = &source[start_at..];
    let end_at = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing end marker: {end}"));
    &rest[..end_at]
}

#[test]
fn stock_adjustment_locks_and_commits_stock_with_its_movement() {
    let routes = read("botserver/crates/botproducts/src/list_price_lists.rs");
    contains(
        &routes,
        ".route(\"/api/products/items/:id/stock\", put(adjust_stock))",
        "stock route registered as PUT",
    );

    let source = read("botserver/crates/botproducts/src/adjust_stock.rs");
    let handler = slice_between(&source, "pub async fn adjust_stock(", "pub async fn create_service(");

    contains(
        &handler,
        ".transaction::<Option<Product>, AdjustStockTxError, _>(|tx| {",
        "stock update and movement share one transaction",
    );
    contains(
        &handler,
        ".filter(products::id.eq(id))\n                .filter(products::branch_id.eq(branch_id))\n                .for_update()\n                .first(tx)",
        "product row is locked by id and verified branch",
    );
    contains(
        &handler,
        "let new_quantity = next_stock_quantity(product.stock_quantity, &movement_type, quantity)",
        "quantity computed from the locked row",
    );

    let update_at = handler
        .find("let updated: Product = diesel::update(")
        .unwrap_or_else(|| panic!("missing stock update"));
    let insert_at = handler
        .find("diesel::insert_into(inventory_movements::table)")
        .unwrap_or_else(|| panic!("missing movement insert"));
    let commit_at = handler
        .find("Ok(Some(updated))")
        .unwrap_or_else(|| panic!("missing transaction commit"));
    assert!(update_at < insert_at && insert_at < commit_at, "update and movement insert are inside the transaction");
    contains(
        &handler[insert_at..],
        ".values(&movement)\n                .execute(tx)?;",
        "movement insert uses the transaction connection",
    );
    contains(
        &handler,
        "reference_type,\n                reference_id,\n                notes,",
        "movement keeps the existing reference and notes",
    );
    absent(&handler, ".execute(&mut conn)", "no stock write outside the transaction");
    absent(&handler, ".first(&mut conn)", "no read outside the locked transaction");

    let context = read("botserver/crates/botproducts/src/get_bot_context.rs");
    contains(
        &context,
        "pub(crate) fn org_for_branch_conn(conn: &mut diesel::PgConnection, branch_id: Uuid) -> Uuid",
        "org context helper on a caller connection",
    );
    contains(
        &context,
        "pub(crate) fn bot_for_branch_conn(conn: &mut diesel::PgConnection, branch_id: Uuid) -> Uuid",
        "bot context helper on a caller connection",
    );
    contains(
        &handler,
        "org_id: org_for_branch_conn(tx, branch_id),",
        "movement org resolved once inside the transaction",
    );
    contains(
        &handler,
        "bot_id: bot_for_branch_conn(tx, branch_id),",
        "movement bot resolved once inside the transaction",
    );
    absent(
        &handler,
        "org_for_branch(&state.pool",
        "org context not resolved on a separate pool connection",
    );
    absent(
        &handler,
        "bot_for_branch(&state.pool",
        "bot context not resolved on a separate pool connection",
    );
}

#[test]
fn stock_adjustment_rejects_unknown_negative_and_overflowing_changes() {
    let source = read("botserver/crates/botproducts/src/adjust_stock.rs");
    let handler = slice_between(&source, "pub async fn adjust_stock(", "pub async fn create_service(");
    let policy = &source[..source.find("pub async fn adjust_stock(").unwrap_or(0)];

    contains(
        policy,
        "\"in\" | \"purchase\" | \"return\" | \"adjustment_add\" => Some(StockMovementKind::Add)",
        "supported additions include valid returns",
    );
    contains(
        policy,
        "\"out\" | \"sale\" | \"adjustment_remove\" | \"damage\" => Some(StockMovementKind::Subtract)",
        "supported removals are explicit",
    );
    contains(
        policy,
        "\"set\" => Some(StockMovementKind::Set),",
        "absolute set is explicit",
    );
    contains(policy, "_ => None,", "unknown movement kinds are rejected");
    contains(
        policy,
        "stock_movement_kind(movement_type).ok_or(\"error-product-invalid-movement\")?",
        "next quantity rejects unknown kinds",
    );
    contains(
        policy,
        "StockMovementKind::Add | StockMovementKind::Subtract if quantity < 0 =>",
        "negative deltas are rejected instead of reversing direction",
    );
    contains(
        policy,
        "StockMovementKind::Set if quantity < -1 => Err(\"error-product-invalid-stock\")",
        "absolute stock follows the -1 unlimited policy",
    );
    contains(policy, "StockMovementKind::Set => Ok(quantity),", "set stores a finite absolute count including zero");
    contains(policy, ".checked_add(quantity)", "addition uses checked arithmetic");
    contains(policy, ".checked_sub(quantity)", "subtraction uses checked arithmetic");
    contains(policy, "if current < 0 {\n                Ok(current)", "unlimited sentinel survives delta movements");
    contains(policy, "if next < 0 {\n                    Err(\"error-product-invalid-result\")", "finite subtraction never becomes negative");
    absent(policy, "_ => current + quantity", "unknown kinds do not fall through as additions");

    contains(
        handler,
        "let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;",
        "verified branch resolved before validation",
    );
    let auth_at = handler
        .find("verified_branch(&headers, &state.pool)")
        .unwrap_or_else(|| panic!("missing auth scope"));
    let validate_at = handler
        .find("stock_movement_kind(&movement_type)")
        .unwrap_or_else(|| panic!("missing movement validation"));
    let pool_at = handler
        .find(".pool\n        .get()")
        .unwrap_or_else(|| panic!("missing pool acquire"));
    assert!(auth_at < validate_at && validate_at < pool_at, "validation runs after auth and before any mutation");
    contains(
        handler,
        "\"error-product-invalid-movement\",",
        "unknown movement returns a typed localized error",
    );
    contains(
        handler,
        "api_error_field(&locale, StatusCode::BAD_REQUEST, code, \"quantity\")",
        "quantity errors are typed and field-scoped",
    );
    contains(
        &handler[..handler.find(".pool\n        .get()").unwrap_or(0)],
        "validate_adjustment_quantity(kind, quantity)",
        "quantity validated before acquiring the connection",
    );
}

#[test]
fn stock_adjustment_errors_are_localized_in_all_ten_catalogs() {
    let keys = [
        "error-product-invalid-movement = ",
        "error-product-invalid-quantity = ",
        "error-product-invalid-result = ",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/errors.ftl"));
        for key in keys {
            assert!(
                catalog.lines().any(|line| line.starts_with(key) && line.len() > key.len()),
                "{locale} catalog has non-empty {key}"
            );
        }
    }
}
