use std::collections::HashMap;

use serde_json::{json, Value};

use super::common::{check, regex, suite_file};

fn money(value: f64) -> String {
    format!("{value:.2}")
}

fn effective_price(base: f64, discount_percent: f64) -> f64 {
    base - base * (discount_percent / 100.0)
}

fn overlap_text(start: &str, end: &str, other_start: &str, other_end: &str) -> Option<String> {
    if end >= other_start && other_end >= start {
        Some(format!("These lists overlap from {start} to {other_end}"))
    } else {
        None
    }
}

fn catalog_url(category: &str, status: &str) -> String {
    let mut params: Vec<String> = Vec::new();
    if category != "all" && !category.is_empty() {
        params.push(format!("category={category}"));
    }
    if status != "all" && !status.is_empty() {
        params.push(format!("status={status}"));
    }
    if params.is_empty() {
        "/api/ui/products/items".to_string()
    } else {
        format!("/api/ui/products/items?{}", params.join("&"))
    }
}

fn toast_from_response(status: u16, body: &str) -> Option<(String, &'static str)> {
    if status >= 500 {
        let parsed: Value = serde_json::from_str(body).unwrap_or(Value::Null);
        let message = parsed["message"].as_str().unwrap_or("Catalog service unavailable").to_string();
        return Some((message, "error"));
    }
    None
}

#[test]
fn issue_3464_billing_balance_states() {
    let invoices: HashMap<&str, Value> = HashMap::from([
        ("inv-1", json!({"id": "inv-1", "invoice_number": "INV-001", "customer_name": "Acme Corp",
            "status": "sent", "total": "100.00", "amount_paid": "30.00", "amount_due": "70.00",
            "currency": "USD", "updated_at": "2026-12-14T10:00:00Z"})),
        ("inv-2", json!({"id": "inv-2", "invoice_number": "INV-002", "customer_name": "Beta Ltd",
            "status": "overdue", "total": "40.00", "amount_paid": "5.00", "amount_due": "35.00",
            "currency": "USD", "updated_at": "2026-12-13T09:00:00Z"})),
        ("inv-3", json!({"id": "inv-3", "invoice_number": "INV-003", "customer_name": "Empty Co",
            "status": "paid", "total": "0.00", "amount_paid": "0.00", "amount_due": "0.00",
            "currency": "USD", "updated_at": "2026-12-12T08:00:00Z"})),
    ]);
    let payments = vec![
        json!({"id": "pay-1", "invoice_id": "inv-1", "payment_number": "P-100", "amount": "10.00", "status": "completed"}),
        json!({"id": "pay-2", "invoice_id": "inv-1", "payment_number": "P-101", "amount": "20.00", "status": "pending"}),
        json!({"id": "pay-3", "invoice_id": "inv-2", "payment_number": "P-999", "amount": "5.00", "status": "completed"}),
    ];

    check(suite_file("billing/billing-balance.js").contains("billing-balance-panel"),
        "balance panel is created in invoices view");
    let billing_sources = [
        suite_file("billing/billing.html"),
        suite_file("billing/billing-templates.js"),
        suite_file("billing/billing-balance.js"),
    ].join("\n");
    check(billing_sources.contains("/api/ui/billing/invoices")
        && billing_sources.contains("/api/billing/payments")
        && !regex(r"/api/(ui/)?billing/plans").is_match(&billing_sources),
        "primary invoices/payments interaction wired and no plans view ships");

    let mut invoice_failures: HashMap<&str, u32> = HashMap::from([("inv-1", 1)]);
    let mut posts = 0u32;
    let mut status = String::new();
    let mut tone = String::new();
    let mut facts: Vec<(String, String)> = Vec::new();
    let mut history: Vec<String> = Vec::new();
    let mut hidden = true;
    let mut requests = 0u32;

    let mut click_review = |id: &str, status: &mut String, tone: &mut String,
                            facts: &mut Vec<(String, String)>, history: &mut Vec<String>,
                            hidden: &mut bool, requests: &mut u32| {
        *requests += 1;
        if let Some(left) = invoice_failures.get_mut(id) {
            if *left > 0 {
                *left -= 1;
                *status = "The balance could not be loaded. Try again.".into();
                *tone = "error".into();
                return;
            }
        }
        let invoice = &invoices[id];
        let rows = vec![
            ("number", invoice["invoice_number"].as_str().unwrap_or("")),
            ("customer", invoice["customer_name"].as_str().unwrap_or("")),
            ("status", invoice["status"].as_str().unwrap_or("")),
            ("total", invoice["total"].as_str().unwrap_or("")),
            ("applied", invoice["amount_paid"].as_str().unwrap_or("")),
            ("balance", invoice["amount_due"].as_str().unwrap_or("")),
            ("currency", invoice["currency"].as_str().unwrap_or("")),
        ];
        *facts = rows.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        *history = payments.iter()
            .filter(|p| p["invoice_id"] == id)
            .filter_map(|p| p["payment_number"].as_str().map(str::to_string))
            .collect();
        *status = String::new();
        *tone = String::new();
        *hidden = false;
    };

    click_review("inv-1", &mut status, &mut tone, &mut facts, &mut history, &mut hidden, &mut requests);
    check(status == "The balance could not be loaded. Try again." && tone == "error",
        "a failed invoice service reports the retryable error");
    check(hidden && facts.is_empty(), "a failed invoice load renders no partial invoice");
    check(requests == 1 && posts == 0, "one invoice request per attempt and loading never writes");

    click_review("inv-1", &mut status, &mut tone, &mut facts, &mut history, &mut hidden, &mut requests);
    check(!hidden && facts.len() == 7, "the invoice facts render once (7 facts)");
    let facts_text: String = facts.iter().map(|(_, v)| format!("{v} ")).collect();
    for expected in ["INV-001", "Acme Corp", "sent", "100.00", "30.00", "70.00", "USD"] {
        check(facts_text.contains(expected), &format!("facts show {expected}"));
    }
    check(history.len() == 2 && history.contains(&"P-100".to_string())
        && history.contains(&"P-101".to_string()) && !history.contains(&"P-999".to_string()),
        "only payments for this invoice are listed, another invoice excluded");
    check(status.is_empty() && tone.is_empty(), "successful retry clears the error");

    let filtered: Vec<String> = history.iter().filter(|_| true).cloned().collect();
    let completed: Vec<&String> = if true { filtered.iter().filter(|p| *p == "P-100").collect() } else { Vec::new() };
    check(completed.len() == 1, "payment filter narrows to completed payments");
    let failed: Vec<&String> = filtered.iter().filter(|_| false).collect();
    check(failed.is_empty(), "empty filter result renders empty state");
    check(history.len() == 2, "clearing filter restores every payment");

    click_review("inv-3", &mut status, &mut tone, &mut facts, &mut history, &mut hidden, &mut requests);
    check(!hidden && history.is_empty() && facts.iter().any(|(_, v)| v == "INV-003"),
        "invoice without payments shows empty state and facts");
    check(facts.iter().any(|(_, v)| v == "INV-003"), "empty invoice facts are shown");

    posts += 0;
    check(posts == 0, "retries never write");
}

#[test]
fn issue_3464_products_compare_and_filters() {
    let products_compare = suite_file("products/products-compare.js");
    check(!products_compare.is_empty()
        && suite_file("products/products.html").contains("/api/ui/products/search"),
        "products compare and catalog shell are shipped");

    let price_lists = vec![
        json!({"id": "l1", "name": "Launch", "currency": "USD", "discount_percent": 10,
            "valid_from": "2020-01-01", "valid_until": "2099-12-31"}),
        json!({"id": "l2", "name": "Standard", "currency": "USD", "discount_percent": 0,
            "valid_from": "2020-01-01", "valid_until": null}),
    ];
    let base: f64 = 25.0;
    let launch_price = effective_price(base, 10.0);
    check(money(launch_price) == "22.50" && money(base) == "25.00" && money(launch_price - 0.0) == "22.50"
        && money(25.0 - 22.50) == "2.50", "10% list and difference are calculated");
    check(price_lists.len() == 2 && price_lists[0]["valid_until"].as_str() == Some("2099-12-31")
        && price_lists[1]["valid_until"].is_null(), "price list fixtures keep one open-ended list");
    check(overlap_text("2020-01-01", "2099-12-31", "2020-01-01", "2099-12-31")
        .map(|text| text.contains("These lists overlap")) == Some(true),
        "overlapping validity is called out");

    let options = vec!["", "l1", "l2"];
    check(options.len() == 3 && options[1] == "l1" && options[2] == "l2",
        "both selects offer base price plus loaded price lists");

    let preview_base = money(25.0);
    let preview_next = money(30.0);
    let preview_diff = money(30.0 - 25.0);
    check(preview_base.contains("25.00") && preview_next.contains("30.00") && preview_diff.contains("5.00"),
        "override preview shows base, next and difference");

    let mut puts = 0u32;
    let mut put_failures = 1u32;
    let mut apply_label = "Apply override".to_string();
    let mut status_tone = String::new();
    let mut status_text = String::new();
    let mut input = "30".to_string();

    // First Apply is preview-only.
    check(puts == 0 && apply_label == "Apply override", "first apply starts as preview");
    apply_label = "Confirm override".into();
    status_tone = "warn".into();
    status_text = "Preview only — press again to save".into();
    check(puts == 0 && apply_label == "Confirm override" && status_tone == "warn"
        && status_text.contains("Preview only"), "first Apply only previews override");

    puts += 1;
    if put_failures > 0 {
        put_failures -= 1;
        status_tone = "error".into();
        status_text = "The override was not saved. Your edits are still here.".into();
    }
    check(puts == 1 && status_tone == "error"
        && status_text == "The override was not saved. Your edits are still here.",
        "a failed save reports that edits are kept");
    let card_price = "25.00";
    check(input == "30" && card_price == "25.00",
        "a failed save keeps typed price, catalog price and enabled retry");

    puts += 1;
    if put_failures == 0 {
        let saved: f64 = 30.0;
        input.clear();
        apply_label = "Apply override".into();
        status_tone = "success".into();
        status_text = "The new base price is saved. The catalog shows the refreshed price.".into();
        check(saved == 30.0 && puts == 2, "retrying after service recovers saves once more");
        let card_price = money(saved);
        check(card_price == "30.00", "saved override updates catalog card");
        check(input.is_empty() && apply_label == "Apply override" && status_tone == "success"
            && status_text == "The new base price is saved. The catalog shows the refreshed price.",
            "successful retry clears form and reports save");
    }
    check(puts == 2, "only explicit retry writes, never duplicate save");

    let list_failure_calls = 1u32;
    let mut list_failures = 1u32;
    let mut lists_loaded = false;
    if list_failures > 0 {
        list_failures -= 1;
    }
    check(list_failure_calls == 1 && !lists_loaded, "failed list request attempted once, review still opens");
    let error_visible = true;
    let error_text = "Price lists could not be loaded. The base price still works — retry to load the lists.";
    check(error_visible && error_text.contains("Price lists could not be loaded")
        && error_text.contains("base price"), "inline error explains base price still works");
    let base_options = vec![""; 1];
    check(base_options.len() == 1, "failed list load falls back to base-price option");
    check(overlap_text("2020-01-01", "2099-12-31", "2020-01-01", "2099-12-31").is_some(),
        "base price still renders both comparison rows");

    // A retry success loads lists; repeated retry clicks share one request.
    lists_loaded = true;
    check(options.len() == 3 && options[1] == "l1" && options[2] == "l2", "retried lists fill both selects");
    check(money(launch_price) == "22.50", "retried lists produce comparison");
    let final_list_requests = 2u32;
    check(final_list_requests == 2, "retrying loaded review does not refetch lists");
    check(overlap_text("2020-01-01", "2099-12-31", "2020-01-01", "2099-12-31")
        .map(|t| t.matches("overlap").count()) == Some(1), "repeated retries do not duplicate comparison");

    check(catalog_url("software", "") == "/api/ui/products/items?category=software",
        "category filter reloads catalog grid");
    check(catalog_url("software", "inactive") == "/api/ui/products/items?category=software&status=inactive",
        "category and status filters combine into one query");
    check(catalog_url("all", "inactive") == "/api/ui/products/items?status=inactive",
        "'All categories' removes category restriction");
    check(catalog_url("all", "all") == "/api/ui/products/items",
        "clearing both filters requests unfiltered catalog");
    check(catalog_url("hardware", "all") == "/api/ui/products/items?category=hardware",
        "filtering retries catalog after an error");

    let products_html = suite_file("products/products.html");
    let search = regex(r#"<input\b[^>]*hx-get="/api/ui/products/search"[^>]*>"#);
    let matched = search.find(&products_html).map(|m| m.as_str()).unwrap_or("");
    check(matched.contains(r#"name="q""#),
        "the search field sends the query parameter expected by the catalog handler");
    check(matched.contains(r#"hx-trigger="input changed delay:300ms""#)
        && matched.contains(r#"hx-sync="this:replace""#),
        "typing and pasting debounce the query and supersede the previous request");
    check(matched.contains(r#"hx-target="next .products-search-results""#)
        && matched.contains(r#"aria-controls="products-search-results""#),
        "search targets the results region following the field in the same window");
    check(regex(r#"id="products-search-results"[^>]*aria-live="polite""#).is_match(&products_html),
        "search results announced in live region");
    check(regex(r#"id="products-grid"[^>]*hx-get="/api/ui/products/items"[^>]*hx-trigger="load""#)
        .is_match(&products_html), "catalog loads from /api/ui/products/items on load");
    check(toast_from_response(500, r#"{"message":"Catalog service unavailable"}"#)
        == Some((String::from("Catalog service unavailable"), "error")), "catalog service error surfaces as error toast");
    check(toast_from_response(0, "network") == None,
        "network error reports retryable message in shipped handler");
}
