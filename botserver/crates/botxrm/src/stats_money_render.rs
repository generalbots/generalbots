//! #4405 — HTML fragments for currency-aware XRM summary cards and forecast.
//!
//! Server fragments carry the exact rounded amount and currency in data
//! attributes so the suite can reformat them for the active locale. Mixed
//! currency groups show their ISO codes; unavailable aggregates render an
//! em dash that is distinct from zero.

use bigdecimal::BigDecimal;

use crate::models::html_escape;
use crate::stats_money::{format_money_text, presentation_text, ForecastMetrics, ForecastSum, MoneySum};

fn money_span(amount: &BigDecimal, currency: &str, force_code: bool) -> String {
    let code = currency.trim().to_ascii_uppercase();
    let exact = presentation_text(amount, &code);
    let text = format_money_text(amount, &code, force_code);
    let display = if force_code {
        r#" data-money-display="code""#
    } else {
        ""
    };
    format!(
        r#"<span class="summary-amount" data-xrm-money data-money-amount="{amount}" data-money-currency="{currency}"{display}>{text}</span>"#,
        amount = html_escape(&exact),
        currency = html_escape(&code),
        display = display,
        text = html_escape(&text),
    )
}

pub(crate) fn render_unavailable() -> String {
    r#"<span class="summary-unavailable" data-money-unavailable="true" title="Unavailable" data-i18n-title="xrm-stats-unavailable" aria-label="Unavailable" data-i18n-aria-label="xrm-stats-unavailable">—</span>"#.to_string()
}

pub(crate) fn render_money_fragment(sum: &MoneySum) -> String {
    match sum {
        MoneySum::Unavailable => render_unavailable(),
        MoneySum::Complete(buckets) if buckets.is_empty() => {
            money_span(&BigDecimal::from(0), "USD", false)
        }
        MoneySum::Complete(buckets) => {
            let force_code = buckets.len() > 1;
            buckets
                .iter()
                .map(|bucket| money_span(&bucket.amount, &bucket.currency, force_code))
                .collect::<Vec<String>>()
                .join(" · ")
        }
    }
}

pub(crate) fn render_forecast_fragment(metrics: &ForecastMetrics) -> String {
    let (weighted, pipeline, confidence) = match &metrics.forecast {
        ForecastSum::Unavailable => (
            render_unavailable(),
            render_unavailable(),
            metrics.confidence_percent(),
        ),
        ForecastSum::Complete(buckets) if buckets.is_empty() => {
            let zero = BigDecimal::from(0);
            (
                money_span(&zero, "USD", false),
                money_span(&zero, "USD", false),
                metrics.confidence_percent(),
            )
        }
        ForecastSum::Complete(buckets) => {
            let force_code = buckets.len() > 1;
            let weighted = buckets
                .iter()
                .map(|bucket| money_span(&bucket.weighted, &bucket.currency, force_code))
                .collect::<Vec<String>>()
                .join(" · ");
            let pipeline = buckets
                .iter()
                .map(|bucket| money_span(&bucket.open_value, &bucket.currency, force_code))
                .collect::<Vec<String>>()
                .join(" · ");
            (weighted, pipeline, metrics.confidence_percent())
        }
    };
    let meta = match confidence {
        Some(percent) => format!(
            "{} open · {} pipeline · {:.0}% confidence",
            metrics.open_count, pipeline, percent
        ),
        None => format!("{} open · {} pipeline", metrics.open_count, pipeline),
    };
    format!(
        r#"<div class="report-card"><div class="report-label">Weighted forecast</div><div class="report-value">{weighted}</div><div class="report-meta">{meta}</div></div>"#
    )
}
