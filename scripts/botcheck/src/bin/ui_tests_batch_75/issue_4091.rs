use crate::retail_model::{
    classify, stat_low_stock, stock_assessment, Branch, RetailModel, StockRow,
};
use crate::support::{suite, Checks};
use serde_json::{json, Value};

fn stock_row(
    sku: &str,
    product: &str,
    available: Option<Value>,
    min: Option<Value>,
    branch: &str,
) -> StockRow {
    StockRow::new(sku, product, available, min, branch)
}

fn num(value: i64) -> Option<Value> {
    Some(json!(value))
}

fn text_value(value: &str) -> Option<Value> {
    Some(json!(value))
}

fn check_classifier(checks: &mut Checks) {
    let cases: Vec<(Option<Value>, Option<Value>, &str, &str)> = vec![
        (None, None, "unknown", "null available"),
        (None, None, "unknown", "absent available"),
        (text_value(""), num(5), "unknown", "blank available"),
        (text_value("not a number"), num(5), "unknown", "invalid available"),
        (num(4), None, "unknown", "missing min"),
        (None, num(5), "unknown", "missing available"),
        (num(0), num(5), "low", "zero available against five"),
        (text_value("0"), text_value("5"), "low", "numeric strings count"),
        (num(5), num(5), "low", "equality with threshold is low"),
        (num(6), num(5), "ok", "above threshold is healthy"),
    ];
    for (available, min, expected, label) in cases {
        let row = stock_row("", "", available, min, "");
        checks.check(classify(&row) == expected, label);
    }
    let row = stock_row("", "", num(0), num(5), "");
    checks.check(classify(&row) == "low", "zero available against five is low");

    let unloaded = stock_assessment(&[], false);
    checks.check(unloaded.state == "unloaded", "no successful load yet");
    let empty = stock_assessment(&[], true);
    checks.check(empty.state == "empty", "successful empty list");
    let unmeasurable = stock_assessment(
        &[stock_row("", "", Some(Value::Null), num(5), "")],
        true,
    );
    checks.check(unmeasurable.state == "unmeasurable", "no row could be assessed");
    let healthy = stock_assessment(&[stock_row("", "", num(6), num(5), "")], true);
    checks.check(healthy.state == "healthy", "fully checked healthy set");
    let mixed = stock_assessment(
        &[
            stock_row("", "", num(6), num(5), ""),
            stock_row("", "", num(2), num(5), ""),
            stock_row("", "", Some(Value::Null), num(5), ""),
        ],
        true,
    );
    checks.check(mixed.state == "mixed", "healthy, low and unknown mix");
    checks.check(mixed.low == 1, "known low count kept");
    checks.check(mixed.unknown == 1, "unverified count kept");
    checks.check(mixed.ok == 1, "healthy count kept");
    let partial = stock_assessment(
        &[
            stock_row("", "", num(6), num(5), ""),
            stock_row("", "", text_value(""), num(5), ""),
        ],
        true,
    );
    checks.check(partial.state == "partial", "healthy rows plus unverified row");

    let unmeasured = [
        stock_row("A-1", "Widget", Some(Value::Null), num(5), "b1"),
    ];
    checks.check(
        stat_low_stock(&unmeasured, true) == "—",
        "nothing assessed must not read zero",
    );
    let mixed_stock = [
        stock_row("A-1", "Widget", num(2), num(5), "b1"),
        stock_row("A-2", "Widget", Some(Value::Null), num(5), "b1"),
    ];
    checks.check(
        stat_low_stock(&mixed_stock, true) == "1",
        "mixed set reports known low count",
    );
    checks.check(
        stat_low_stock(&[stock_row("A-1", "Widget", num(6), num(5), "b1")], true) == "0",
        "fully checked healthy set may read zero",
    );
    checks.check(stat_low_stock(&[], true) == "0", "successful empty list is real zero");
    checks.check(stat_low_stock(&[], false) == "—", "unloaded list is unavailable");
}

fn check_dashboard(checks: &mut Checks) {
    let mut model = RetailModel::new();
    model.ready(
        vec![stock_row(
            "A-1",
            "Widget",
            Some(Value::Null),
            num(5),
            "b1",
        )],
        "b1",
    );
    checks.check(model.dashboard.stat_low_stock == "—", "KPI must not claim zero");
    checks.check(
        !model.dashboard.alert_text.contains("All stock OK"),
        "alert must not give a green light",
    );
    checks.contains(
        &model.dashboard.alert_text,
        "No stock reading could be assessed",
        "unassessed set is reported",
    );
    checks.contains(
        &model.dashboard.alert_text,
        "Reading missing",
        "missing reading is named",
    );
    checks.check(model.dashboard.alert_links.len() == 1, "affected row is linked");
    if let Some(link) = model.dashboard.alert_links.first() {
        checks.check(link.sku == "A-1", "link targets SKU");
        checks.check(link.branch == "b1", "link keeps branch");
    } else {
        checks.check(false, "unmeasurable link exists");
    }
    checks.check(
        model.dashboard.alert_text.contains("Widget (A-1)")
            && model.dashboard.alert_text.contains("b1"),
        "exception includes SKU and branch",
    );
    model.ready(
        vec![stock_row("A-1", "Widget", num(6), num(5), "b1")],
        "b1",
    );
    checks.check(model.dashboard.stat_low_stock == "0", "corrected reading is measured");
    checks.contains(
        &model.dashboard.alert_text,
        "All stock OK",
        "corrected reading clears warning",
    );

    let mut failed = RetailModel::new();
    failed.state.branches = vec![Branch {
        id: "b1".to_string(),
        code: "B1".to_string(),
        name: "Downtown".to_string(),
    }];
    failed.state.current_branch = "b1".to_string();
    failed.state.branch_denied = false;
    failed.state.stock_loaded = false;
    failed.state.stock_error = true;
    failed.state.stock = Vec::new();
    failed.update();
    checks.check(
        !failed.dashboard.alert_text.contains("All stock OK"),
        "load failure is not a green light",
    );
    checks.contains(
        &failed.dashboard.alert_text,
        "Try again",
        "load failure keeps retry control",
    );

    let mut mixed = RetailModel::new();
    mixed.ready(
        vec![
            stock_row("B-2", "Gadget", num(9), num(1), "b1"),
            stock_row("A-1", "Widget", num(2), num(5), "b1"),
            stock_row("U-3", "Sprocket", Some(Value::Null), num(5), "b1"),
        ],
        "b1",
    );
    checks.check(mixed.dashboard.stat_low_stock == "1", "known low count stays visible");
    checks.contains(
        &mixed.dashboard.alert_text,
        "1 low · 1 unverified",
        "both counts are shown",
    );
    checks.check(
        !mixed.dashboard.alert_text.contains("All stock OK"),
        "mixed set cannot claim all healthy",
    );
    checks.check(mixed.dashboard.alert_links.len() == 2, "low and unverified links");
    if mixed.dashboard.alert_links.len() == 2 {
        checks.check(mixed.dashboard.alert_links[0].sku == "A-1", "low row linked first");
        checks.check(mixed.dashboard.alert_links[1].sku == "U-3", "unverified row linked");
    }
    checks.check(
        !mixed.dashboard.alert_text.contains("B-2"),
        "healthy row is not an exception",
    );

    let mut partial = RetailModel::new();
    partial.ready(
        vec![
            stock_row("B-2", "Gadget", num(9), num(1), "b1"),
            stock_row("U-3", "Sprocket", text_value("not a number"), num(5), "b1"),
        ],
        "b1",
    );
    checks.check(
        partial.dashboard.stat_low_stock == "—",
        "partial set cannot claim zero low stock",
    );
    checks.contains(
        &partial.dashboard.alert_text,
        "Stock readings to verify: 1",
        "unverified count is reported",
    );
    checks.check(
        !partial.dashboard.alert_text.contains("All stock OK"),
        "partial set is not a green light",
    );
    checks.check(partial.dashboard.alert_links.len() == 1, "only unverified row linked");
    if let Some(link) = partial.dashboard.alert_links.first() {
        checks.check(link.sku == "U-3", "link targets invalid row");
    }

    let mut healthy = RetailModel::new();
    healthy.ready(
        vec![
            stock_row("B-2", "Gadget", num(9), num(1), "b1"),
            stock_row("C-4", "Gizmo", num(2), num(1), "b1"),
        ],
        "b1",
    );
    checks.check(healthy.dashboard.stat_low_stock == "0", "fully checked reports zero");
    checks.contains(
        &healthy.dashboard.alert_text,
        "All stock OK",
        "fully checked keeps success state",
    );
    checks.check(healthy.dashboard.alert_links.is_empty(), "healthy set has no links");

    let mut empty = RetailModel::new();
    empty.ready(Vec::new(), "b1");
    checks.check(empty.dashboard.stat_low_stock == "0", "empty success is real zero");
    checks.contains(
        &empty.dashboard.alert_text,
        "No stock entries",
        "empty list explains itself",
    );
    checks.check(
        !empty.dashboard.alert_text.contains("All stock OK"),
        "empty list is not a green light",
    );

    let mut unloaded = RetailModel::new();
    unloaded.state.stock = Vec::new();
    unloaded.state.stock_loaded = false;
    unloaded.state.stock_error = false;
    unloaded.state.branch_denied = false;
    unloaded.update();
    checks.check(unloaded.dashboard.stat_low_stock == "—", "unloaded list has no KPI value");
    checks.check(
        !unloaded.dashboard.alert_text.contains("All stock OK"),
        "unloaded list cannot claim OK",
    );
    checks.contains(
        &unloaded.dashboard.alert_html,
        "gb-states-loading",
        "alert region stays loading",
    );

    let branch_stock = vec![
        stock_row("U-3", "Sprocket", Some(Value::Null), num(5), "b1"),
        stock_row("L-9", "Bracket", num(1), num(5), "b2"),
    ];
    let mut branches = RetailModel::new();
    branches.ready(branch_stock.clone(), "b1");
    checks.check(branches.dashboard.stat_low_stock == "—", "b1 has unverified row only");
    checks.check(
        !branches.dashboard.alert_text.contains("Bracket"),
        "other branch warning filtered out",
    );
    checks.check(
        !branches.dashboard.alert_text.contains("All stock OK"),
        "selected unverified branch is not healthy",
    );
    checks.contains(
        &branches.dashboard.alert_text,
        "Sprocket (U-3)",
        "selected branch row is linked",
    );
    branches.ready(branch_stock, "b2");
    checks.check(branches.dashboard.stat_low_stock == "1", "b2 reports real low count");
    checks.contains(
        &branches.dashboard.alert_text,
        "Bracket (L-9)",
        "selected branch warning is shown",
    );
    checks.check(
        !branches.dashboard.alert_text.contains("Sprocket"),
        "previous branch warning is gone",
    );
    checks.check(
        !branches.dashboard.alert_text.contains("All stock OK"),
        "real low row is not a green light",
    );
}

#[test]
fn retail_inventory_4091() {
    let mut checks = Checks::new();
    check_classifier(&mut checks);
    check_dashboard(&mut checks);
    let metrics = suite("retail/retail-metrics.js");
    checks.contains(&metrics, "function classify(", "metrics defines classify");
    checks.contains(&metrics, "function stockAssessment(", "metrics defines stockAssessment");
    let dashboard = suite("retail/retail-dashboard.js");
    checks.contains(&dashboard, "function stockAlerts(", "dashboard defines stockAlerts");
    checks.contains(&dashboard, "No stock reading could be assessed", "dashboard explains unmeasured");
    checks.finish("4091_retail_inventory");
}
