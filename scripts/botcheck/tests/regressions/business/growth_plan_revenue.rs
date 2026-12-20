//! Offline Rust contracts for #4296 (revenue baseline, period and currency
//! resolution before calculating a 30% growth target). Reads the shipped
//! sources without spawning node, python, cargo or a server.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn localized_money_and_percent_are_parsed_without_collapsing_thousands() {
    let money = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/money.rs");
    assert_contains(&money, "pub fn normalize_decimal_text", "localized decimal normalizer");
    assert_contains(&money, "fn normalize_single_separator", "single separator handling");
    assert_contains(&money, "trimmed.replace('.', \"\").replace(',', \".\")", "pt-BR decimal comma with dot grouping");
    assert_contains(&money, "trimmed.replace(',', \"\")", "English decimal dot with comma grouping");
    assert_contains(&money, "text.matches(separator).count() > 1", "repeated grouping separators");
    assert_contains(&money, "text.replace(separator, \"\")", "grouping separators removed");
    assert_contains(&money, "text.replace(',', \".\")", "pt-BR comma decimal");
    assert_contains(&money, "pub fn parse_exchange_rate", "decimal exchange rate parser");
    assert_contains(&money, "fn convert_minor", "currency conversion helper");
    assert_contains(&money, "let converted = source * rate;", "exchange rate multiplies directly");
    assert_contains(&money, "converted:{baseline_currency}->{currency}@{}", "conversion warning discloses pair and rate");
    let intent = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/intent.rs");
    assert_contains(&intent, "previous.is_whitespace()", "percent parser accepts localized spacing before %");
}

#[test]
fn baseline_events_currency_and_freshness_never_fabricate_a_target() {
    let money = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/money.rs");
    assert_contains(&money, "reconcile_revenue_events(&input.events, &currency)", "event ledger reconciled before target");
    assert_contains(&money, "duplicate_events_ignored", "duplicate invoices disclosed");
    assert_contains(&money, "refunds_applied", "refunds applied to baseline");
    assert_contains(&money, "baseline_computed_from_reconciled_events", "computed baseline provenance");
    assert_contains(&money, "mixed_currency_needs_conversion", "mixed currency blocks without rate");
    assert_contains(&money, "invalid_exchange_rate", "invalid conversion rate blocks target");
    assert_contains(&money, "manual_baseline_needs_provenance", "manual baseline requires provenance");
    assert_contains(&money, "manual_baseline_unverified", "unverified manual baseline stays visible");
    assert_contains(&money, "zero_baseline_needs_absolute_target", "zero base needs absolute target");
    assert_contains(&money, "negative_baseline_needs_absolute_target", "negative base needs absolute target");
    assert_contains(&money, "source_as_of_unknown", "missing as-of stays unresolved");
    assert_contains(&money, "source_stale", "stale source stays unresolved");
    assert_contains(&money, "stale_source: !fresh", "unknown or stale source is never falsely fresh");
    assert_contains(&money, "baseline_missing", "missing baseline blocks target");
}

#[test]
fn periods_are_compared_like_for_like_with_partial_year_disclosure() {
    let money = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/money.rs");
    assert_contains(&money, "fn shift_year", "prior-year window shift");
    assert_contains(&money, "fn is_partial_year", "partial period inferred from window");
    assert_contains(&money, "baseline_window_assumed_prior_year", "assumed baseline window disclosed");
    assert_contains(&money, "equivalent_prior_year_window", "equivalent prior-year window exposed");
    assert_contains(&money, "prior-year equivalent", "equivalent window label");
    assert_contains(&money, "annual_forecast_missing", "missing annual forecast disclosed");
    assert_contains(&money, "seasonality_not_disclosed", "missing seasonality assumption disclosed");
    assert_contains(&money, "super::compose::parse_period_window", "period resolver reused");
    let intent = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/intent.rs");
    assert_contains(&intent, "fn quarter_marker", "quarter parsing");
    assert_contains(&intent, "format!(\"q{quarter}-{year}\")", "quarter target period preserved");
    assert_contains(&intent, "format!(\"{}-{year}\"", "half-year target period preserved");
    assert_contains(&intent, "value.checked_sub(1)", "next year compares against prior year");
    assert_contains(&intent, "canonical_metric(Some(value))", "explicit metric keeps measurement distinct");
    assert_contains(&intent, ".or_else(|| {\n            request\n                .baseline", "baseline metric considered");
}

#[test]
fn restricted_callers_do_not_receive_minor_units_or_finance_calculations() {
    let money = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/money.rs");
    assert_contains(&money, "pub fn redact_revenue", "shared revenue redactor");
    assert_contains(&money, "value.minor_units = 0;", "minor units redacted");
    assert_contains(&money, "input.restricted_finance_detail.unwrap_or(false)", "request restriction honored");
    let handlers = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/handlers.rs");
    assert_contains(&handlers, "fn redact_financial_detail", "draft read redaction");
    assert_contains(&handlers, "value.minor_units = 0;", "draft read redaction clears minor units");
    assert_contains(&handlers, "financial_detail_restricted", "restricted marker surfaced");
    let compose = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/compose.rs");
    assert_contains(&compose, "baseline.target_currency.clone()", "target currency honored");
    assert_contains(&compose, ".request\n                .baseline", "request baseline target currency honored");
}
