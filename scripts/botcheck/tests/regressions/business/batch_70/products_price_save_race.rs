use super::products_compare_model::{money, ProductsApp};
use super::support::{suite, Checks};

fn late_success_under_another_product() {
    let mut checks = Checks::new();
    let mut app = ProductsApp::new([("A", 100.0), ("B", 100.0)]);
    app.open("A");
    app.draft("25");
    app.apply();
    app.apply();
    checks.check(
        app.request_pairs() == vec![("A".to_string(), 25.0)],
        "double apply emits one A write",
    );
    app.close();
    app.open("B");
    checks.check(app.item_name == "Product B", "B owns the review panel");
    app.draft("88");
    app.apply();
    let b_status = app.status_text.clone();
    checks.check(b_status.contains("Preview only"), "B preview is announced");
    checks.check(
        b_status.contains(&money(88.0, "BRL")),
        "B's preview is in B's currency",
    );
    checks.check(app.apply_text == "Confirm override", "B awaits confirmation");
    checks.check(app.focus == "override-value", "B draft holds focus");

    app.finish(0, 200);
    checks.check(app.card_price_f64("A") == 25.0, "A's card takes A's saved price");
    checks.check(
        app.price_text("A") == money(25.0, "USD"),
        "A's card keeps A's currency",
    );
    checks.check(app.card_price_f64("B") == 100.0, "B's base price is untouched");
    checks.check(
        app.price_text("B") == money(100.0, "BRL"),
        "B's card keeps B's price and currency",
    );
    checks.check(app.item_name == "Product B", "B stays selected");
    checks.check(
        app.override_value == "88",
        "B's unsaved draft is kept",
    );
    checks.check(app.focus == "override-value", "B keeps focus");
    checks.check(app.status_text == b_status, "B's confirmation is untouched");
    checks.check(app.status_tone == "warn", "B's preview tone is kept");
    checks.check(app.apply_text == "Confirm override", "B still awaits confirmation");
    checks.check(!app.apply_disabled, "B can still save");
    checks.check(app.refreshes == 0, "no grid swap over B's review");
    checks.check(app.requests.len() == 1, "only A wrote");

    app.apply();
    checks.check(
        app.request_pairs()
            == vec![("A".to_string(), 25.0), ("B".to_string(), 88.0)],
        "B's own save lands on B",
    );
    app.finish(1, 200);
    checks.check(app.card_price_f64("B") == 88.0, "B card takes B's saved price");
    checks.check(
        app.price_text("B") == money(88.0, "BRL"),
        "B card keeps BRL format",
    );
    checks.check(app.card_price_f64("A") == 25.0, "B save leaves A alone");
    checks.check(app.override_value.is_empty(), "B's draft clears after save");
    checks.check(app.status_tone == "success", "B save announces success");
    checks.check(app.refreshes == 1, "the owner's save refreshes the catalog once");
    checks.finish("4020_products_late_success");
}

fn late_failure_keeps_b_validation() {
    let mut checks = Checks::new();
    let mut app = ProductsApp::new([("A", 100.0), ("B", 100.0)]);
    app.open("A");
    app.draft("25");
    app.apply();
    app.apply();
    app.close();
    app.open("B");
    app.draft("-5");
    app.apply();
    checks.check(
        app.status_text == "Enter a valid override price.",
        "invalid B price is rejected",
    );
    checks.check(app.status_tone == "error", "validation tone is error");
    checks.check(app.focus == "override-value", "invalid field keeps focus");

    app.finish(0, 500);
    checks.check(app.card_price_f64("A") == 100.0, "a failed save leaves A's price");
    checks.check(app.card_price_f64("B") == 100.0, "B price is untouched");
    checks.check(
        app.price_text("B") == money(100.0, "BRL"),
        "B currency is untouched",
    );
    checks.check(app.override_value == "-5", "invalid draft stays");
    checks.check(app.focus == "override-value", "focus stays on B input");
    checks.check(
        app.status_text == "Enter a valid override price.",
        "late failure does not overwrite B validation",
    );
    checks.check(app.status_tone == "error", "B validation tone stays");
    checks.check(!app.apply_disabled, "B apply remains enabled");
    checks.check(app.refreshes == 0, "failed save refreshes nothing");
    checks.check(
        app.errors
            .iter()
            .any(|line| line.contains("price override failed")),
        "the failure is logged",
    );
    checks.finish("4020_products_late_failure");
}

fn closed_review_only_updates_catalog() {
    let mut checks = Checks::new();
    let mut app = ProductsApp::new([("A", 100.0), ("B", 100.0)]);
    app.open("A");
    app.draft("25");
    app.apply();
    app.apply();
    app.close();
    let focus = app.focus.clone();
    app.finish(0, 200);
    checks.check(app.card_price_f64("A") == 25.0, "closed review updates A card");
    checks.check(
        app.price_text("A") == money(25.0, "USD"),
        "closed review keeps A currency",
    );
    checks.check(app.status_text.is_empty(), "closed review has empty status");
    checks.check(app.status_tone.is_empty(), "closed review has no status tone");
    checks.check(app.focus == focus, "closing keeps its focus target");
    checks.check(app.refreshes == 0, "closed review does not refresh grid");
    checks.finish("4020_products_closed_review");
}

fn reopened_review_keeps_newer_draft() {
    let mut checks = Checks::new();
    let mut app = ProductsApp::new([("A", 100.0), ("B", 100.0)]);
    app.open("A");
    app.draft("30");
    app.apply();
    app.apply();
    app.close();
    app.open("A");
    checks.check(app.apply_disabled, "A's save still owns Apply");
    app.draft("35");
    app.change_date("2027-02-01");
    checks.check(app.apply_disabled, "A's save still owns Apply after edits");
    checks.check(app.status_text.is_empty(), "editing clears confirmation status");

    app.finish(0, 200);
    checks.check(app.card_price_f64("A") == 30.0, "the older save updates the card");
    checks.check(
        app.facts_text().contains(&money(30.0, "USD")),
        "the base price refreshes",
    );
    checks.check(app.override_value == "35", "the newer draft is kept");
    checks.check(app.date_value == "2027-02-01", "the newer date is kept");
    checks.check(app.status_text.is_empty(), "the older save does not announce");
    checks.check(app.status_tone != "success", "the older save is not success");
    checks.check(app.apply_text == "Apply override", "Apply resets after stale save");
    checks.check(!app.apply_disabled, "Apply re-enables for the newer draft");

    app.apply();
    checks.check(
        app.apply_text == "Confirm override",
        "the newer draft confirms itself",
    );
    app.apply();
    checks.check(
        app.request_pairs()
            == vec![("A".to_string(), 30.0), ("A".to_string(), 35.0)],
        "the newer draft sends its own write",
    );
    app.finish(1, 200);
    checks.check(app.card_price_f64("A") == 35.0, "newer save updates card");
    checks.check(app.override_value.is_empty(), "newer draft clears");
    checks.check(app.status_tone == "success", "newer save announces success");
    checks.check(app.refreshes == 1, "newer save refreshes once");
    checks.finish("4020_products_reopened");
}

#[test]
fn products_price_save_race_regressions() {
    late_success_under_another_product();
    late_failure_keeps_b_validation();
    closed_review_only_updates_catalog();
    reopened_review_keeps_newer_draft();

    let mut checks = Checks::new();
    let mut app = ProductsApp::new([("A", 25.0), ("B", 100.0)]);
    app.open("A");
    checks.check(
        app.facts_text().contains(&money(25.0, "USD")),
        "reloaded fixture facts use the catalog price",
    );
    checks.check(
        app.price_text("A") == money(25.0, "USD"),
        "reloaded A keeps USD",
    );
    checks.check(
        app.price_text("B") == money(100.0, "BRL"),
        "reloaded B keeps BRL",
    );
    app.close();
    checks.check(app.focus == "compare:A", "closing returns focus to the compare button");

    let code = suite("products/products-compare.js");
    checks.contains(&code, "const pendingSaves = new Set();", "pending save lock exists");
    checks.contains(&code, "const ownsEdit = () =>", "completion is bound to the reviewed edit");
    checks.contains(&code, "price override failed", "failure is logged");
    let markup = suite("products/products.html");
    checks.contains(&markup, "<aside id=\"products-compare\"", "compare aside markup exists");
    checks.finish("4020_products_price_save");
}
