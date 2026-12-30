//! Decimal money, localized percentage and revenue-baseline rules (#4296,
//! #4300). No `f64` touches a monetary result: amounts are parsed and rounded
//! to the currency's minor unit with half-up rounding, and target windows are
//! compared like-for-like.

use super::types::*;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use std::collections::BTreeMap;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoneyRuleError {
    InvalidAmount(String),
    InvalidPercent(String),
    InvalidExchangeRate(String),
    UnsupportedCurrency(String),
    MixedCurrency { expected: String, found: String },
    NegativeBase,
    ZeroBase,
}

impl std::fmt::Display for MoneyRuleError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAmount(value) => write!(formatter, "invalid_amount:{value}"),
            Self::InvalidPercent(value) => write!(formatter, "invalid_percent:{value}"),
            Self::InvalidExchangeRate(value) => {
                write!(formatter, "invalid_exchange_rate:{value}")
            }
            Self::UnsupportedCurrency(value) => write!(formatter, "unsupported_currency:{value}"),
            Self::MixedCurrency { expected, found } => {
                write!(formatter, "mixed_currency:{expected}:{found}")
            }
            Self::NegativeBase => formatter.write_str("negative_baseline"),
            Self::ZeroBase => formatter.write_str("zero_baseline"),
        }
    }
}

impl std::error::Error for MoneyRuleError {}

pub fn normalize_currency(currency: &str) -> String {
    currency.trim().to_ascii_uppercase()
}

pub fn currency_exponent(currency: &str) -> Option<u32> {
    let code = normalize_currency(currency);
    match code.as_str() {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG"
        | "RWF" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => Some(0),
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => Some(3),
        "AED" | "ARS" | "AUD" | "BGN" | "BRL" | "CAD" | "CHF" | "CNY" | "COP"
        | "CZK" | "DKK" | "EGP" | "EUR" | "GBP" | "HKD" | "HUF" | "IDR" | "ILS"
        | "INR" | "KES" | "MXN" | "MYR" | "NGN" | "NOK" | "NZD" | "PEN" | "PHP"
        | "PKR" | "PLN" | "QAR" | "RON" | "SAR" | "SEK" | "SGD" | "THB" | "TRY"
        | "TWD" | "USD" | "ZAR" => Some(2),
        _ => None,
    }
}

/// Normalizes a localized decimal string: `30,0%` → `30.0`, `1.234,56` →
/// `1234.56`, `1,234.56` → `1234.56`, strips `%`, spaces and thousands
/// separators.
pub fn normalize_decimal_text(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_end_matches('%')
        .trim()
        .replace('\u{00a0}', "")
        .replace(' ', "");
    if trimmed.is_empty() {
        return trimmed;
    }
    let last_comma = trimmed.rfind(',');
    let last_dot = trimmed.rfind('.');
    match (last_comma, last_dot) {
        (Some(comma), Some(dot)) if comma > dot => {
            // pt-BR / de style: 1.234,56
            trimmed.replace('.', "").replace(',', ".")
        }
        (Some(_), Some(_)) => {
            // en style: 1,234.56
            trimmed.replace(',', "")
        }
        (Some(_), None) => normalize_single_separator(&trimmed, ','),
        (None, Some(_)) => normalize_single_separator(&trimmed, '.'),
        (None, None) => trimmed,
    }
}

fn normalize_single_separator(text: &str, separator: char) -> String {
    if text.matches(separator).count() > 1 {
        // Repeated separators are grouping separators: 10,000,000 / 10.000.000.
        return text.replace(separator, "");
    }
    if separator == ',' {
        // A single comma is the decimal separator in pt-BR input: 30,0.
        return text.replace(',', ".");
    }
    text.to_string()
}

fn pow10(power: u32) -> Result<i128, MoneyRuleError> {
    if power > 30 {
        return Err(MoneyRuleError::InvalidAmount("scale".to_string()));
    }
    let mut value: i128 = 1;
    for _ in 0..power {
        value = value
            .checked_mul(10)
            .ok_or_else(|| MoneyRuleError::InvalidAmount("overflow".to_string()))?;
    }
    Ok(value)
}

fn parse_scaled(raw: &str) -> Result<(i128, u32, bool), MoneyRuleError> {
    let text = normalize_decimal_text(raw);
    if text.is_empty() {
        return Err(MoneyRuleError::InvalidAmount(raw.to_string()));
    }
    let (negative, unsigned) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text.as_str())
    };
    let mut digits = String::with_capacity(unsigned.len());
    let mut scale = 0_u32;
    let mut seen_dot = false;
    for character in unsigned.chars() {
        match character {
            '.' if !seen_dot => seen_dot = true,
            '0'..='9' => {
                digits.push(character);
                if seen_dot {
                    scale = scale
                        .checked_add(1)
                        .ok_or_else(|| MoneyRuleError::InvalidAmount(raw.to_string()))?;
                }
            }
            _ => return Err(MoneyRuleError::InvalidAmount(raw.to_string())),
        }
    }
    if digits.is_empty() || scale > 18 {
        return Err(MoneyRuleError::InvalidAmount(raw.to_string()));
    }
    let value = digits
        .parse::<i128>()
        .map_err(|_| MoneyRuleError::InvalidAmount(raw.to_string()))?;
    Ok((value, scale, negative))
}

pub fn parse_money_minor(raw: &str, currency: &str) -> Result<i64, MoneyRuleError> {
    let exponent = currency_exponent(currency)
        .ok_or_else(|| MoneyRuleError::UnsupportedCurrency(currency.to_string()))?;
    let (digits, scale, negative) = parse_scaled(raw)?;
    let minor = if scale <= exponent {
        let factor = pow10(exponent - scale)?;
        digits
            .checked_mul(factor)
            .ok_or_else(|| MoneyRuleError::InvalidAmount(raw.to_string()))?
    } else {
        let divisor = pow10(scale - exponent)?;
        let quotient = digits / divisor;
        let remainder = digits % divisor;
        if remainder
            .checked_mul(2)
            .map(|doubled| doubled >= divisor)
            .unwrap_or(false)
        {
            quotient + 1
        } else {
            quotient
        }
    };
    let signed = if negative { -minor } else { minor };
    i64::try_from(signed).map_err(|_| MoneyRuleError::InvalidAmount(raw.to_string()))
}

pub fn round_bigdecimal_minor(
    amount: &BigDecimal,
    currency: &str,
) -> Result<i64, MoneyRuleError> {
    let exponent = currency_exponent(currency)
        .ok_or_else(|| MoneyRuleError::UnsupportedCurrency(currency.to_string()))?;
    let text = amount.to_string();
    let (digits, scale, negative) = parse_scaled(&text)?;
    let minor = if scale <= exponent {
        digits
            .checked_mul(pow10(exponent - scale)?)
            .ok_or_else(|| MoneyRuleError::InvalidAmount(text.clone()))?
    } else {
        let divisor = pow10(scale - exponent)?;
        let quotient = digits / divisor;
        let remainder = digits % divisor;
        if remainder.saturating_mul(2) >= divisor {
            quotient + 1
        } else {
            quotient
        }
    };
    let signed = if negative { -minor } else { minor };
    i64::try_from(signed).map_err(|_| MoneyRuleError::InvalidAmount(text))
}

pub fn format_minor(amount_minor: i64, currency: &str) -> String {
    let exponent = currency_exponent(currency).unwrap_or(2) as usize;
    let negative = amount_minor < 0;
    let magnitude = amount_minor.unsigned_abs().to_string();
    let digits = if exponent == 0 {
        magnitude
    } else if magnitude.len() <= exponent {
        format!("{}{}", "0".repeat(exponent + 1 - magnitude.len()), magnitude)
    } else {
        magnitude
    };
    if exponent == 0 {
        return format!("{}{}", if negative { "-" } else { "" }, digits);
    }
    let split = digits.len() - exponent;
    format!(
        "{}{}.{}",
        if negative { "-" } else { "" },
        &digits[..split],
        &digits[split..]
    )
}

pub fn money_value(amount_minor: i64, currency: &str) -> MoneyValue {
    MoneyValue {
        amount: format_minor(amount_minor, currency),
        currency: normalize_currency(currency),
        minor_units: amount_minor,
    }
}

pub fn parse_percent(raw: &str) -> Result<BigDecimal, MoneyRuleError> {
    let normalized = normalize_decimal_text(raw);
    let value = BigDecimal::from_str(&normalized)
        .map_err(|_| MoneyRuleError::InvalidPercent(raw.to_string()))?;
    if value < BigDecimal::from(0) || value > BigDecimal::from(10_000) {
        return Err(MoneyRuleError::InvalidPercent(raw.to_string()));
    }
    Ok(value.normalized())
}

pub fn format_percent(value: &BigDecimal) -> String {
    let text = value.normalized().to_string();
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}

pub fn parse_exchange_rate(raw: &str) -> Result<BigDecimal, MoneyRuleError> {
    let normalized = normalize_decimal_text(raw);
    let value = BigDecimal::from_str(&normalized)
        .map_err(|_| MoneyRuleError::InvalidExchangeRate(raw.to_string()))?;
    if value <= BigDecimal::from(0) {
        return Err(MoneyRuleError::InvalidExchangeRate(raw.to_string()));
    }
    Ok(value.normalized())
}

fn convert_minor(
    value_minor: i64,
    from_currency: &str,
    rate: &BigDecimal,
    to_currency: &str,
) -> Result<i64, MoneyRuleError> {
    let source_text = format_minor(value_minor, from_currency);
    let source = BigDecimal::from_str(&source_text)
        .map_err(|_| MoneyRuleError::InvalidAmount(source_text))?;
    let converted = source * rate;
    round_bigdecimal_minor(&converted, to_currency)
}

/// Manual source labels can embed private report references and amounts.
pub fn redact_revenue(revenue: &mut RevenueResolution) {
    revenue.finance_detail_restricted = true;
    revenue.authoritative_source = "restricted".to_string();
    revenue.source_ref = None;
    revenue.source_revision = None;
    revenue.baseline_provenance = None;
    revenue.annual_forecast = None;
    revenue.seasonality_assumption = None;
    revenue.equivalent_prior_year_window = None;
    revenue.historical_change_note = None;
    revenue.calculation = "finance detail hidden for this caller".to_string();
    for value in [
        revenue.baseline.as_mut(),
        revenue.absolute_target.as_mut(),
        revenue.incremental_delta.as_mut(),
    ]
    .into_iter()
    .flatten()
    {
        value.amount = "restricted".to_string();
        value.minor_units = 0;
    }
    revenue.source_warnings = vec!["financial_detail_restricted".to_string()];
}

fn shift_year(date: NaiveDate, years: i32) -> Option<NaiveDate> {
    let year = date.year().checked_add(years)?;
    let month = date.month();
    let mut day = date.day();
    loop {
        if let Some(shifted) = NaiveDate::from_ymd_opt(year, month, day) {
            return Some(shifted);
        }
        if day <= 1 {
            return None;
        }
        day -= 1;
    }
}

fn is_partial_year(start: Option<NaiveDate>, end: Option<NaiveDate>) -> bool {
    match (start, end) {
        (Some(start), Some(end)) => {
            !(start.month() == 1 && start.day() == 1 && end.month() == 12 && end.day() == 31)
        }
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrowthCalculation {
    pub base_minor: i64,
    pub target_minor: i64,
    pub delta_minor: i64,
    pub relative_change: String,
    pub calculation: String,
}

/// Multiplies a comparable base by `1 + rate/100` using decimal arithmetic and
/// explicit half-up rounding in the currency minor unit. The relative change is
/// stored separately from the absolute target and delta: `30` never becomes a
/// currency amount.
pub fn calculate_growth_target(
    base_minor: i64,
    relative_change_percent: &str,
    currency: &str,
) -> Result<GrowthCalculation, MoneyRuleError> {
    let currency = normalize_currency(currency);
    if currency_exponent(&currency).is_none() {
        return Err(MoneyRuleError::UnsupportedCurrency(currency));
    }
    if base_minor < 0 {
        return Err(MoneyRuleError::NegativeBase);
    }
    if base_minor == 0 {
        return Err(MoneyRuleError::ZeroBase);
    }
    let rate = parse_percent(relative_change_percent)?;
    let base_text = format_minor(base_minor, &currency);
    let base = BigDecimal::from_str(&base_text)
        .map_err(|_| MoneyRuleError::InvalidAmount(base_text.clone()))?;
    let factor = BigDecimal::from(1) + (&rate / BigDecimal::from(100));
    let target_decimal = &base * factor;
    let target_minor = round_bigdecimal_minor(&target_decimal, &currency)?;
    let delta_minor = target_minor
        .checked_sub(base_minor)
        .ok_or_else(|| MoneyRuleError::InvalidAmount(base_text.clone()))?;
    let calculation = format!(
        "{currency} {} x (1 + {} / 100) = {currency} {}; delta = {currency} {}",
        format_minor(base_minor, &currency),
        format_percent(&rate),
        format_minor(target_minor, &currency),
        format_minor(delta_minor, &currency)
    );
    Ok(GrowthCalculation {
        base_minor,
        target_minor,
        delta_minor,
        relative_change: format_percent(&rate),
        calculation,
    })
}

/// Growth rate of actual over comparable prior base, as a decimal percent with
/// at most two decimals.
pub fn growth_rate_percent(base_minor: i64, actual_minor: i64) -> BigDecimal {
    if base_minor <= 0 {
        return BigDecimal::from(0);
    }
    let numerator = (BigDecimal::from(actual_minor) - BigDecimal::from(base_minor)) * BigDecimal::from(100);
    let raw = numerator / BigDecimal::from(base_minor);
    round_decimal_places(&raw, 2)
}

pub fn round_decimal_places(value: &BigDecimal, places: i64) -> BigDecimal {
    // Division can yield more than the money parser's 18 fractional digits.
    value.with_scale_round(places.max(0), bigdecimal::RoundingMode::HalfUp)
}

pub fn percent_reached(incremental_ambition_minor: i64, incremental_reached_minor: i64) -> BigDecimal {
    if incremental_ambition_minor <= 0 {
        return BigDecimal::from(0);
    }
    let ratio = BigDecimal::from(incremental_reached_minor)
        * BigDecimal::from(100)
        / BigDecimal::from(incremental_ambition_minor);
    round_decimal_places(&ratio, 2)
}

/// How many days old a source reading is compared with the configured
/// freshness bound. Missing `as_of` is unknown, never falsely fresh.
pub fn source_freshness(
    as_of: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    stale_after_hours: Option<i64>,
) -> (bool, Option<String>, Option<DateTime<Utc>>) {
    let limit = stale_after_hours
        .unwrap_or(DEFAULT_STALE_AFTER_HOURS)
        .max(1);
    match as_of {
        None => (
            false,
            Some("source_as_of_unknown".to_string()),
            None,
        ),
        Some(at) => {
            let age = now.signed_duration_since(at);
            if age < Duration::zero() || Duration::try_hours(limit).is_none_or(|bound| age > bound) {
                (
                    false,
                    Some(format!("source_stale:last_verified_at={}", at.to_rfc3339())),
                    Some(at),
                )
            } else {
                (true, None, Some(at))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventTotals {
    pub total_minor: i64,
    pub refunds_minor: i64,
    pub reversals_minor: i64,
    pub duplicate_ids_ignored: Vec<String>,
    pub currency: String,
}

/// Sums sale events and subtracts refunds, credit notes and reversals. The event
/// id is the idempotency key: applying the same credit note twice counts once.
pub fn reconcile_revenue_events(
    events: &[RevenueEvent],
    currency: &str,
) -> Result<EventTotals, MoneyRuleError> {
    let expected = normalize_currency(currency);
    let mut seen = BTreeMap::new();
    let overflow = || MoneyRuleError::InvalidAmount("ledger overflow".to_string());
    let mut duplicates = Vec::new();
    let mut total_minor: i64 = 0;
    let mut refunds_minor: i64 = 0;
    let mut reversals_minor: i64 = 0;
    for event in events {
        let event_currency = normalize_currency(
            event.currency.as_deref().unwrap_or(expected.as_str()),
        );
        if event_currency != expected {
            return Err(MoneyRuleError::MixedCurrency {
                expected,
                found: event_currency,
            });
        }
        let event_id = event.id.trim().to_string();
        if event_id.is_empty() {
            return Err(MoneyRuleError::InvalidAmount("missing event id".to_string()));
        }
        let raw = parse_money_minor(&event.amount, &expected)?;
        let amount = match event.kind {
            RevenueEventKind::Adjustment => raw,
            RevenueEventKind::Invoice if raw < 0 => {
                return Err(MoneyRuleError::InvalidAmount("negative invoice".into()));
            }
            _ => raw.checked_abs().ok_or_else(overflow)?,
        };
        let entry = (&event.kind, amount, event.occurred_on, event.unit_id, &event.source);
        if let Some(previous) = seen.insert(event_id, entry) {
            if previous != entry {
                return Err(MoneyRuleError::InvalidAmount("conflicting duplicate event".into()));
            }
            duplicates.push(event.id.clone());
            continue;
        }
        let signed = match event.kind {
            RevenueEventKind::Invoice | RevenueEventKind::Adjustment => amount,
            RevenueEventKind::Refund | RevenueEventKind::CreditNote => {
                refunds_minor = refunds_minor.checked_add(amount).ok_or_else(overflow)?;
                -amount
            }
            RevenueEventKind::Reversal => {
                reversals_minor = reversals_minor.checked_add(amount).ok_or_else(overflow)?;
                -amount
            }
        };
        total_minor = total_minor.checked_add(signed).ok_or_else(overflow)?;
    }
    Ok(EventTotals {
        total_minor,
        refunds_minor,
        reversals_minor,
        duplicate_ids_ignored: duplicates,
        currency: expected,
    })
}

pub fn default_metric() -> String {
    "net_invoiced_revenue".to_string()
}

pub fn metric_label(metric: &str) -> String {
    match metric {
        "net_invoiced_revenue" | "invoiced_sales" | "faturamento" | "revenue" => {
            "net invoiced revenue".to_string()
        }
        "recognized_revenue" => "recognized revenue (accrual)".to_string(),
        "collected_cash" => "collected cash".to_string(),
        "pipeline" | "bookings" => "bookings / qualified pipeline (leading indicator)".to_string(),
        other => other.to_string(),
    }
}

pub fn canonical_metric(raw: Option<&str>) -> String {
    let value = raw.unwrap_or("faturamento").trim().to_ascii_lowercase();
    if value.is_empty()
        || value.contains("faturament")
        || value == "revenue"
        || value == "sales"
        || value.contains("invoiced")
    {
        "net_invoiced_revenue".to_string()
    } else if value.contains("recognized") || value.contains("accrual") {
        "recognized_revenue".to_string()
    } else if value.contains("cash") || value.contains("caixa") || value.contains("collected") {
        "collected_cash".to_string()
    } else if value.contains("pipeline") || value.contains("booking") || value.contains("funil") {
        "pipeline".to_string()
    } else {
        value
    }
}

/// Resolves the revenue definition before any target is shown. Missing
/// baseline, mixed currencies, stale data and incomplete imports stay visible.
pub fn resolve_revenue(
    input: &RevenueInput,
    baseline_hint: Option<&RevenueBaselineInput>,
    metric_hint: Option<&str>,
    period_hint: Option<&str>,
    currency_hint: Option<&str>,
    relative_change_percent: Option<&str>,
    target_period: Option<&str>,
    restricted: bool,
    now: DateTime<Utc>,
) -> RevenueResolution {
    let restricted = restricted || input.restricted_finance_detail.unwrap_or(false);
    let baseline_input = input.baseline.as_ref().or(baseline_hint);
    let metric = canonical_metric(
        input
            .metric
            .as_deref()
            .or(metric_hint)
            .or_else(|| baseline_input.and_then(|b| b.metric.as_deref())),
    );
    let explicit_currency = input
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            currency_hint
                .map(str::trim)
                .filter(|value| !value.is_empty())
        });
    let baseline_currency = baseline_input
        .and_then(|b| b.currency.as_deref())
        .map(normalize_currency)
        .filter(|value| !value.is_empty());
    let baseline_target_currency = baseline_input
        .and_then(|b| b.target_currency.as_deref())
        .map(normalize_currency)
        .filter(|value| !value.is_empty());
    let currency = normalize_currency(
        explicit_currency
            .or(baseline_target_currency.as_deref())
            .or(baseline_currency.as_deref())
            .unwrap_or("BRL"),
    );
    let mut unresolved: Vec<UnresolvedInput> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut source_kind = input
        .source_kind
        .as_deref()
        .or_else(|| baseline_input.and_then(|b| b.source_kind.as_deref()))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unconnected")
        .to_ascii_lowercase();
    let source_ref = input
        .source_ref
        .clone()
        .or_else(|| baseline_input.and_then(|b| b.source_ref.clone()));
    let source_revision = input
        .source_revision
        .clone()
        .or_else(|| baseline_input.and_then(|b| b.source_revision.clone()));
    let as_of = input
        .as_of
        .or_else(|| baseline_input.and_then(|b| b.as_of));
    let baseline_raw = input
        .baseline_amount
        .as_deref()
        .or_else(|| baseline_input.and_then(|b| b.amount.as_deref()))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut baseline_minor: Option<i64> = None;
    let mut baseline_provenance: Option<String> = None;
    let mut provisional = false;
    let mut mixed_currency_blocked = false;

    let currency_supported = currency_exponent(&currency).is_some();
    if !currency_supported {
        mixed_currency_blocked = true;
        unresolved.push(UnresolvedInput {
            field: "currency".to_string(),
            reason: "unsupported_currency".to_string(),
            material: true,
            question: "Which supported currency should the plan use?".to_string(),
            provisional_allowed: false,
        });
        warnings.push("unsupported_currency".to_string());
    }
    if let Some(target) = baseline_target_currency.as_deref() {
        if target != currency {
            mixed_currency_blocked = true;
            unresolved.push(UnresolvedInput {
                field: "currency".to_string(),
                reason: "mixed_currency_needs_conversion".to_string(),
                material: true,
                question: "Confirm which currency the target and baseline should use.".to_string(),
                provisional_allowed: false,
            });
            warnings.push(format!(
                "mixed_currency:target_currency={target},requested={currency}"
            ));
        }
    }

    let mut event_totals: Option<EventTotals> = None;
    if !input.events.is_empty() && currency_supported {
        match reconcile_revenue_events(&input.events, &currency) {
            Ok(totals) => {
                if !totals.duplicate_ids_ignored.is_empty() {
                    warnings.push(format!(
                        "duplicate_events_ignored:{}",
                        totals.duplicate_ids_ignored.len()
                    ));
                }
                if totals.refunds_minor != 0 {
                    warnings.push(format!(
                        "refunds_applied:{} {}",
                        format_minor(totals.refunds_minor, &currency),
                        currency
                    ));
                }
                if totals.reversals_minor != 0 {
                    warnings.push(format!(
                        "reversals_applied:{} {}",
                        format_minor(totals.reversals_minor, &currency),
                        currency
                    ));
                }
                event_totals = Some(totals);
            }
            Err(MoneyRuleError::MixedCurrency { expected, found }) => {
                mixed_currency_blocked = true;
                unresolved.push(UnresolvedInput {
                    field: "events".to_string(),
                    reason: format!("mixed_currency:{expected}:{found}"),
                    material: true,
                    question: format!(
                        "Invoice events include {found}; convert or filter them to {expected} before comparing periods."
                    ),
                    provisional_allowed: false,
                });
                warnings.push(format!(
                    "mixed_currency:event={found},expected={expected}"
                ));
            }
            Err(error) => {
                unresolved.push(UnresolvedInput {
                    field: "events".to_string(),
                    reason: error.to_string(),
                    material: true,
                    question: "Correct the revenue event ledger before using it as the baseline."
                        .to_string(),
                    provisional_allowed: true,
                });
                warnings.push(format!("invalid_events:{error}"));
            }
        }
    }

    if let Some(totals) = event_totals.as_ref() {
        baseline_minor = Some(totals.total_minor);
        if source_kind == "unconnected" {
            source_kind = "event_ledger".to_string();
        }
        baseline_provenance = Some(format!("{} events", input.events.len()));
        if baseline_raw.is_some() {
            warnings.push("baseline_computed_from_reconciled_events".to_string());
        }
    } else if !input.events.is_empty() {
        // Never fall back to a caller-supplied aggregate after a ledger error.
        provisional = true;
    } else if let Some(raw) = baseline_raw {
        if currency_supported {
            let baseline_currency = baseline_currency.clone().unwrap_or_else(|| currency.clone());
            let parsed: Result<i64, (String, String)> = if baseline_currency == currency {
                parse_money_minor(raw, &currency).map_err(|error| {
                    (
                        error.to_string(),
                        "Provide the verified baseline amount as a decimal.".to_string(),
                    )
                })
            } else {
                match baseline_input.and_then(|b| b.exchange_rate.as_deref()) {
                    Some(rate_raw) => match parse_exchange_rate(rate_raw) {
                        Ok(rate_value) => match parse_money_minor(raw, &baseline_currency) {
                            Ok(value) => convert_minor(
                                value,
                                &baseline_currency,
                                &rate_value,
                                &currency,
                            )
                            .map_err(|error| {
                                (
                                    error.to_string(),
                                    "Confirm the currency conversion rate and rounding."
                                        .to_string(),
                                )
                            })
                            .map(|converted| {
                                warnings.push(format!(
                                    "converted:{baseline_currency}->{currency}@{}",
                                    format_percent(&rate_value)
                                ));
                                converted
                            }),
                            Err(error) => Err((
                                error.to_string(),
                                "Provide the verified baseline amount as a decimal.".to_string(),
                            )),
                        },
                        Err(_) => Err((
                            "invalid_exchange_rate".to_string(),
                            "Confirm the positive exchange rate from baseline currency to target currency."
                                .to_string(),
                        )),
                    },
                    None => Err((
                        "mixed_currency_needs_conversion".to_string(),
                        "Confirm the currency conversion rate before comparing periods.".to_string(),
                    )),
                }
            };
            match parsed {
                Ok(value) => {
                    baseline_minor = Some(value);
                    if baseline_input.is_some() {
                        let kind = source_kind.as_str();
                        if kind == "manual" || kind == "unconnected" {
                            let provenance = baseline_input
                                .and_then(|b| b.manual_provenance.as_deref())
                                .map(str::trim)
                                .filter(|value| !value.is_empty());
                            match provenance {
                                Some(provenance) => {
                                    baseline_provenance = Some(provenance.to_string());
                                    let verified = baseline_input
                                        .and_then(|b| b.verified)
                                        .unwrap_or(false);
                                    if !verified || source_revision.as_deref().is_none_or(|v| v.trim().is_empty()) {
                                        provisional = true;
                                        warnings.push("manual_baseline_unverified".to_string());
                                    }
                                }
                                None => {
                                    provisional = true;
                                    unresolved.push(UnresolvedInput {
                                        field: "baseline_provenance".to_string(),
                                        reason: "manual_baseline_needs_provenance".to_string(),
                                        material: true,
                                        question: "Who confirmed this baseline and from which report?"
                                            .to_string(),
                                        provisional_allowed: true,
                                    });
                                }
                            }
                        } else if let Some(reference) = source_ref
                            .as_deref()
                            .or(source_revision.as_deref())
                        {
                            baseline_provenance = Some(reference.to_string());
                        }
                    }
                }
                Err((reason, question)) => {
                    provisional = true;
                    if reason == "mixed_currency_needs_conversion"
                        || reason == "invalid_exchange_rate"
                        || reason.starts_with("unsupported_currency")
                        || reason.starts_with("mixed_currency")
                    {
                        mixed_currency_blocked = true;
                        warnings.push(reason.clone());
                    }
                    unresolved.push(UnresolvedInput {
                        field: if reason.contains("currency") || reason.contains("exchange_rate") {
                            "currency".to_string()
                        } else {
                            "baseline".to_string()
                        },
                        reason,
                        material: true,
                        question,
                        provisional_allowed: true,
                    });
                }
            }
        }
    } else {
        provisional = true;
        unresolved.push(UnresolvedInput {
            field: "baseline".to_string(),
            reason: "baseline_missing".to_string(),
            material: true,
            question: "What is the verified revenue baseline for the comparison period?".to_string(),
            provisional_allowed: true,
        });
    }

    if baseline_minor.is_some()
        && baseline_input.is_none()
        && matches!(source_kind.as_str(), "manual" | "unconnected")
    {
        provisional = true;
        unresolved.push(UnresolvedInput {
            field: "baseline_provenance".to_string(),
            reason: "manual_baseline_needs_provenance".to_string(),
            material: true,
            question: "Who confirmed this baseline and from which report?".to_string(),
            provisional_allowed: true,
        });
    }
    if let Some(baseline) = baseline_input {
        if baseline.incomplete_import.unwrap_or(false) || baseline.period_complete == Some(false) {
            provisional = true;
            warnings.push("incomplete_import".to_string());
            unresolved.push(UnresolvedInput {
                field: "baseline".to_string(),
                reason: "incomplete_import".to_string(),
                material: true,
                question: "Import the remaining invoices or confirm the partial base.".to_string(),
                provisional_allowed: true,
            });
        }
        if let Some(rows) = baseline.duplicate_import_rows {
            if rows > 0 {
                // An aggregate has no invoice IDs to deduplicate here.
                provisional = true;
                warnings.push(format!("duplicate_import_rows:{rows}"));
                unresolved.push(UnresolvedInput {
                    field: "baseline".to_string(),
                    reason: "duplicate_import_rows".to_string(),
                    material: true,
                    question: "Confirm a deduplicated baseline before approval.".to_string(),
                    provisional_allowed: false,
                });
            }
        }
    }

    if mixed_currency_blocked {
        provisional = true;
        baseline_minor = None;
        baseline_provenance = None;
    }

    let relative_raw = relative_change_percent
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let relative = match relative_raw {
        Some(raw) => match parse_percent(raw) {
            Ok(value) => Some(format_percent(&value)),
            Err(error) => {
                provisional = true;
                unresolved.push(UnresolvedInput {
                    field: "relative_change_percent".to_string(),
                    reason: error.to_string(),
                    material: true,
                    question: "What growth percentage should the plan target?".to_string(),
                    provisional_allowed: false,
                });
                None
            }
        },
        None => {
            unresolved.push(UnresolvedInput {
                field: "relative_change_percent".to_string(),
                reason: "growth_rate_missing".to_string(),
                material: true,
                question: "What growth percentage should the plan target?".to_string(),
                provisional_allowed: false,
            });
            None
        }
    };

    let baseline_value = baseline_minor.map(|minor| money_value(minor, &currency));
    let mut target_value: Option<MoneyValue> = None;
    let mut delta_value: Option<MoneyValue> = None;
    let mut calculation = "baseline pending; no target calculated".to_string();
    let mut requires_absolute_target = false;
    if let (Some(base), Some(rate)) = (baseline_minor, relative.as_deref()) {
        if base < 0 {
            requires_absolute_target = true;
            unresolved.push(UnresolvedInput {
                field: "target".to_string(),
                reason: "negative_baseline_needs_absolute_target".to_string(),
                material: true,
                question: "A negative base cannot be grown by a percentage; what absolute target applies?"
                    .to_string(),
                provisional_allowed: false,
            });
            calculation = "negative baseline; percentage growth rule does not apply".to_string();
        } else if base == 0 {
            requires_absolute_target = true;
            unresolved.push(UnresolvedInput {
                field: "target".to_string(),
                reason: "zero_baseline_needs_absolute_target".to_string(),
                material: true,
                question: "A zero base cannot grow by a percentage; what absolute target applies?"
                    .to_string(),
                provisional_allowed: false,
            });
            calculation = "zero baseline; absolute target required".to_string();
        } else {
            match calculate_growth_target(base, rate, &currency) {
                Ok(growth) => {
                    target_value = Some(money_value(growth.target_minor, &currency));
                    delta_value = Some(money_value(growth.delta_minor, &currency));
                    calculation = growth.calculation;
                }
                Err(error) => {
                    unresolved.push(UnresolvedInput {
                        field: "target".to_string(),
                        reason: error.to_string(),
                        material: true,
                        question: "Confirm the growth rule and currency.".to_string(),
                        provisional_allowed: true,
                    });
                }
            }
        }
    }
    if requires_absolute_target {
        provisional = true;
    }

    let target_period_text = input
        .period
        .clone()
        .or_else(|| target_period.map(str::to_string));
    let comparison_period_text = input
        .comparison_period
        .clone()
        .or_else(|| period_hint.map(str::to_string));
    let explicit_baseline_start = input
        .baseline_period_start
        .or_else(|| baseline_input.and_then(|b| b.as_of_period_start));
    let explicit_baseline_end = input
        .baseline_period_end
        .or_else(|| baseline_input.and_then(|b| b.as_of_period_end));
    let (parsed_target_start, parsed_target_end) =
        super::compose::parse_period_window(target_period_text.as_deref());
    let (parsed_comparison_start, parsed_comparison_end) =
        super::compose::parse_period_window(comparison_period_text.as_deref());
    let target_window_start = input.target_period_start.or(parsed_target_start);
    let target_window_end = input.target_period_end.or(parsed_target_end);
    let mut baseline_window_start = explicit_baseline_start.or(parsed_comparison_start);
    let mut baseline_window_end = explicit_baseline_end.or(parsed_comparison_end);
    if comparison_period_text.is_none() && baseline_window_start.is_none() && baseline_window_end.is_none() {
        if let (Some(start), Some(end)) = (target_window_start, target_window_end) {
            baseline_window_start = shift_year(start, -1);
            baseline_window_end = shift_year(end, -1);
            warnings.push("baseline_window_assumed_prior_year".to_string());
        }
    }
    let missing_window = target_window_start.is_none() || target_window_end.is_none()
        || baseline_window_start.is_none() || baseline_window_end.is_none()
        || (comparison_period_text.is_none() && explicit_baseline_start.is_none());
    let conflicting_window = [
        (baseline_input.and_then(|b| b.as_of_period_start), input.baseline_period_start),
        (baseline_input.and_then(|b| b.as_of_period_end), input.baseline_period_end),
        (explicit_baseline_start, parsed_comparison_start),
        (explicit_baseline_end, parsed_comparison_end),
        (input.target_period_start, parsed_target_start),
        (input.target_period_end, parsed_target_end),
    ].iter().any(|(explicit, parsed)| explicit.is_some() && parsed.is_some() && explicit != parsed);
    let wrong_measure = !matches!(metric.as_str(),
        "net_invoiced_revenue" | "recognized_revenue" | "collected_cash")
        || baseline_input.is_some_and(|base| {
        base.metric.as_deref().is_some_and(|name| canonical_metric(Some(name)) != metric)
            || (metric == "net_invoiced_revenue"
                && base.gross_or_net.as_deref().is_some_and(|kind| !kind.trim().eq_ignore_ascii_case("net")))
    });
    let outside_period = input.events.iter().any(|event| event.occurred_on.is_some_and(|date| {
        baseline_window_start.is_some_and(|start| date < start)
            || baseline_window_end.is_some_and(|end| date > end)
    }));
    for (blocked, field, reason, question) in [
        (baseline_raw.is_some() && baseline_currency.is_none() && explicit_currency.is_none(),
         "currency", "currency_missing", "Which currency does the baseline use?"),
        (missing_window || conflicting_window, "comparison_period", "comparison_window_unconfirmed",
         "Which comparable baseline and target dates should be used?"),
        (wrong_measure, "metric", "baseline_metric_mismatch",
         "Which measure should both the report and target use?"),
        (outside_period, "events", "events_outside_comparison_period",
         "Which invoices belong to the comparison period?"),
    ] {
        if blocked && baseline_minor.is_some() {
            provisional = true;
            target_value = None;
            delta_value = None;
            calculation = "baseline definition requires review".to_string();
            unresolved.push(UnresolvedInput {
                field: field.into(), reason: reason.into(), material: true,
                question: question.into(), provisional_allowed: false,
            });
        }
    }
    let partial_period = input.partial_period.unwrap_or(false)
        || is_partial_year(target_window_start, target_window_end)
        || is_partial_year(baseline_window_start, baseline_window_end);
    if let (Some(start), Some(end), Some(base_start), Some(base_end)) =
        (target_window_start, target_window_end, baseline_window_start, baseline_window_end)
    {
        if start > end || base_start > base_end || base_end >= start
            || shift_year(start, base_start.year() - start.year()) != Some(base_start)
            || shift_year(end, base_start.year() - start.year()) != Some(base_end)
        {
            provisional = true;
            target_value = None;
            delta_value = None;
            calculation = "comparison period requires review".to_string();
            unresolved.push(UnresolvedInput {
                field: "comparison_period".to_string(),
                reason: "incomparable_windows".to_string(),
                material: true,
                question: "Which earlier period covers the same calendar window?".to_string(),
                provisional_allowed: false,
            });
        }
    }
    let seasonality_assumption = input
        .seasonality_assumption
        .clone()
        .or_else(|| baseline_input.and_then(|b| b.seasonality_assumption.clone()))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let annual_forecast = input.annual_forecast.as_deref()
        .filter(|raw| !raw.trim().is_empty())
        .and_then(|raw| match parse_money_minor(raw, &currency) {
            Ok(value) => Some(format_minor(value, &currency)),
            Err(_) => {
                provisional = true;
                warnings.push("invalid_annual_forecast".into());
                None
            }
        });
    if partial_period {
        warnings.push("partial_period_compares_same_elapsed_window".to_string());
        if annual_forecast.is_none() {
            warnings.push("annual_forecast_missing".to_string());
            unresolved.push(UnresolvedInput {
                field: "annual_forecast".to_string(),
                reason: "annual_forecast_missing".to_string(),
                material: false,
                question: "What separate annual forecast should accompany this partial-period plan?"
                    .to_string(),
                provisional_allowed: true,
            });
        }
        if seasonality_assumption.is_none() {
            warnings.push("seasonality_assumption_missing".to_string());
            unresolved.push(UnresolvedInput {
                field: "seasonality_assumption".to_string(),
                reason: "seasonality_not_disclosed".to_string(),
                material: false,
                question: "Which seasonality assumption supports comparing the partial period?"
                    .to_string(),
                provisional_allowed: true,
            });
        }
    }
    let equivalent_prior_year_window = if partial_period {
        match (target_window_start, target_window_end) {
            (Some(start), Some(end)) => shift_year(start, -1)
                .zip(shift_year(end, -1))
                .map(|(start, end)| format!("{start}..{end} prior-year equivalent")),
            _ => baseline_window_start
                .zip(baseline_window_end)
                .map(|(start, end)| format!("{start}..{end} prior-year comparable window")),
        }
    } else {
        None
    };

    let (fresh, stale_warning, last_verified_at) =
        source_freshness(as_of, now, input.stale_after_hours);
    if !fresh {
        if let Some(warning) = stale_warning.as_ref() {
            warnings.push(warning.clone());
        }
        provisional = true;
        unresolved.push(UnresolvedInput {
            field: "as_of".to_string(),
            reason: if as_of.is_some() {
                "source_stale".to_string()
            } else {
                "source_as_of_unknown".to_string()
            },
            material: true,
            question: if as_of.is_some() {
                "Refresh the revenue source or confirm the stale reading before publishing."
                    .to_string()
            } else {
                "Confirm the as-of time and source revision for the revenue baseline.".to_string()
            },
            provisional_allowed: true,
        });
    }

    let gross_or_net = baseline_input
        .and_then(|b| b.gross_or_net.as_deref())
        .unwrap_or("net")
        .to_string();
    let includes_cancellations = baseline_input
        .and_then(|b| b.includes_cancellations)
        .unwrap_or(false);
    let includes_returns = baseline_input
        .and_then(|b| b.includes_returns)
        .unwrap_or(false);
    let includes_taxes = baseline_input
        .and_then(|b| b.includes_taxes)
        .unwrap_or(false);

    if source_kind == "unconnected" && baseline_raw.is_some() {
        source_kind = "manual".into();
    }
    if !matches!(source_kind.as_str(), "manual" | "unconnected" | "key_result") {
        provisional = true;
        warnings.push("unverified_source".into());
    }
    if restricted {
        calculation = "finance detail hidden for this caller".to_string();
    } else if mixed_currency_blocked {
        calculation = "mixed currencies require explicit review before a target".
            to_string();
    }
    let authoritative_source = if source_kind == "unconnected" || source_kind == "manual" {
        match baseline_provenance.as_deref() {
            Some(provenance) => format!("manual:{provenance}"),
            None => "manual_confirmation_required".to_string(),
        }
    } else {
        format!(
            "{source_kind}:{}",
            baseline_provenance
                .clone()
                .or_else(|| source_ref.clone())
                .or_else(|| source_revision.clone())
                .unwrap_or_default()
        )
    };
    if restricted {
        let mut redacted = RevenueResolution {
            metric: metric.clone(),
            metric_label: metric_label(&metric),
            authoritative_source,
            source_kind: source_kind.clone(),
            source_ref: source_ref.clone(),
            source_revision: source_revision.clone(),
            entity_scope: baseline_input
                .and_then(|b| b.entity_scope.clone())
                .unwrap_or_else(|| "company".to_string()),
            branch_filter: baseline_input.and_then(|b| b.branch_filter),
            baseline_window_start,
            baseline_window_end,
            target_window_start,
            target_window_end,
            currency: currency.clone(),
            as_of,
            gross_or_net: baseline_input
                .and_then(|b| b.gross_or_net.as_deref())
                .unwrap_or("net")
                .to_string(),
            includes_cancellations: baseline_input
                .and_then(|b| b.includes_cancellations)
                .unwrap_or(false),
            includes_returns: baseline_input
                .and_then(|b| b.includes_returns)
                .unwrap_or(false),
            includes_taxes: baseline_input
                .and_then(|b| b.includes_taxes)
                .unwrap_or(false),
            rounding_scale: currency_exponent(&currency).unwrap_or(2),
            baseline: baseline_value,
            requested_relative_change: relative.clone(),
            absolute_target: target_value,
            incremental_delta: delta_value,
            calculation,
            provisional,
            comparison_period: comparison_period_text.clone(),
            target_period: target_period_text.clone(),
            baseline_provenance,
            baseline_changed_from_approved: false,
            historical_change_note: warnings
                .iter()
                .find(|warning| warning.starts_with("converted:"))
                .map(|_| "baseline converted; review before replacing an approved commitment".to_string()),
            partial_period,
            equivalent_prior_year_window,
            annual_forecast,
            seasonality_assumption,
            stale_source: !fresh,
            last_verified_at,
            finance_detail_restricted: true,
            unresolved,
            source_warnings: vec!["financial_detail_restricted".to_string()],
        };
        redact_revenue(&mut redacted);
        return redacted;
    }
    RevenueResolution {
        metric: metric.clone(),
        metric_label: metric_label(&metric),
        authoritative_source,
        source_kind,
        source_ref,
        source_revision,
        entity_scope: baseline_input
            .and_then(|b| b.entity_scope.clone())
            .unwrap_or_else(|| "company".to_string()),
        branch_filter: baseline_input.and_then(|b| b.branch_filter),
        baseline_window_start,
        baseline_window_end,
        target_window_start,
        target_window_end,
        currency: currency.clone(),
        as_of,
        gross_or_net,
        includes_cancellations,
        includes_returns,
        includes_taxes,
        rounding_scale: currency_exponent(&currency).unwrap_or(2),
        baseline: baseline_value,
        requested_relative_change: relative.clone(),
        absolute_target: target_value,
        incremental_delta: delta_value,
        calculation,
        provisional,
        comparison_period: comparison_period_text,
        target_period: target_period_text,
        baseline_provenance,
        baseline_changed_from_approved: false,
        historical_change_note: warnings
            .iter()
            .find(|warning| warning.starts_with("converted:"))
            .map(|_| "baseline converted; review before replacing an approved commitment".to_string()),
        partial_period,
        equivalent_prior_year_window,
        annual_forecast,
        seasonality_assumption,
        stale_source: !fresh,
        last_verified_at,
        finance_detail_restricted: false,
        unresolved,
        source_warnings: warnings,
    }
}
