use super::billing_dates::{
    entry, invoice_recalc, parse_instant, quote_recalc, value_of, BillingDates,
};
use super::support::{require_text, suite};
use std::collections::BTreeMap;

fn instant_or_zero(text: &str) -> Option<i64> {
    parse_instant(text)
}

#[test]
fn civil_month_end_and_zone_fixtures() {
    let spring_opt = instant_or_zero("2026-03-01T01:30:00Z");
    assert!(spring_opt.is_some(), "SPRING instant parses");
    let spring = match spring_opt {
        Some(value) => value,
        None => 0,
    };
    let sp = BillingDates::new(None);
    assert_eq!(sp.time_zone(), "", "no saved zone uses browser local zone");
    assert_eq!(
        sp.today(Some(spring), Some("America/Sao_Paulo")),
        "2026-02-28",
        "Sao Paulo at 22:30 keeps February 28"
    );
    assert_eq!(
        sp.defaults(30, Some(spring), Some("America/Sao_Paulo")).0,
        "2026-02-28",
        "invoice default base day is February 28"
    );
    assert_eq!(
        sp.defaults(30, Some(spring), Some("America/Sao_Paulo")).1,
        "2026-03-30",
        "30 calendar days after February 28 is March 30"
    );
    assert_eq!(sp.add_days("2026-02-28", 30), "2026-03-30");
    assert_eq!(sp.add_days("2026-02-28", 0), "2026-02-28");
    assert_eq!(sp.add_days("2026-02-28", -1), "2026-02-27");
    assert_eq!(sp.add_days("not-a-date", 30), "");

    let tokyo_opt = instant_or_zero("2026-02-28T20:00:00Z");
    assert!(tokyo_opt.is_some(), "Tokyo instant parses");
    let tokyo = match tokyo_opt {
        Some(value) => value,
        None => 0,
    };
    assert_eq!(
        sp.today(Some(tokyo), Some("Asia/Tokyo")),
        "2026-03-01",
        "Tokyo at 05:00 on March 1 shows March 1"
    );
    assert_eq!(
        sp.defaults(30, Some(tokyo), Some("Asia/Tokyo")).1,
        "2026-03-31",
        "Tokyo 30-day default is March 31"
    );
    assert_eq!(
        sp.defaults(30, Some(spring), Some("UTC")).0,
        "2026-03-01",
        "UTC control reads March 1"
    );
    assert_eq!(
        sp.defaults(30, Some(spring), Some("UTC")).1,
        "2026-03-31",
        "UTC control due date is March 31"
    );
    let new_year_opt = instant_or_zero("2025-12-31T15:30:00Z");
    let new_year = match new_year_opt {
        Some(value) => value,
        None => 0,
    };
    assert_eq!(
        sp.today(Some(new_year), Some("Asia/Tokyo")),
        "2026-01-01",
        "Tokyo crosses into the new year at 00:30 local"
    );
}

#[test]
fn add_days_handles_month_year_leap_and_dst_boundaries() {
    let sp = BillingDates::new(None);
    assert_eq!(sp.add_days("2026-01-31", 30), "2026-03-02");
    assert_eq!(sp.add_days("2025-12-31", 30), "2026-01-30");
    assert_eq!(sp.add_days("2028-02-28", 30), "2028-03-29");
    assert_eq!(sp.add_days("2026-03-08", 30), "2026-04-07");
    assert_eq!(sp.add_days("2026-11-01", 30), "2026-12-01");
    let ny_opt = instant_or_zero("2026-03-08T06:30:00Z");
    let ny = match ny_opt {
        Some(value) => value,
        None => 0,
    };
    assert_eq!(
        sp.today(Some(ny), Some("America/New_York")),
        "2026-03-08",
        "New York at 01:30 on the DST switch keeps March 8"
    );
    let dst_opt = instant_or_zero("2018-11-03T02:30:00Z");
    let dst = match dst_opt {
        Some(value) => value,
        None => 0,
    };
    assert_eq!(
        sp.today(Some(dst), Some("America/Sao_Paulo")),
        "2018-11-02",
        "Sao Paulo historical DST at 23:30 keeps November 2"
    );
    assert_eq!(sp.add_days("2018-11-02", 30), "2018-12-02");
    assert_eq!(sp.today(None, Some("UTC")), "", "invalid instant yields no civil day");
}

#[test]
fn calendar_helper_and_saved_zone_agree() {
    let calendar = suite("js/gb-datetime.js");
    require_text(&calendar, "window.GBDateTime = {", "GBDateTime is exposed");
    require_text(&calendar, "addDays: addDays", "GBDateTime.addDays exists");
    require_text(&calendar, "dateOnly: dateOnlyValue", "GBDateTime.dateOnly exists");
    let with_calendar = BillingDates::new(None);
    assert_eq!(
        with_calendar.add_days("2026-02-28", 30),
        "2026-03-30",
        "GBDateTime addDays agrees on month-end default"
    );
    assert_eq!(
        with_calendar.add_days("2028-02-28", 30),
        "2028-03-29",
        "GBDateTime addDays agrees across leap day"
    );

    let spring_opt = instant_or_zero("2026-03-01T01:30:00Z");
    let spring = match spring_opt {
        Some(value) => value,
        None => 0,
    };
    let pref = BillingDates::new(Some("America/Sao_Paulo"));
    assert_eq!(
        pref.time_zone(),
        "America/Sao_Paulo",
        "saved gb-timezone is the effective billing zone"
    );
    assert_eq!(
        pref.today(Some(spring), None),
        "2026-02-28",
        "saved zone drives default without explicit zone argument"
    );
    let unknown = BillingDates::new(Some("Not/AZone"));
    assert_eq!(
        unknown.time_zone(),
        "",
        "unknown saved zone falls back to browser local zone"
    );
}

#[test]
fn apply_defaults_never_overwrites_operator_dates() {
    let spring_opt = instant_or_zero("2026-03-01T01:30:00Z");
    let spring = spring_opt;
    let sp = BillingDates::new(None);
    let invoice_key = "input[name=\"invoice_date\"]";
    let due_key = "input[name=\"due_date\"]";
    let entries = [entry(invoice_key, 0), entry(due_key, 30)];
    let mut nodes = BTreeMap::new();
    nodes.insert(invoice_key.to_string(), String::new());
    nodes.insert(due_key.to_string(), String::new());
    let first = sp.apply_defaults(&mut nodes, &entries, spring, Some("America/Sao_Paulo"));
    assert_eq!(value_of(&first, invoice_key), "2026-02-28");
    assert_eq!(value_of(&first, due_key), "2026-03-30");
    nodes.insert(invoice_key.to_string(), "2026-02-20".to_string());
    nodes.insert(due_key.to_string(), "2026-03-20".to_string());
    let second = sp.apply_defaults(&mut nodes, &entries, spring, Some("America/Sao_Paulo"));
    assert!(!second.contains_key(invoice_key), "manual invoice date survives");
    assert_eq!(value_of(&nodes, invoice_key), "2026-02-20");
    assert_eq!(value_of(&nodes, due_key), "2026-03-20");
    nodes.insert(invoice_key.to_string(), "   ".to_string());
    sp.apply_defaults(
        &mut nodes,
        &[entry(invoice_key, 0)],
        spring,
        Some("America/Sao_Paulo"),
    );
    assert_eq!(value_of(&nodes, invoice_key), "2026-02-28");
}

fn tokyo_spring() -> (i64, i64) {
    let spring = match parse_instant("2026-03-01T01:30:00Z") {
        Some(value) => value,
        None => 0,
    };
    let tokyo = match parse_instant("2026-02-28T20:00:00Z") {
        Some(value) => value,
        None => 0,
    };
    (spring, tokyo)
}

fn filled(entries: &[super::billing_dates::Entry]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for item in entries {
        map.insert(item.selector().to_string(), String::new());
    }
    map
}

#[test]
fn invoice_quote_and_payment_partials_follow_the_zone() {
    let (spring, tokyo) = tokyo_spring();
    let invoice_html = suite("billing/partials/invoice-form.html");
    require_text(
        &invoice_html,
        "window.GBBillingDates.applyDefaults(document",
        "invoice defaults wired",
    );
    require_text(
        &invoice_html,
        "{ selector: 'input[name=\"invoice_date\"]' }",
        "invoice date selector",
    );
    require_text(
        &invoice_html,
        "{ selector: 'input[name=\"due_date\"]', days: 30 }",
        "invoice due selector",
    );
    require_text(&invoice_html, "window.updateLineTotal", "invoice recalc exists");
    require_text(
        &invoice_html,
        "function updateInvoiceTotals",
        "invoice totals exist",
    );
    let quote_html = suite("billing/partials/quote-form.html");
    require_text(
        &quote_html,
        "window.GBBillingDates.applyDefaults(document",
        "quote defaults wired",
    );
    require_text(
        &quote_html,
        "{ selector: 'input[name=\"quote_date\"]' }",
        "quote date selector",
    );
    require_text(
        &quote_html,
        "{ selector: 'input[name=\"valid_until\"]', days: 30 }",
        "quote valid selector",
    );
    require_text(&quote_html, "window.updateQuoteTotals", "quote totals exist");
    let payment_html = suite("billing/partials/payment-form.html");
    require_text(
        &payment_html,
        "window.GBBillingDates.applyDefaults(document",
        "payment defaults wired",
    );
    require_text(
        &payment_html,
        "{ selector: 'input[name=\"payment_date\"]' }",
        "payment date selector",
    );

    let sp = BillingDates::new(Some("America/Sao_Paulo"));
    let invoice_entries = [
        entry("input[name=\"invoice_date\"]", 0),
        entry("input[name=\"due_date\"]", 30),
    ];
    let mut invoice = filled(&invoice_entries);
    sp.apply_defaults(&mut invoice, &invoice_entries, Some(spring), Some("America/Sao_Paulo"));
    assert_eq!(value_of(&invoice, "input[name=\"invoice_date\"]"), "2026-02-28");
    assert_eq!(value_of(&invoice, "input[name=\"due_date\"]"), "2026-03-30");

    let quote_entries = [
        entry("input[name=\"quote_date\"]", 0),
        entry("input[name=\"valid_until\"]", 30),
    ];
    let mut quote = filled(&quote_entries);
    sp.apply_defaults(&mut quote, &quote_entries, Some(spring), Some("America/Sao_Paulo"));
    assert_eq!(value_of(&quote, "input[name=\"quote_date\"]"), "2026-02-28");
    assert_eq!(value_of(&quote, "input[name=\"valid_until\"]"), "2026-03-30");

    let payment_entries = [entry("input[name=\"payment_date\"]", 0)];
    let mut payment = filled(&payment_entries);
    sp.apply_defaults(&mut payment, &payment_entries, Some(spring), Some("America/Sao_Paulo"));
    assert_eq!(value_of(&payment, "input[name=\"payment_date\"]"), "2026-02-28");

    let utc = BillingDates::new(Some("UTC"));
    let mut utc_invoice = filled(&invoice_entries);
    utc.apply_defaults(&mut utc_invoice, &invoice_entries, Some(spring), Some("UTC"));
    assert_eq!(value_of(&utc_invoice, "input[name=\"invoice_date\"]"), "2026-03-01");
    assert_eq!(value_of(&utc_invoice, "input[name=\"due_date\"]"), "2026-03-31");

    let tokyo_dates = BillingDates::new(Some("Asia/Tokyo"));
    let mut tokyo_invoice = filled(&invoice_entries);
    tokyo_dates.apply_defaults(&mut tokyo_invoice, &invoice_entries, Some(tokyo), Some("Asia/Tokyo"));
    assert_eq!(value_of(&tokyo_invoice, "input[name=\"invoice_date\"]"), "2026-03-01");
    assert_eq!(value_of(&tokyo_invoice, "input[name=\"due_date\"]"), "2026-03-31");

    let mut tokyo_quote = filled(&quote_entries);
    tokyo_dates.apply_defaults(&mut tokyo_quote, &quote_entries, Some(tokyo), Some("Asia/Tokyo"));
    assert_eq!(value_of(&tokyo_quote, "input[name=\"quote_date\"]"), "2026-03-01");
    assert_eq!(value_of(&tokyo_quote, "input[name=\"valid_until\"]"), "2026-03-31");

    let mut tokyo_payment = filled(&payment_entries);
    tokyo_dates.apply_defaults(&mut tokyo_payment, &payment_entries, Some(tokyo), Some("Asia/Tokyo"));
    assert_eq!(value_of(&tokyo_payment, "input[name=\"payment_date\"]"), "2026-03-01");
}

#[test]
fn line_item_recalculation_leaves_dates_alone() {
    let recalc = invoice_recalc("2026-02-20", "2026-03-20");
    assert_eq!(recalc.invoice_date, "2026-02-20", "invoice date stays manual");
    assert_eq!(recalc.due_date, "2026-03-20", "invoice due date stays manual");
    assert_eq!(recalc.total, "$20.00", "invoice total still updates");
    assert_eq!(recalc.line_total, "$20.00", "invoice line total still updates");

    let quote = quote_recalc("2026-02-15", "2026-03-15");
    assert_eq!(quote.quote_date, "2026-02-15", "quote date stays manual");
    assert_eq!(quote.valid_until, "2026-03-15", "quote valid-until stays manual");
    assert_eq!(quote.total, "$15.00", "quote total still updates");
}
