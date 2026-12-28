//! Regression contract for the Products MVP fixture and sample boot wiring.

use super::common::read_repo;

#[test]
fn issue_4769_fixture_covers_catalog_and_price_lists() -> Result<(), String> {
    let fixture = read_repo("botserver/crates/botproducts/src/fixtures.rs")?;
    for phrase in [
        "categories",
        "products",
        "services",
        "price_lists",
        "price_list_items",
        "scoped_sample_catalog",
        "seed_sample_catalog",
        "on_conflict_do_nothing",
    ] {
        assert!(fixture.contains(phrase), "fixture contains {phrase}");
    }
    Ok(())
}

#[test]
fn issue_4769_fixture_runs_during_sample_boot() -> Result<(), String> {
    let seed = read_repo("botserver/crates/botsampledata/src/seed_all_apps/count.rs")?;
    assert!(seed.contains("botproducts::fixtures::seed_sample_catalog"));
    let routes = read_repo("botserver/crates/botproducts/src/list_price_lists.rs")?;
    for route in [
        ".route(\"/api/products/items\"",
        ".route(\"/api/products/services\"",
        ".route(\"/api/products/categories\"",
        ".route(\"/api/products/price-lists\"",
        "/api/products/low-stock",
    ] {
        assert!(routes.contains(route), "Products router contains {route}");
    }
    let book = read_repo("botbook/src/07-user-interface/apps/products.md")?;
    for phrase in [
        "deterministic catalog fixture",
        "price_lists",
        "price_list_items",
        "/api/products/items",
        "/api/products/services",
        "/api/products/price-lists",
    ] {
        assert!(book.contains(phrase), "Products BotBook contains {phrase}");
    }
    Ok(())
}
