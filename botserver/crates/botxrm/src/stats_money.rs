//! #4405 — currency-aware XRM statistics aggregation.
//!
//! Every money metric filters to its own records, groups them by normalized
//! currency and does exact decimal arithmetic before rounding for presentation.
//! Mixed currencies stay separate groups; missing amount/currency makes the
//! monetary aggregate unavailable instead of inventing a zero or exchange rate.
//! Non-monetary counts are always computed independently of money.

use bigdecimal::{BigDecimal, ToPrimitive};
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use crate::requests::CurrencyAmount;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DealMoneyRow {
    pub stage: Option<String>,
    pub value: Option<f64>,
    pub currency: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ForecastDealRow {
    pub stage: Option<String>,
    pub value: Option<f64>,
    pub currency: Option<String>,
    pub probability: Option<i32>,
    pub custom_fields: Option<serde_json::Value>,
    pub category_slug: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MoneyBucket {
    pub currency: String,
    pub amount: BigDecimal,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MoneySum {
    Unavailable,
    Complete(Vec<MoneyBucket>),
}

impl MoneySum {
    pub(crate) fn scalar(&self) -> Option<f64> {
        match self {
            Self::Unavailable => None,
            Self::Complete(buckets) => match buckets.as_slice() {
                [] => Some(0.0),
                [bucket] => Some(display_number(&bucket.amount, &bucket.currency)),
                _ => None,
            },
        }
    }

    pub(crate) fn groups(&self) -> Vec<CurrencyAmount> {
        match self {
            Self::Unavailable => Vec::new(),
            Self::Complete(buckets) => buckets
                .iter()
                .map(|bucket| CurrencyAmount {
                    currency: bucket.currency.clone(),
                    amount: display_number(&bucket.amount, &bucket.currency),
                })
                .collect(),
        }
    }

    fn currencies(&self, out: &mut BTreeSet<String>) {
        if let Self::Complete(buckets) = self {
            for bucket in buckets {
                out.insert(bucket.currency.clone());
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpenMetrics {
    pub open_count: i64,
    pub pipeline: MoneySum,
    pub average: MoneySum,
}

impl OpenMetrics {
    pub(crate) fn unavailable() -> Self {
        Self {
            open_count: 0,
            pipeline: MoneySum::Unavailable,
            average: MoneySum::Unavailable,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ForecastBucket {
    pub currency: String,
    pub open_value: BigDecimal,
    pub weighted: BigDecimal,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ForecastSum {
    Unavailable,
    Complete(Vec<ForecastBucket>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ForecastMetrics {
    pub open_count: i64,
    pub forecast: ForecastSum,
}

impl ForecastMetrics {
    pub(crate) fn confidence_percent(&self) -> Option<f64> {
        let buckets = match &self.forecast {
            ForecastSum::Unavailable => return None,
            ForecastSum::Complete(buckets) => buckets,
        };
        let bucket = match buckets.as_slice() {
            [] => return Some(0.0),
            [bucket] => bucket,
            _ => return None,
        };
        let zero = BigDecimal::from(0);
        let one = BigDecimal::from(1);
        let hundred = BigDecimal::from(100);
        let denominator = if bucket.open_value > one {
            bucket.open_value.clone()
        } else {
            one
        };
        let mut ratio = bucket.weighted.clone() / denominator * hundred;
        if ratio < zero {
            ratio = zero;
        }
        if ratio > BigDecimal::from(100) {
            ratio = BigDecimal::from(100);
        }
        ratio.to_f64()
    }
}

pub(crate) fn normalize_currency(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_ascii_uppercase())
}

fn decimal_value(value: f64) -> Option<BigDecimal> {
    if !value.is_finite() {
        return None;
    }
    BigDecimal::from_str(&value.to_string()).ok()
}

fn decimal_weight(value: f64) -> BigDecimal {
    if !value.is_finite() {
        return BigDecimal::from(0);
    }
    BigDecimal::from_str(&value.to_string()).unwrap_or_else(|_| BigDecimal::from(0))
}

struct PreparedRow {
    currency: String,
    amount: BigDecimal,
}

fn prepare_rows(rows: &[DealMoneyRow]) -> (bool, Vec<PreparedRow>) {
    let mut incomplete = false;
    let mut prepared = Vec::with_capacity(rows.len());
    for row in rows {
        let currency = normalize_currency(row.currency.as_deref());
        let amount = row.value.and_then(decimal_value);
        match (currency, amount) {
            (Some(currency), Some(amount)) => prepared.push(PreparedRow {
                currency,
                amount,
            }),
            _ => incomplete = true,
        }
    }
    (incomplete, prepared)
}

pub(crate) fn summarize_open(rows: &[DealMoneyRow]) -> OpenMetrics {
    let open_count = rows.len() as i64;
    let (incomplete, prepared) = prepare_rows(rows);
    if incomplete {
        return OpenMetrics {
            open_count,
            pipeline: MoneySum::Unavailable,
            average: MoneySum::Unavailable,
        };
    }
    let mut totals: BTreeMap<String, (BigDecimal, i64)> = BTreeMap::new();
    for row in &prepared {
        let entry = totals
            .entry(row.currency.clone())
            .or_insert_with(|| (BigDecimal::from(0), 0));
        entry.0 = entry.0.clone() + row.amount.clone();
        entry.1 += 1;
    }
    let pipeline = MoneySum::Complete(
        totals
            .iter()
            .map(|(currency, (total, _count))| MoneyBucket {
                currency: currency.clone(),
                amount: total.clone(),
            })
            .collect(),
    );
    let average = MoneySum::Complete(
        totals
            .iter()
            .map(|(currency, (total, count))| {
                let average = if *count > 0 {
                    total.clone() / BigDecimal::from(*count)
                } else {
                    BigDecimal::from(0)
                };
                MoneyBucket {
                    currency: currency.clone(),
                    amount: average,
                }
            })
            .collect(),
    );
    OpenMetrics {
        open_count,
        pipeline,
        average,
    }
}

pub(crate) fn summarize_forecast(
    rows: &[ForecastDealRow],
    weight_for: &dyn Fn(&ForecastDealRow) -> Option<f64>,
) -> ForecastMetrics {
    let mut active: Vec<(&ForecastDealRow, BigDecimal)> = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(weight) = weight_for(row) {
            active.push((row, decimal_weight(weight)));
        }
    }
    let open_count = active.len() as i64;
    let mut incomplete = false;
    let mut prepared = Vec::with_capacity(active.len());
    for (row, weight) in active {
        let currency = normalize_currency(row.currency.as_deref());
        let amount = row.value.and_then(decimal_value);
        match (currency, amount) {
            (Some(currency), Some(amount)) => prepared.push((currency, amount, weight)),
            _ => incomplete = true,
        }
    }
    if incomplete {
        return ForecastMetrics {
            open_count,
            forecast: ForecastSum::Unavailable,
        };
    }
    let mut totals: BTreeMap<String, (BigDecimal, BigDecimal, i64)> = BTreeMap::new();
    for (currency, amount, weight) in prepared {
        let entry = totals
            .entry(currency)
            .or_insert_with(|| (BigDecimal::from(0), BigDecimal::from(0), 0));
        entry.0 = entry.0.clone() + amount.clone();
        entry.1 = entry.1.clone() + amount * weight;
        entry.2 += 1;
    }
    let buckets = totals
        .into_iter()
        .map(|(currency, (open_value, weighted, _deal_count))| ForecastBucket {
            currency,
            open_value,
            weighted,
        })
        .collect();
    ForecastMetrics {
        open_count,
        forecast: ForecastSum::Complete(buckets),
    }
}

pub(crate) fn summarize_won(rows: &[DealMoneyRow]) -> MoneySum {
    let (incomplete, prepared) = prepare_rows(rows);
    if incomplete {
        return MoneySum::Unavailable;
    }
    let mut totals: BTreeMap<String, (BigDecimal, i64)> = BTreeMap::new();
    for row in &prepared {
        let entry = totals
            .entry(row.currency.clone())
            .or_insert_with(|| (BigDecimal::from(0), 0));
        entry.0 = entry.0.clone() + row.amount.clone();
        entry.1 += 1;
    }
    MoneySum::Complete(
        totals
            .into_iter()
            .map(|(currency, (amount, _count))| MoneyBucket { currency, amount })
            .collect(),
    )
}

pub(crate) fn common_currency(sums: &[&MoneySum]) -> Option<String> {
    let mut codes = BTreeSet::new();
    for sum in sums {
        sum.currencies(&mut codes);
    }
    match codes.len() {
        0 => Some("USD".to_string()),
        1 => codes.into_iter().next(),
        _ => None,
    }
}

fn currency_decimals(currency: &str) -> usize {
    if currency.eq_ignore_ascii_case("JPY") {
        0
    } else {
        2
    }
}

/// Fixed decimal text used in `data-money-amount` (and parsed for JSON), with
/// the currency's presentation precision and half-up rounding from BigDecimal.
pub(crate) fn presentation_text(amount: &BigDecimal, currency: &str) -> String {
    let decimals = currency_decimals(currency);
    let formatted = format!("{:.prec$}", amount, prec = decimals);
    let mut text = ensure_decimals(&formatted, decimals);
    if text.starts_with('-') && text.chars().skip(1).all(|ch| ch == '0' || ch == '.') {
        text.remove(0);
    }
    text
}

fn ensure_decimals(text: &str, decimals: usize) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (whole, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (rest, ""),
    };
    if decimals == 0 {
        return format!("{sign}{whole}");
    }
    let mut digits = fraction.chars().take(decimals).collect::<String>();
    while digits.len() < decimals {
        digits.push('0');
    }
    format!("{sign}{whole}.{digits}")
}

fn group_thousands(whole: &str) -> String {
    let mut out = String::new();
    for (index, ch) in whole.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn ambiguous_currency(currency: &str) -> bool {
    matches!(
        currency,
        "USD"
            | "CAD"
            | "AUD"
            | "NZD"
            | "SGD"
            | "HKD"
            | "MXN"
            | "ARS"
            | "CLP"
            | "COP"
            | "UYU"
            | "SEK"
            | "NOK"
            | "DKK"
            | "ISK"
            | "CNY"
            | "JPY"
            | "KRW"
    )
}

pub(crate) fn display_number(amount: &BigDecimal, currency: &str) -> f64 {
    presentation_text(amount, currency)
        .parse::<f64>()
        .unwrap_or_else(|_| amount.to_f64().unwrap_or(0.0))
}

/// Presentation text shared by HTML fallbacks and the suite's hydration path.
pub(crate) fn format_money_text(amount: &BigDecimal, currency: &str, force_code: bool) -> String {
    let code = currency.trim().to_ascii_uppercase();
    let presentation = presentation_text(amount, &code);
    let grouped = match presentation.split_once('.') {
        Some((whole, fraction)) => format!("{}.{}", group_thousands(whole), fraction),
        None => group_thousands(&presentation),
    };
    if force_code || ambiguous_currency(&code) {
        return format!("{code} {grouped}");
    }
    match code.as_str() {
        "EUR" => format!("€{grouped}"),
        "GBP" => format!("£{grouped}"),
        "BRL" => format!("R$ {grouped}"),
        _ => format!("{code} {grouped}"),
    }
}

pub(crate) use crate::stats_money_render::{
    render_forecast_fragment, render_money_fragment, render_unavailable,
};

#[cfg(test)]
mod forecast_tests {
    use super::*;

    fn row(probability: i32, stage: &str) -> ForecastDealRow {
        ForecastDealRow {
            stage: Some(stage.to_string()),
            value: Some(1_000.0),
            currency: Some("usd".to_string()),
            probability: Some(probability),
            custom_fields: None,
            category_slug: None,
        }
    }

    #[test]
    fn forecast_uses_each_deals_effective_pipeline_weight() {
        let rows = vec![row(20, "proposal"), row(70, "proposal")];
        let metrics = summarize_forecast(&rows, &|deal| {
            deal.probability
                .map(|probability| f64::from(probability) / 100.0)
        });
        let confidence = metrics.confidence_percent();
        let ForecastSum::Complete(buckets) = &metrics.forecast else {
            panic!("forecast should be available");
        };
        assert_eq!(metrics.open_count, 2);
        assert_eq!(buckets[0].open_value, BigDecimal::from(2_000));
        assert_eq!(buckets[0].weighted, BigDecimal::from(900));
        assert_eq!(confidence, Some(45.0));
    }

    #[test]
    fn terminal_rows_can_be_excluded_without_losing_their_stored_probability() {
        let rows = vec![row(20, "proposal"), row(100, "won")];
        let metrics = summarize_forecast(&rows, &|deal| {
            (deal.stage.as_deref() != Some("won")).then(|| {
                deal.probability
                    .map(|probability| f64::from(probability) / 100.0)
            })
            .flatten()
        });
        let ForecastSum::Complete(buckets) = &metrics.forecast else {
            panic!("forecast should be available");
        };
        assert_eq!(metrics.open_count, 1);
        assert_eq!(buckets[0].open_value, BigDecimal::from(1_000));
        assert_eq!(buckets[0].weighted, BigDecimal::from(200));
    }

    #[test]
    fn incomplete_forecast_is_unavailable_not_zero() {
        let mut incomplete = row(70, "proposal");
        incomplete.currency = None;
        let rows = vec![row(20, "proposal"), incomplete];
        let metrics = summarize_forecast(&rows, &|deal| {
            deal.probability
                .map(|probability| f64::from(probability) / 100.0)
        });

        assert_eq!(metrics.open_count, 2);
        assert_eq!(metrics.forecast, ForecastSum::Unavailable);
        assert_eq!(metrics.confidence_percent(), None);
    }
}
