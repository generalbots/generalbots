//! Offline Rust botcheck regression for #4405.
//!
//! Mixed-currency XRM pipeline totals, averages, won-month values and weighted
//! forecasts must stay grouped by each metric's own records; missing currency
//! is unavailable (never a fake zero or borrowed code), and the browser
//! hydration path must render the same groups without a late stale overwrite.
//! Source-only checks plus a small pure model of the acceptance scenarios: no
//! Node, Python, server or browser.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn missing(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: unexpected `{needle}`");
}

#[derive(Clone)]
struct Deal {
    value_cents: Option<i64>,
    currency: Option<&'static str>,
    stage: &'static str,
    won: bool,
    open: bool,
    this_month_won: bool,
}

fn deal(
    value_cents: Option<i64>,
    currency: Option<&'static str>,
    stage: &'static str,
    won: bool,
    open: bool,
    this_month_won: bool,
) -> Deal {
    Deal {
        value_cents,
        currency,
        stage,
        won,
        open,
        this_month_won,
    }
}

fn stage_percent(stage: &str) -> i64 {
    match stage {
        "new" => 10,
        "qualified" | "qualification" => 25,
        "proposal" => 50,
        "negotiation" => 75,
        "won" | "converted" => 100,
        _ => 0,
    }
}

struct Grouped {
    available: bool,
    groups: BTreeMap<String, i64>,
}

impl Grouped {
    fn unavailable() -> Self {
        Self {
            available: false,
            groups: BTreeMap::new(),
        }
    }

    fn weighted(&self, rows: &[Deal]) -> Self {
        if !self.available {
            return Self::unavailable();
        }
        let mut groups = BTreeMap::new();
        for deal in rows.iter().filter(|deal| deal.open) {
            let code = match normalized(deal.currency) {
                Some(code) => code,
                None => return Self::unavailable(),
            };
            let value = deal.value_cents.unwrap_or(0);
            *groups.entry(code).or_insert(0) += value * stage_percent(deal.stage) / 100;
        }
        Grouped {
            available: true,
            groups,
        }
    }

    fn scalar(&self) -> Option<(String, i64)> {
        if !self.available {
            return None;
        }
        if self.groups.is_empty() {
            return Some(("USD".to_string(), 0));
        }
        if self.groups.len() == 1 {
            let (code, cents) = self.groups.iter().next()?;
            return Some((code.clone(), *cents));
        }
        None
    }
}

fn normalized(currency: Option<&str>) -> Option<String> {
    let trimmed = currency?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_ascii_uppercase())
}

fn grouped_sum(rows: &[Deal]) -> Grouped {
    if rows
        .iter()
        .any(|deal| normalized(deal.currency).is_none() || deal.value_cents.is_none())
    {
        return Grouped::unavailable();
    }
    let mut groups = BTreeMap::new();
    for deal in rows {
        if let Some(code) = normalized(deal.currency) {
            *groups.entry(code).or_insert(0) += deal.value_cents.unwrap_or(0);
        }
    }
    Grouped {
        available: true,
        groups,
    }
}

fn average(rows: &[Deal]) -> Grouped {
    if rows
        .iter()
        .any(|deal| normalized(deal.currency).is_none() || deal.value_cents.is_none())
    {
        return Grouped::unavailable();
    }
    let mut totals: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for deal in rows {
        if let Some(code) = normalized(deal.currency) {
            let entry = totals.entry(code).or_insert((0, 0));
            entry.0 += deal.value_cents.unwrap_or(0);
            entry.1 += 1;
        }
    }
    Grouped {
        available: true,
        groups: totals
            .into_iter()
            .map(|(code, (sum, count))| (code, sum / count.max(1)))
            .collect(),
    }
}

fn open_deals(deals: &[Deal]) -> Vec<Deal> {
    deals.iter().filter(|deal| deal.open).cloned().collect()
}

fn won_month_deals(deals: &[Deal]) -> Vec<Deal> {
    deals
        .iter()
        .filter(|deal| deal.won && deal.this_month_won)
        .cloned()
        .collect()
}

fn group_digits(digits: &str, separator: char) -> String {
    let mut out = String::new();
    for (index, ch) in digits.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push(separator);
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn money_text(cents: i64, currency: &str, force_code: bool, locale: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let absolute = cents.unsigned_abs();
    let whole = absolute / 100;
    let fraction = absolute % 100;
    let number = if locale == "pt-BR" {
        format!("{sign}{},{fraction:02}", group_digits(&whole.to_string(), '.'))
    } else {
        format!("{sign}{}.{fraction:02}", group_digits(&whole.to_string(), ','))
    };
    let ambiguous = matches!(
        currency,
        "USD" | "CAD" | "AUD" | "NZD" | "SGD" | "HKD" | "MXN" | "ARS" | "CLP" | "COP"
            | "UYU" | "SEK" | "NOK" | "DKK" | "ISK" | "CNY" | "JPY" | "KRW"
    );
    if force_code || ambiguous {
        return format!("{currency} {number}");
    }
    match currency {
        "EUR" => format!("€{number}"),
        "GBP" => format!("£{number}"),
        "BRL" => format!("R$ {number}"),
        _ => format!("{currency} {number}"),
    }
}

fn grouped_text(groups: &BTreeMap<String, i64>, locale: &str) -> String {
    let force_code = groups.len() > 1;
    groups
        .iter()
        .map(|(code, cents)| money_text(*cents, code, force_code, locale))
        .collect::<Vec<String>>()
        .join(" · ")
}

#[test]
fn source_groups_each_metric_before_summing_with_exact_decimal_precision() {
    let money = read("botserver/crates/botxrm/src/stats_money.rs");
    contains(&money, "BigDecimal", "exact decimal arithmetic");
    contains(&money, "BTreeMap", "deterministic currency grouping");
    contains(&money, "summarize_open", "open pipeline/average aggregation");
    contains(&money, "summarize_won", "won-month aggregation");
    contains(&money, "summarize_forecast", "forecast aggregation");
    contains(&money, "normalize_currency", "normalized currency grouping");
    contains(&money, "presentation_text", "rounded presentation");
    contains(&money, "ambiguous_currency", "ambiguous symbol keeps code");
    contains(&money, "force_code", "mixed groups keep ISO codes");
    contains(&money, "MoneySum::Unavailable", "unavailable aggregate sentinel");
    contains(&money, "entry.0.clone() + row.amount.clone()", "exact decimal sum");
    missing(&money, "sum::<f64>", "mixed float sums");

    let render = read("botserver/crates/botxrm/src/stats_money_render.rs");
    contains(&render, "render_unavailable", "unavailable fragment");
    contains(&render, "data-money-display=\"code\"", "mixed group code attribute");

    let stats = read("botserver/crates/botxrm/src/ui/fragments/stats.rs");
    missing(&stats, "dominant_currency", "dominant-currency relabel removed");
    missing(&stats, "diesel::dsl::sum", "SQL cross-currency sum removed");
    contains(&stats, "load_open_deal_money", "open metric record filter");
    contains(&stats, "load_won_month_deal_money", "won-month record filter");
    contains(&stats, "closed_at.is_null()", "open filter excludes historical rows");
    contains(&stats, "won.eq(true)", "won filter targets actual won rows");
    contains(&stats, "summarize_open", "HTML pipeline/avg uses grouped metrics");
    contains(&stats, "summarize_won", "HTML won card uses grouped metrics");
    contains(&stats, "summarize_forecast", "HTML forecast uses grouped metrics");
    contains(&stats, "month_to_date_bounds", "keeps #4407 calendar boundary");
    contains(&stats, "load_stage_catalog", "keeps #4404 stage weighting");

    let handler = read("botserver/crates/botxrm/src/handlers/xrm.rs");
    missing(&handler, "dominant_currency", "JSON relabel removed");
    missing(&handler, "diesel::dsl::sum", "JSON cross-currency sum removed");
    contains(&handler, "load_open_deal_money", "JSON open rows use shared filter");
    contains(&handler, "load_won_month_deal_money", "JSON won rows use shared filter");
    contains(&handler, "summarize_open", "JSON open metrics are grouped");
    contains(&handler, "summarize_won", "JSON won metrics are grouped");
    contains(&handler, "pipeline_value_groups", "JSON publishes pipeline groups");
    contains(&handler, "avg_deal_value_groups", "JSON publishes average groups");
    contains(&handler, "won_this_month_value_groups", "JSON publishes won groups");
    contains(&handler, "month_to_date_bounds", "JSON keeps #4407 calendar boundary");

    let requests = read("botserver/crates/botxrm/src/requests.rs");
    contains(&requests, "pipeline_value: Option<f64>", "mixed scalar nullable");
    contains(&requests, "avg_deal_value: Option<f64>", "mixed average nullable");
    contains(&requests, "won_this_month_value: Option<f64>", "mixed won nullable");
    contains(&requests, "pipeline_value_groups", "pipeline groups field");
    contains(&requests, "avg_deal_value_groups", "average groups field");
    contains(&requests, "won_this_month_value_groups", "won groups field");
    contains(&requests, "currency: Option<String>", "currency not forced when mixed");
}

#[test]
fn hydration_uses_groups_unavailable_and_guards_stale_responses() {
    let script = read("botui/ui/suite/xrm/modules/05_hydrateXrmSummary.js");
    contains(&script, "GBMoney.format", "shared money contract");
    contains(&script, "_groups", "hydrates per-currency groups");
    contains(&script, "forceCode", "mixed groups keep original codes");
    contains(&script, "setUnavailable", "nullable aggregate renders unavailable");
    contains(&script, "data-summary-state", "unavailable is distinguishable from zero");
    contains(&script, "data-xrm-money", "server fragments reformat for active locale");
    contains(&script, "requestSeq", "stale response sequence guard");
    contains(&script, "invalidateAndSchedule", "late responses invalidated on swap");
    contains(&script, "localeChanged", "locale change rerenders separators");
    missing(&script, "\"USD\"", "never defaults a missing currency to USD");

    let html = read("botui/ui/suite/xrm/xrm.html");
    contains(&html, "/suite/js/gb-money.js", "GBMoney loaded for summary hydration");
    contains(
        &html,
        "/suite/xrm/modules/05_hydrateXrmSummary.js?v=2",
        "hydration module cache version bumped",
    );
}

#[test]
fn unavailable_label_is_in_all_ten_locale_catalogs() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-xrm.ftl"));
        contains(&catalog, "xrm-stats-unavailable =", "locale key");
    }
}

#[test]
fn mixed_currency_pipeline_average_and_forecast_stay_grouped() {
    let deals = vec![
        deal(Some(10_000), Some("usd"), "proposal", false, true, false),
        deal(Some(20_000), Some(" EUR "), "qualified", false, true, false),
        deal(Some(99_000), Some("GBP"), "won", true, false, false),
    ];
    let open = open_deals(&deals);
    assert_eq!(open.len(), 2, "open count is independent of currency");
    let pipeline = grouped_sum(&open);
    let average = average(&open);
    let forecast = pipeline.weighted(&open);
    assert_eq!(pipeline.groups.get("USD"), Some(&10_000));
    assert_eq!(pipeline.groups.get("EUR"), Some(&20_000));
    assert!(pipeline.scalar().is_none(), "no single scalar worth 300");
    assert_eq!(average.groups.get("USD"), Some(&10_000));
    assert_eq!(average.groups.get("EUR"), Some(&20_000));
    assert!(average.scalar().is_none(), "no single average worth 150");
    assert_eq!(forecast.groups.get("USD"), Some(&5_000));
    assert_eq!(forecast.groups.get("EUR"), Some(&5_000));
    assert!(forecast.scalar().is_none(), "no single forecast worth 100");
    assert_eq!(pipeline.groups.get("GBP"), None, "closed rows excluded");
    assert_eq!(
        grouped_text(&pipeline.groups, "en-US"),
        "EUR 200.00 · USD 100.00"
    );
    assert_eq!(
        grouped_text(&forecast.groups, "en-US"),
        "EUR 50.00 · USD 50.00"
    );
}

#[test]
fn closing_eur_keeps_usd_pipeline_and_won_uses_actual_won_currency() {
    let deals = vec![
        deal(Some(10_000), Some("USD"), "proposal", false, true, false),
        deal(Some(20_000), Some("EUR"), "qualified", false, false, false),
        deal(Some(8_000), Some("USD"), "won", true, false, true),
        deal(Some(70_000), Some("EUR"), "won", true, false, false),
    ];
    let open = open_deals(&deals);
    let pipeline = grouped_sum(&open);
    let forecast = pipeline.weighted(&open);
    assert_eq!(
        pipeline.scalar(),
        Some(("USD".to_string(), 10_000)),
        "USD open pipeline"
    );
    assert_eq!(
        forecast.scalar(),
        Some(("USD".to_string(), 5_000)),
        "USD weighted forecast"
    );
    let won = grouped_sum(&won_month_deals(&deals));
    assert_eq!(
        won.scalar(),
        Some(("USD".to_string(), 8_000)),
        "won card uses the actual currency of won records"
    );
    assert_eq!(
        grouped_text(&won.groups, "en-US"),
        "USD 80.00",
        "historical EUR row cannot relabel the won card"
    );
}

#[test]
fn single_currency_locale_changes_separators_not_currency_or_magnitude() {
    let deals = vec![deal(
        Some(123_450),
        Some("usd"),
        "proposal",
        false,
        true,
        false,
    )];
    let open = open_deals(&deals);
    let pipeline = grouped_sum(&open);
    assert_eq!(pipeline.scalar(), Some(("USD".to_string(), 123_450)));
    let en = grouped_text(&pipeline.groups, "en-US");
    let pt = grouped_text(&pipeline.groups, "pt-BR");
    assert_eq!(en, "USD 1,234.50");
    assert_eq!(pt, "USD 1.234,50");
    let digits = |text: &str| {
        text.chars()
            .filter(|ch| ch.is_ascii_digit())
            .collect::<String>()
    };
    assert_eq!(digits(&en), "123450");
    assert_eq!(digits(&pt), "123450");
    assert!(en.contains("USD") && pt.contains("USD"));

    let missing_currency = vec![deal(Some(5_000), Some("  "), "proposal", false, true, false)];
    let unavailable = grouped_sum(&open_deals(&missing_currency));
    assert!(unavailable.scalar().is_none(), "missing currency is unavailable");
    let zero = grouped_sum(&[]);
    assert_eq!(
        zero.scalar(),
        Some(("USD".to_string(), 0)),
        "an explicit zero stays distinct from unavailable"
    );
}
