//! Regression contract for the Retail MVP fixture and the three supported flows.

use super::common::read_repo;

#[test]
fn issue_4772_retail_fixture_is_boot_seeded_and_branch_scoped() -> Result<(), String> {
    let fixture = read_repo("botserver/crates/botretail/src/fixtures.rs")?;
    for table in [
        "retail_branches",
        "retail_product_stock",
        "retail_product_prices",
        "retail_promotions",
        "retail_suppliers",
        "retail_stock_movements",
        "retail_reorders",
    ] {
        assert!(fixture.contains(table), "fixture owns {table}");
    }
    assert!(fixture.contains("SAMPLE_BRANCH_ID"));
    assert!(fixture.contains("if !sample_branch_exists(conn)?"));
    assert!(fixture.matches("ON CONFLICT DO NOTHING").count() >= 8);
    assert!(fixture.contains("BR-01") && fixture.contains("BR-02"));
    assert!(fixture.contains("SKU-MUG") && fixture.contains("min_stock"));
    assert!(fixture.contains("Summer Sale") && fixture.contains("Winter Clearance"));
    assert!(fixture.contains("Sample Supplier"));
    Ok(())
}

#[test]
fn issue_4772_retail_fixture_runs_during_sample_boot() -> Result<(), String> {
    let seed = read_repo("botserver/crates/botsampledata/src/db/seed.rs")?;
    assert!(seed.contains("(\"retail\", seed_retail)"));
    assert!(seed.contains("botretail::seed_sample_fixture(conn)"));

    let db = read_repo("botserver/crates/botretail/src/db.rs")?;
    assert!(db.contains("crate::seed_sample_fixture(&mut conn)"));
    Ok(())
}

#[test]
fn issue_4772_retail_ui_covers_stock_pricing_and_replenishment() -> Result<(), String> {
    let router = read_repo("botserver/crates/botretail/src/lib.rs")?;
    for route in [
        "/api/retail/branches",
        "/api/retail/promotions",
        "/api/retail/suppliers",
        "/api/retail/prices",
        "/api/retail/movements",
        "/api/retail/reorders",
        "/api/retail/stock",
        "/api/retail/top-products",
        "/api/retail/orders-summary",
    ] {
        assert!(router.contains(route), "router registers {route}");
    }

    let app = read_repo("botui/ui/suite/retail/retail-inventory.js")?;
    for endpoint in [
        "/api/retail/prices",
        "/api/retail/movements",
        "/api/retail/reorders",
    ] {
        assert!(app.contains(endpoint), "inventory UI calls {endpoint}");
    }
    assert!(app.contains("submitMovement"));
    assert!(app.contains("submitReorder"));

    let book = read_repo("botbook/src/07-user-interface/apps/retail.md")?;
    for phrase in [
        "View branch stock and low-stock status",
        "Manage pricing rules and promotions",
        "Track inventory movement, supplier and reorder",
        "retail_product_stock",
        "idempotent",
    ] {
        assert!(book.contains(phrase), "BotBook documents {phrase}");
    }
    Ok(())
}
