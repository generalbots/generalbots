//! Read-only revenue question answer (#4300). No records are written and
//! missing authorized values stay unresolved instead of becoming zero.

use super::money::{money_value, normalize_currency, parse_money_minor};
use super::types::*;
use chrono::{DateTime, Utc};

pub(crate) fn read_only_revenue_answer(
    query: &RevenueQuery,
    _now: DateTime<Utc>,
) -> RevenueReadResponse {
    let currency = normalize_currency(query.currency.as_deref().unwrap_or("BRL"));
    let metric = super::money::canonical_metric(query.metric.as_deref());
    let baseline = query
        .baseline_amount
        .as_deref()
        .and_then(|raw| parse_money_minor(raw, &currency).ok())
        .map(|minor| money_value(minor, &currency));
    let actual = query
        .actual_amount
        .as_deref()
        .and_then(|raw| parse_money_minor(raw, &currency).ok())
        .map(|minor| money_value(minor, &currency));
    let mut unresolved = Vec::new();
    if baseline.is_none() && actual.is_none() {
        unresolved.push(UnresolvedInput {
            field: "revenue".to_string(),
            reason: "no_authorized_revenue_source".to_string(),
            material: true,
            question: "Connect a revenue source or confirm the period and metric; no value was invented."
                .to_string(),
            provisional_allowed: true,
        });
    }
    RevenueReadResponse {
        read_only: true,
        wrote_records: 0,
        question: query
            .question
            .clone()
            .unwrap_or_else(|| "quanto faturamos?".to_string()),
        metric,
        period: query.period.clone(),
        currency: Some(currency),
        baseline,
        actual,
        unresolved,
        deep_link: "app://goals?tab=growth-plan&mode=read-only".to_string(),
    }
}
