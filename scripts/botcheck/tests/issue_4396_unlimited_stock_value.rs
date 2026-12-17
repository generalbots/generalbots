//! Offline Rust regression checks for #4396: unlimited products (`-1`) stay
//! out of low-stock alerts and finite inventory value.
//!
//! Unit prices are held in exact integer cents so the acceptance totals are
//! checked without floating-point rounding. The production readers are
//! SQL-filtered, so these checks pin the shipped query/handler source and then
//! run the three acceptance scenarios against a deterministic fixture using
//! the same finite-stock rule (zero is finite, `-1` is unlimited).

use std::fs;
use std::path::PathBuf;

const UNLIMITED: i32 = -1;

fn read(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let path = root.join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

fn slice_between<'a>(source: &'a str, start: &str, end: &str, label: &str) -> &'a str {
    let start_at = source
        .find(start)
        .unwrap_or_else(|| panic!("{label}: missing start marker `{start}`"));
    let rest = &source[start_at..];
    let end_at = rest
        .find(end)
        .unwrap_or_else(|| panic!("{label}: missing end marker `{end}`"));
    &rest[..end_at]
}

#[derive(Clone, Debug)]
struct Item {
    id: &'static str,
    name: &'static str,
    branch: &'static str,
    active: bool,
    currency: &'static str,
    price_cents: i64,
    stock_quantity: i32,
    low_stock_threshold: i32,
}

fn item(
    id: &'static str,
    name: &'static str,
    branch: &'static str,
    price_cents: i64,
    stock_quantity: i32,
    low_stock_threshold: i32,
) -> Item {
    Item {
        id,
        name,
        branch,
        active: true,
        currency: "USD",
        price_cents,
        stock_quantity,
        low_stock_threshold,
    }
}

fn finite_stock(stock_quantity: i32) -> bool {
    stock_quantity >= 0
}

fn low_stock(stock_quantity: i32, low_stock_threshold: i32) -> bool {
    finite_stock(stock_quantity) && stock_quantity <= low_stock_threshold
}

fn active_branch_items<'a>(items: &'a [Item], branch: &str) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|item| item.active && item.branch == branch)
        .collect()
}

/// Mirrors `get_product_stats`'s branch-scoped, active-only `low_stock_count`.
fn active_shortage_count(items: &[Item], branch: &str) -> usize {
    active_branch_items(items, branch)
        .into_iter()
        .filter(|item| low_stock(item.stock_quantity, item.low_stock_threshold))
        .count()
}

/// Mirrors `GET /api/products/low-stock` (branch + active + low_stock, ordered
/// by stock quantity ascending).
fn low_stock_reader(items: &[Item], branch: &str) -> Vec<&'static str> {
    let mut rows: Vec<&Item> = active_branch_items(items, branch)
        .into_iter()
        .filter(|item| low_stock(item.stock_quantity, item.low_stock_threshold))
        .collect();
    rows.sort_by_key(|item| item.stock_quantity);
    rows.into_iter().map(|item| item.id).collect()
}

/// Mirrors `GET /api/products/items?low_stock=true` (same filter, ordered by
/// name ascending).
fn low_stock_filtered_catalog(items: &[Item], branch: &str) -> Vec<&'static str> {
    let mut rows: Vec<&Item> = active_branch_items(items, branch)
        .into_iter()
        .filter(|item| low_stock(item.stock_quantity, item.low_stock_threshold))
        .collect();
    rows.sort_by_key(|item| item.name);
    rows.into_iter().map(|item| item.id).collect()
}

/// Ordinary catalog reads keep unlimited rows: the only stock filter is the
/// explicit `low_stock=true` request.
fn regular_catalog(items: &[Item], branch: &str) -> Vec<&'static str> {
    let mut rows: Vec<&Item> = items
        .iter()
        .filter(|item| item.branch == branch)
        .collect();
    rows.sort_by_key(|item| item.name);
    rows.into_iter().map(|item| item.id).collect()
}

/// Mirrors the exact `BigDecimal` fold over the finite-stock lines selected
/// for `get_product_stats`. Returns exact cents.
fn finite_stock_value_cents(items: &[Item], branch: &str) -> i128 {
    active_branch_items(items, branch)
        .into_iter()
        .filter(|item| finite_stock(item.stock_quantity))
        .map(|item| i128::from(item.price_cents) * i128::from(item.stock_quantity))
        .sum()
}

fn mixed_fixture() -> Vec<Item> {
    vec![
        item("A", "A Unlimited License", "branch-a", 10_000, UNLIMITED, 2),
        item("B", "B Physical Widget", "branch-a", 1_500, 2, 2),
        item("C", "C Empty Widget", "branch-a", 2_000, 0, 2),
    ]
}

#[test]
fn shared_finite_stock_rule_excludes_unlimited_and_keeps_zero() {
    let lib = read("botserver/crates/botproducts/src/lib.rs");
    let helpers = slice_between(
        &lib,
        "/// The negative sentinel is unlimited. Zero is a finite stock quantity.",
        "mod get_bot_context;",
        "finite stock helpers",
    );
    contains(
        helpers,
        "fn finite_stock() -> diesel::dsl::Ge<products::stock_quantity, i32> {",
        "finite stock query type",
    );
    contains(helpers, "products::stock_quantity.ge(0)", "finite stock sentinel boundary");
    contains(
        helpers,
        "fn low_stock() -> diesel::dsl::And<\n    diesel::dsl::Ge<products::stock_quantity, i32>,\n    diesel::dsl::Le<products::stock_quantity, products::low_stock_threshold>,\n> {",
        "low stock query type",
    );
    contains(
        helpers,
        "finite_stock().and(products::stock_quantity.le(products::low_stock_threshold))",
        "low stock shares finite rule and keeps inclusive threshold",
    );
    absent(helpers, "stock_quantity.gt(0)", "zero quantity stays finite");
    absent(helpers, "stock_quantity.ne(-1)", "the sentinel rule is a single shared definition");

    let lists = read("botserver/crates/botproducts/src/list_price_lists.rs");
    let stats = slice_between(
        &lists,
        "pub async fn get_product_stats(",
        "pub async fn list_low_stock(",
        "stats handler",
    );
    contains(
        stats,
        "let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;",
        "stats require a verified branch",
    );
    let low_count = slice_between(
        stats,
        "let low_stock_count: i64",
        "let categories_count: i64",
        "stats shortage count",
    );
    contains(low_count, ".filter(products::branch_id.eq(branch_id))", "shortage count is branch scoped");
    contains(low_count, ".filter(products::is_active.eq(true))", "shortage count is active only");
    contains(low_count, ".filter(low_stock())", "shortage count uses shared low stock");
    let finite_lines = slice_between(
        stats,
        "let finite_lines: Vec<(BigDecimal, i32)>",
        "let stock_total =",
        "stats finite lines",
    );
    contains(finite_lines, ".filter(products::branch_id.eq(branch_id))", "valuation is branch scoped");
    contains(finite_lines, ".filter(products::is_active.eq(true))", "valuation is active only");
    contains(finite_lines, ".filter(finite_stock())", "valuation excludes unlimited lines before multiplying");
    contains(
        finite_lines,
        ".select((products::price, products::stock_quantity))",
        "valuation keeps price and quantity basis",
    );
    contains(
        stats,
        "fold(BigDecimal::from(0), |total, (price, quantity)| {\n            total + price * BigDecimal::from(quantity)\n        });",
        "valuation uses exact decimal arithmetic through aggregation",
    );
    contains(
        stats,
        "let total_stock_value = bd_to_f64(&stock_total);",
        "stats expose the existing numeric response field",
    );

    let low_reader = slice_between(
        &lists,
        "pub async fn list_low_stock(",
        "/// Authenticated products API",
        "low stock reader",
    );
    contains(
        low_reader,
        "let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;",
        "low stock list requires a verified branch",
    );
    contains(low_reader, ".filter(products::branch_id.eq(branch_id))", "low stock list is branch scoped");
    contains(low_reader, ".filter(products::is_active.eq(true))", "low stock list is active only");
    contains(low_reader, ".filter(low_stock())", "low stock list uses shared low stock");
    contains(
        low_reader,
        ".order(products::stock_quantity.asc())",
        "low stock list keeps stock ordering",
    );

    let create = read("botserver/crates/botproducts/src/create_product.rs");
    let list = slice_between(
        &create,
        "pub async fn list_products(",
        "pub async fn get_product(",
        "catalog reader",
    );
    contains(
        list,
        "if let Some(true) = query.low_stock {\n        q = q.filter(low_stock());\n    }",
        "low_stock=true filter uses shared low stock only when requested",
    );
    let status_at = list
        .find("if let Some(is_active) = query.is_active {")
        .unwrap_or_else(|| panic!("catalog reader: missing status filter"));
    let low_at = list
        .find("if let Some(true) = query.low_stock {")
        .unwrap_or_else(|| panic!("catalog reader: missing low stock filter"));
    assert!(status_at < low_at, "caller status filter is preserved alongside low stock filter");
    absent(list, "q = q.filter(finite_stock());", "ordinary catalog reads keep unlimited rows");
    assert_eq!(
        list.matches("low_stock()").count(),
        1,
        "ordinary catalog only applies low_stock() inside the explicit low_stock=true branch"
    );
}

#[test]
fn detail_and_catalog_keep_displaying_unlimited_without_rewriting_quantities() {
    let detail = read("botserver/crates/botproducts/src/handle_product_detail_view.rs");
    contains(
        &detail,
        "let stock_str = if product.stock_quantity == -1 {\n        \"Unlimited\".to_string()\n    } else {\n        product.stock_quantity.to_string()\n    };",
        "detail view displays Unlimited for the sentinel",
    );
    contains(
        &detail,
        "name=\\\"stock_quantity\\\" class=\\\"form-input\\\" value=\\\"{stock}\\\" required min=\\\"-1\\\" step=\\\"1\\\"",
        "edit form accepts the -1 unlimited value",
    );
    contains(
        &detail,
        "stock = product.stock_quantity.to_string(),",
        "edit form preserves the stored quantity",
    );
    let items = read("botserver/crates/botproducts/src/handle_products_items.rs");
    contains(
        &items,
        "let stock_str = if stock == -1 { \"Unlimited\".to_string() } else { stock.to_string() };",
        "products items view displays Unlimited for the sentinel",
    );
    let seed = read("botserver/crates/botproducts/src/seed.rs");
    contains(&seed, "stock_quantity: -1,", "seeded unlimited example remains -1");
}

#[test]
fn mixed_catalog_excludes_unlimited_from_shortage_readers_and_value() {
    let items = mixed_fixture();
    assert!(
        items.iter().all(|item| item.currency == "USD"),
        "fixture keeps all active items in one currency"
    );

    assert_eq!(active_shortage_count(&items, "branch-a"), 2);
    assert_eq!(low_stock_reader(&items, "branch-a"), vec!["C", "B"]);
    assert_eq!(low_stock_filtered_catalog(&items, "branch-a"), vec!["B", "C"]);
    assert_eq!(finite_stock_value_cents(&items, "branch-a"), 3_000);
    assert_eq!(finite_stock_value_cents(&items, "branch-a") as f64 / 100.0, 30.0);
    assert_eq!(regular_catalog(&items, "branch-a"), vec!["A", "B", "C"]);
}

#[test]
fn raising_b_to_three_leaves_only_c_low_and_keeps_a_in_catalog() {
    let mut items = mixed_fixture();
    let b = items
        .iter_mut()
        .find(|item| item.id == "B")
        .expect("fixture has B");
    b.stock_quantity = 3;

    assert_eq!(active_shortage_count(&items, "branch-a"), 1);
    assert_eq!(low_stock_reader(&items, "branch-a"), vec!["C"]);
    assert_eq!(low_stock_filtered_catalog(&items, "branch-a"), vec!["C"]);
    assert_eq!(finite_stock_value_cents(&items, "branch-a"), 4_500);
    assert_eq!(finite_stock_value_cents(&items, "branch-a") as f64 / 100.0, 45.0);
    assert_eq!(regular_catalog(&items, "branch-a"), vec!["A", "B", "C"]);

    let a = items
        .iter()
        .find(|item| item.id == "A")
        .expect("fixture has A");
    assert_eq!(a.stock_quantity, UNLIMITED);
    assert_eq!(a.low_stock_threshold, 2);
}

#[test]
fn all_unlimited_branch_reports_zero_and_other_branch_cannot_change_it() {
    let mut items = vec![
        item("U1", "U1 License", "branch-a", 10_000, UNLIMITED, 2),
        item("U2", "U2 Seat", "branch-a", 5_000, UNLIMITED, 10),
    ];

    assert_eq!(active_shortage_count(&items, "branch-a"), 0);
    assert!(low_stock_reader(&items, "branch-a").is_empty());
    assert!(low_stock_filtered_catalog(&items, "branch-a").is_empty());
    assert_eq!(finite_stock_value_cents(&items, "branch-a"), 0);
    assert_eq!(regular_catalog(&items, "branch-a"), vec!["U1", "U2"]);

    // A different branch's finite and unlimited rows cannot affect branch A.
    items.push(item("D", "D Widget", "branch-b", 9_900, 1, 5));
    items.push(item("E", "E License", "branch-b", 7_000, UNLIMITED, 5));

    assert_eq!(active_shortage_count(&items, "branch-a"), 0);
    assert!(low_stock_reader(&items, "branch-a").is_empty());
    assert!(low_stock_filtered_catalog(&items, "branch-a").is_empty());
    assert_eq!(finite_stock_value_cents(&items, "branch-a"), 0);
    assert_eq!(regular_catalog(&items, "branch-a"), vec!["U1", "U2"]);

    assert_eq!(active_shortage_count(&items, "branch-b"), 1);
    assert_eq!(low_stock_reader(&items, "branch-b"), vec!["D"]);
    assert_eq!(finite_stock_value_cents(&items, "branch-b"), 9_900);
}
