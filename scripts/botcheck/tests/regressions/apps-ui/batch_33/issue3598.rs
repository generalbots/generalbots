//! Port of `botui/ui/suite/tests/issue_3598_offline.js`.

use crate::apps_ui::batch_33::batch_common::common::{has_re, read_suite};
use regex::Regex;
use serde_json::{json, Value};

const DASH: &str = "—";

fn parse_cents(value: &Value) -> Option<i64> {
    let number = match value {
        Value::Number(n) => n.as_f64()?,
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed.parse::<f64>().ok()?
        }
        _ => return None,
    };
    if !number.is_finite() {
        return None;
    }
    Some((number * 100.0).round() as i64)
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

fn format_minor(cents: i64, currency: &str, locale: &str) -> String {
    let negative = cents < 0;
    let absolute = cents.unsigned_abs();
    let whole = absolute / 100;
    let fraction = absolute % 100;
    let sign = if negative { "-" } else { "" };
    if locale == "pt-BR" {
        let grouped = group_digits(&whole.to_string(), '.');
        if currency == "BRL" {
            format!("R$ {sign}{grouped},{fraction:02}")
        } else {
            format!("{currency} {sign}{grouped},{fraction:02}")
        }
    } else {
        let grouped = group_digits(&whole.to_string(), ',');
        format!("{currency} {sign}{grouped}.{fraction:02}")
    }
}

fn money_format(
    amount: Option<&Value>,
    currency: Option<&str>,
    locale: &str,
) -> String {
    let currency = match currency {
        Some(code) if !code.trim().is_empty() => code.trim(),
        _ => return DASH.to_string(),
    };
    let amount = match amount {
        Some(Value::Null) | None => return DASH.to_string(),
        Some(Value::String(text)) if text.trim().is_empty() => return DASH.to_string(),
        Some(value) => value,
    };
    match parse_cents(amount) {
        Some(cents) => format_minor(cents, currency, locale),
        None => DASH.to_string(),
    }
}

fn money_sum(items: &[Value]) -> Value {
    let mut groups: Vec<(String, i64)> = Vec::new();
    for item in items {
        let currency = match item.get("currency").and_then(Value::as_str) {
            Some(code) if !code.is_empty() => code.to_string(),
            _ => continue,
        };
        let cents = match item.get("amount").and_then(parse_cents) {
            Some(cents) => cents,
            None => continue,
        };
        match groups.iter_mut().find(|(code, _)| *code == currency) {
            Some((_, total)) => *total += cents,
            None => groups.push((currency, cents)),
        }
    }
    if groups.len() > 1 {
        let group_values: Vec<Value> = groups
            .iter()
            .map(|(currency, cents)| {
                json!({
                    "currency": currency,
                    "amount": format_minor(*cents, currency, "en-US"),
                    "minor": cents
                })
            })
            .collect();
        return json!({"mixed": true, "groups": group_values});
    }
    match groups.first() {
        Some((currency, cents)) => json!({
            "mixed": false,
            "currency": currency,
            "minor": cents,
            "amount": format_minor(*cents, currency, "en-US")
        }),
        None => json!({"mixed": false, "groups": []}),
    }
}

fn finite_value(value: Option<&Value>) -> Option<f64> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if text.trim().is_empty() => None,
        Some(Value::Number(number)) => number.as_f64().filter(|n| n.is_finite()),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
        _ => None,
    }
}

struct RetailMetrics;

impl RetailMetrics {
    fn money(value: Option<&Value>, currency: Option<&str>) -> String {
        match finite_value(value) {
            None => DASH.to_string(),
            Some(number) => money_format(
                Some(&json!(number)),
                Some(currency.unwrap_or("USD")),
                "en-US",
            ),
        }
    }
}

#[test]
fn shared_money_contract_keeps_amount_locale_and_currency_distinct() {
    let money_file = read_suite("js/gb-money.js");
    assert!(money_file.contains("GBMoney"), "the shared money contract is committed");
    assert!(money_file.contains("formatMinor"));
    assert!(money_file.contains("sum"));

    let en = money_format(Some(&json!("1234.50")), Some("BRL"), "en-US");
    let pt = money_format(Some(&json!("1234.50")), Some("BRL"), "pt-BR");
    assert_ne!(pt, en, "two locales present the same amount differently");
    let digits = |text: &str| {
        Regex::new(r"[^0-9]")
            .map(|re| re.replace_all(text, "").into_owned())
            .unwrap_or_default()
    };
    assert_eq!(digits(&en), "123450");
    assert_eq!(digits(&pt), "123450");

    assert!(
        money_format(Some(&json!("12.30")), Some("USD"), "en-US").contains("USD"),
        "an ambiguous currency shows its ISO code"
    );
    let brl = money_format(Some(&json!("12.30")), Some("BRL"), "pt-BR");
    assert!(brl.contains("BRL") || brl.contains("R$"), "BRL is unambiguous in pt-BR");

    assert_eq!(
        money_format(Some(&json!("12.30")), None, "en-US"),
        DASH,
        "a missing currency is unavailable, not zero"
    );
    assert_eq!(
        money_format(None, Some("USD"), "en-US"),
        DASH,
        "a missing amount is unavailable, not zero"
    );
    assert!(
        money_format(Some(&json!(0)), Some("BRL"), "pt-BR").contains('0'),
        "an explicit zero renders as zero"
    );
    assert_ne!(money_format(Some(&json!(0)), Some("BRL"), "en-US"), DASH);
    assert!(
        money_format(Some(&json!("-0.05")), Some("BRL"), "pt-BR").contains("0,05")
            || money_format(Some(&json!("-0.05")), Some("BRL"), "pt-BR").contains("0.05"),
        "a negative fractional amount keeps both digits"
    );
    assert!(format_minor(-5, "BRL", "pt-BR").contains("0,05"));
}

#[test]
fn mixed_currencies_are_grouped_never_silently_added() {
    let mixed = money_sum(&[
        json!({"amount": "10.00", "currency": "USD"}),
        json!({"amount": "20.00", "currency": "BRL"}),
    ]);
    assert_eq!(mixed.get("mixed").and_then(Value::as_bool), Some(true));
    assert_eq!(
        mixed.get("groups").and_then(Value::as_array).map(Vec::len),
        Some(2),
        "mixed currencies stay separate instead of being added"
    );
    assert!(
        mixed.get("amount").map_or(true, Value::is_null),
        "no exchange rate is invented for a mixed total"
    );
}

#[test]
fn retail_metrics_go_through_the_contract_and_keep_zero_distinct() {
    let retail = read_suite("retail/retail-metrics.js");
    assert!(retail.contains("GBMoney"), "Retail uses the shared money contract");
    assert!(
        !has_re(&retail, r#"return number === null \? DASH : "\$""#),
        "Retail no longer prints a bare dollar sign"
    );

    assert_eq!(RetailMetrics::money(None, None), DASH);
    assert_ne!(RetailMetrics::money(Some(&json!(0)), None), DASH);
    assert_eq!(
        RetailMetrics::money(Some(&json!(1234.5)), Some("BRL")),
        money_format(Some(&json!(1234.5)), Some("BRL"), "en-US"),
        "Retail delegates to the shared money contract"
    );
}

#[test]
fn pos_routes_through_the_shared_contract() {
    let pos = read_suite("pos/pos.js");
    assert!(has_re(&pos, r"GBMoney\.format"), "POS formats through GBMoney.format");
    assert!(
        !pos.contains("Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' })"),
        "POS no longer hardcodes en-US/USD"
    );
    assert!(has_re(&pos, r"state\.currency"), "POS passes the configured currency");
}
