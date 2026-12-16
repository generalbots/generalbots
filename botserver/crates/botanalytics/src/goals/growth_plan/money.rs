//! Decimal money, localized percentage and revenue-baseline rules (#4296,
//! #4300). No `f64` touches a monetary result: amounts are parsed and rounded
//! to the currency's minor unit with half-up rounding, and target windows are
//! compared like-for-like.

use super::types::*;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Duration, Utc};
use std::collections::BTreeSet;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoneyRuleError {
    InvalidAmount(String),
    InvalidPercent(String),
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

/// Normalizes a localized decimal string: `30,0%` → `30.0`, strips `%`,
/// spaces and thousands separators.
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
    let has_comma = trimmed.contains(',');
    let has_dot = trimmed.contains('.');
    if has_comma && has_dot {
        trimmed.replace(',', "")
    } else if has_comma {
        trimmed.replace(',', ".")
    } else {
        trimmed
    }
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
    let numerator = BigDecimal::from(actual_minor - base_minor) * BigDecimal::from(100);
    let raw = numerator / BigDecimal::from(base_minor);
    round_decimal_places(&raw, 2)
}

pub fn round_decimal_places(value: &BigDecimal, places: i64) -> BigDecimal {
    let text = value.to_string();
    let Ok((digits, scale, negative)) = parse_scaled(&text) else {
        return value.clone();
    };
    let target_scale = places.max(0) as u32;
    if scale <= target_scale {
        return value.clone();
    }
    let Ok(divisor) = pow10(scale - target_scale) else {
        return value.clone();
    };
    let quotient = digits / divisor;
    let remainder = digits % divisor;
    let rounded = if remainder.saturating_mul(2) >= divisor {
        quotient + 1
    } else {
        quotient
    };
    let magnitude = rounded.abs().to_string();
    let with_sign = if negative && rounded != 0 {
        format!("-{magnitude}")
    } else {
        magnitude
    };
    let formatted = if target_scale == 0 {
        with_sign
    } else if with_sign.len() <= target_scale as usize {
        format!(
            "{}{}.{}",
            if negative && rounded != 0 { "-" } else { "" },
            "0",
            format!(
                "{}{}",
                "0".repeat(target_scale as usize - with_sign.len()),
                with_sign.trim_start_matches('-')
            )
        )
    } else {
        let split = with_sign.len() - target_scale as usize;
        format!("{}.{}", &with_sign[..split], &with_sign[split..])
    };
    BigDecimal::from_str(&formatted).unwrap_or_else(|_| value.clone())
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
            if age > Duration::hours(limit) {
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
    let mut seen: BTreeSet<String> = BTreeSet::new();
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
        let key = format!("{:?}:{}", event.kind, event.id.trim());
        if !seen.insert(key) {
            duplicates.push(event.id.clone());
            continue;
        }
        let amount = parse_money_minor(&event.amount, &expected)?.abs();
        match event.kind {
            RevenueEventKind::Invoice => {
                total_minor = total_minor.saturating_add(amount);
            }
            RevenueEventKind::Refund => {
                refunds_minor = refunds_minor.saturating_add(amount);
                total_minor = total_minor.saturating_sub(amount);
            }
            RevenueEventKind::CreditNote => {
                refunds_minor = refunds_minor.saturating_add(amount);
                total_minor = total_minor.saturating_sub(amount);
            }
            RevenueEventKind::Reversal => {
                reversals_minor = reversals_minor.saturating_add(amount);
                total_minor = total_minor.saturating_sub(amount);
            }
            RevenueEventKind::Adjustment => {
                total_minor = total_minor.saturating_add(amount);
            }
        }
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
    let baseline_input = input.baseline.as_ref().or(baseline_hint);
    let metric = canonical_metric(
        input
            .metric
            .as_deref()
            .or(metric_hint)
            .or_else(|| baseline_input.and_then(|b| b.metric.as_deref())),
    );
    let currency_requested = input
        .currency
        .as_deref()
        .or(currency_hint)
        .or_else(|| baseline_input.and_then(|b| b.currency.as_deref()))
        .unwrap_or("BRL");
    let currency = normalize_currency(currency_requested);
    let mut unresolved: Vec<UnresolvedInput> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let source_kind = input
        .source_kind
        .as_deref()
        .or_else(|| baseline_input.and_then(|b| b.source_kind.as_deref()))
        .unwrap_or("unconnected")
        .to_string();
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
    let mut source_warnings = Vec::new();
    let mut mixed_currency_blocked = false;

    if currency_exponent(&currency).is_none() {
        unresolved.push(UnresolvedInput {
            field: "currency".to_string(),
            reason: "unsupported_currency".to_string(),
            material: true,
            question: "Which supported currency should the plan use?".to_string(),
            provisional_allowed: false,
        });
        warnings.push("unsupported_currency".to_string());
    }

    if let Some(raw) = baseline_raw {
        let baseline_currency = baseline_input
            .and_then(|b| b.currency.as_deref())
            .map(normalize_currency)
            .unwrap_or_else(|| currency.clone());
        let target_currency = baseline_input
            .and_then(|b| b.target_currency.as_deref())
            .map(normalize_currency);
        let exchange_rate = baseline_input.and_then(|b| b.exchange_rate.as_deref());
        if baseline_currency != currency && target_currency.is_none() && exchange_rate.is_none() {
            mixed_currency_blocked = true;
            unresolved.push(UnresolvedInput {
                field: "currency".to_string(),
                reason: "mixed_currency_needs_conversion".to_string(),
                material: true,
                question: "Confirm the currency conversion rate before comparing periods."
                    .to_string(),
                provisional_allowed: false,
            });
            warnings.push(format!(
                "mixed_currency:baseline={baseline_currency},target={currency}"
            ));
        } else {
            let mut parsed = parse_money_minor(raw, &baseline_currency);
            if let (Ok(value), Some(rate), Some(target)) =
                (parsed.clone(), exchange_rate, target_currency.as_deref())
            {
                if baseline_currency != target {
                    let rate = parse_percent(rate);
                    if let Ok(rate_value) = rate {
                        let converted = BigDecimal::from(value) * rate_value
                            / BigDecimal::from(100);
                        if let Ok(minor) = round_bigdecimal_minor(&converted, &target) {
                            parsed = Ok(minor);
                            warnings.push(format!(
                                "converted:{baseline_currency}->{target}@{}%",
                                format_percent(&rate_value)
                            ));
                        }
                    }
                }
            }
            match parsed {
                Ok(value) => {
                    baseline_minor = Some(value);
                    let kind = baseline_input
                        .and_then(|b| b.source_kind.as_deref())
                        .unwrap_or("connected");
                    let verified = baseline_input
                        .and_then(|b| b.verified)
                        .unwrap_or(kind != "manual" && kind != "unconnected");
                    if kind == "manual" {
                        let provenance = baseline_input
                            .and_then(|b| b.manual_provenance.as_deref())
                            .map(str::trim)
                            .filter(|value| !value.is_empty());
                        match provenance {
                            Some(provenance) => {
                                baseline_provenance = Some(provenance.to_string());
                                if !verified {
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
                    } else if let Some(reference) = baseline_input.and_then(|b| b.source_ref.as_deref()) {
                        baseline_provenance = Some(reference.to_string());
                    }
                    if baseline_input
                        .and_then(|b| b.incomplete_import)
                        .unwrap_or(false)
                    {
                        provisional = true;
                        warnings.push("incomplete_import".to_string());
                        unresolved.push(UnresolvedInput {
                            field: "baseline".to_string(),
                            reason: "incomplete_import".to_string(),
                            material: true,
                            question: "Import the remaining invoices or confirm the partial base."
                                .to_string(),
                            provisional_allowed: true,
                        });
                    }
                    if let Some(rows) = baseline_input.and_then(|b| b.duplicate_import_rows) {
                        if rows > 0 {
                            warnings.push(format!("duplicate_import_rows_ignored:{rows}"));
                        }
                    }
                }
                Err(error) => {
                    unresolved.push(UnresolvedInput {
                        field: "baseline".to_string(),
                        reason: error.to_string(),
                        material: true,
                        question: "Provide the verified baseline amount as a decimal.".to_string(),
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

    if mixed_currency_blocked {
        baseline_minor = None;
    }

    let relative = relative_change_percent
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|raw| parse_percent(raw).ok())
        .map(|value| format_percent(&value));
    if relative.is_none() {
        unresolved.push(UnresolvedInput {
            field: "relative_change_percent".to_string(),
            reason: "growth_rate_missing".to_string(),
            material: true,
            question: "What growth percentage should the plan target?".to_string(),
            provisional_allowed: false,
        });
    }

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

    let (fresh, stale_warning, last_verified_at) =
        source_freshness(as_of, now, input.stale_after_hours);
    if !fresh && as_of.is_some() {
        warnings.push(stale_warning.clone().unwrap_or_default());
        provisional = true;
    }
    if input.partial_period.unwrap_or(false) {
        warnings.push("partial_period_compares_same_elapsed_window".to_string());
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

    if restricted {
        calculation = "finance detail hidden for this caller".to_string();
    } else if mixed_currency_blocked {
        calculation = "mixed currencies require explicit review before a target".
            to_string();
    }
    if restricted {
        baseline_value.as_mut().map(|value| value.amount = "restricted".to_string());
        target_value.as_mut().map(|value| value.amount = "restricted".to_string());
        delta_value.as_mut().map(|value| value.amount = "restricted".to_string());
    }
    RevenueResolution {
        metric: metric.clone(),
        metric_label: metric_label(&metric),
        authoritative_source: if source_kind == "unconnected" {
            "manual_confirmation_required".to_string()
        } else {
            format!("{source_kind}:{}", baseline_provenance.clone().unwrap_or_default())
        },
        source_kind,
        source_ref,
        source_revision,
        entity_scope: baseline_input
            .and_then(|b| b.entity_scope.clone())
            .unwrap_or_else(|| "company".to_string()),
        branch_filter: baseline_input.and_then(|b| b.branch_filter),
        baseline_window_start: input
            .baseline_period_start
            .or_else(|| baseline_input.and_then(|b| b.as_of_period_start)),
        baseline_window_end: input
            .baseline_period_end
            .or_else(|| baseline_input.and_then(|b| b.as_of_period_end)),
        target_window_start: input.target_period_start,
        target_window_end: input.target_period_end,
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
        comparison_period: input.comparison_period.clone().or_else(|| period_hint.map(str::to_string)),
        target_period: input.period.clone().or_else(|| target_period.map(str::to_string)),
        baseline_provenance,
        baseline_changed_from_approved: false,
        historical_change_note: warnings
            .iter()
            .find(|warning| warning.starts_with("converted:"))
            .map(|_| "baseline converted; review before replacing an approved commitment".to_string()),
        partial_period: input.partial_period.unwrap_or(false),
        equivalent_prior_year_window: if input.partial_period.unwrap_or(false) {
            input
                .baseline_period_start
                .zip(input.baseline_period_end)
                .map(|(start, end)| format!("{start}..{end} prior-year equivalent"))
        } else {
            None
        },
        annual_forecast: input.annual_forecast.clone(),
        seasonality_assumption: input
            .seasonality_assumption
            .clone()
            .or_else(|| baseline_input.and_then(|b| b.seasonality_assumption.clone())),
        stale_source: !fresh && as_of.is_some(),
        last_verified_at,
        finance_detail_restricted: restricted,
        unresolved,
        source_warnings: if restricted {
            vec!["financial_detail_restricted".to_string()]
        } else {
            warnings.into_iter().chain(source_warnings).collect()
        },
    }
}
