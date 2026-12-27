//! Offline regression tests for the retail schema DDL and sample fixture.

use super::*;

#[test]
fn schema_covers_every_retail_table_and_new_column() {
    let sql = STATEMENTS.join("\n");
    for needle in [
        "retail_branches",
        "retail_promotions",
        "retail_suppliers",
        "retail_product_stock",
        "retail_product_prices",
        "retail_stock_movements",
        "retail_reorders",
        "ALTER TABLE retail_promotions ADD COLUMN IF NOT EXISTS store_id UUID",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_retail_product_stock_scope",
        "CREATE INDEX IF NOT EXISTS idx_retail_stock_movements_branch_id",
        "CREATE INDEX IF NOT EXISTS idx_retail_reorders_branch_id",
    ] {
        assert!(sql.contains(needle), "schema SQL is missing {needle}");
    }
    assert!(STATEMENTS.iter().all(|statement| !statement.is_empty()));
}

#[test]
fn sample_branch_constant_matches_botsampledata() {
    assert_eq!(
        SAMPLE_BRANCH_ID,
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003)
    );
    assert!(!SAMPLE_BRANCH_ID.is_nil());
}
