//! Pure value normalisation for sales documents (#3077).
//!
//! Every function here is side-effect free and unit-tested, so the rules that
//! decide what a quote/order *means* (its amount, currency and rate) can be
//! checked without a database. Handlers never trust a raw string again: a
//! malformed or negative amount is rejected at the edge instead of silently
//! becoming zero on an invoice.

use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

/// Missing scores are treated as "neutral" instead of being rejected.
pub(crate) fn lead_score(explicit: Option<i32>) -> i32 {
    explicit.unwrap_or(50)
}

/// Empty status values fall back to the lifecycle's entry state.
pub(crate) fn status_or_default<'a>(explicit: &'a str, default: &'a str) -> &'a str {
    if explicit.trim().is_empty() {
        default
    } else {
        explicit
    }
}

/// Generated document numbers are stable, prefixed and always six digits;
/// an operator-supplied number is kept verbatim.
pub(crate) fn document_number(prefix: &str, explicit: &str, timestamp: i64) -> String {
    let explicit = explicit.trim();
    if explicit.is_empty() {
        format!("{prefix}-{:06}", (timestamp % 1_000_000).abs())
    } else {
        explicit.to_string()
    }
}

/// Parses a money field.
///
/// `Ok(None)` means "not supplied" so the caller can fall back to the deal or
/// product value. `Err` is a caller mistake (non-numeric or negative) and must
/// become a `400` — the old behaviour turned it into `0`, which produced a zero
/// invoice that could never reconcile with its deal.
pub(crate) fn parse_amount(raw: &str) -> Result<Option<Decimal>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    match Decimal::from_str(trimmed) {
        Ok(value) if value.is_sign_negative() => {
            Err(format!("amount '{trimmed}' must not be negative"))
        }
        Ok(value) => Ok(Some(value)),
        Err(e) => Err(format!("amount '{trimmed}' is not a decimal: {e}")),
    }
}

/// Parses an optional percent (0..=100); an absent value is zero.
pub(crate) fn parse_percent(raw: Option<&str>) -> Result<Decimal, String> {
    let Some(raw) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(Decimal::ZERO);
    };
    match Decimal::from_str(raw) {
        Ok(value) if value.is_sign_negative() || value > Decimal::ONE_HUNDRED => Err(format!(
            "tax rate '{raw}' must be between 0 and 100"
        )),
        Ok(value) => Ok(value),
        Err(e) => Err(format!("tax rate '{raw}' is not a decimal: {e}")),
    }
}

/// Three-letter ISO code, uppercase; anything else falls back to `USD`.
///
/// The sales documents used to carry no currency at all and every invoice
/// inherited the billing default (`USD`), so a non-USD deal reconciled against
/// the wrong figure (botbilling/src/api/create_invoice.rs).
pub(crate) fn normalize_currency(raw: &str) -> String {
    let candidate = raw.trim().to_ascii_uppercase();
    if candidate.len() == 3 && candidate.chars().all(|c| c.is_ascii_uppercase()) {
        candidate
    } else {
        "USD".to_string()
    }
}

/// Converts a `DOUBLE PRECISION` column (`xrm_deals.value`) to `Decimal`.
pub(crate) fn decimal_from_f64(value: f64) -> Decimal {
    if !value.is_finite() {
        return Decimal::ZERO;
    }
    Decimal::from_str(&value.to_string()).unwrap_or(Decimal::ZERO)
}

/// Short, stable invoice suffix for a generated invoice number.
pub(crate) fn short_id(id: Uuid) -> String {
    id.simple().to_string().chars().take(8).collect()
}

/// Truncates to a column width on a `char` boundary.
pub(crate) fn truncate(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lead_defaults_keep_the_documented_score_and_status() {
        assert_eq!(lead_score(None), 50);
        assert_eq!(lead_score(Some(0)), 0);
        assert_eq!(lead_score(Some(95)), 95);
        assert_eq!(status_or_default("", "new"), "new");
        assert_eq!(status_or_default("  ", "new"), "new");
        assert_eq!(status_or_default("qualified", "new"), "qualified");
    }

    #[test]
    fn test_generated_document_numbers_are_prefixed_and_six_digits() {
        assert_eq!(document_number("Q", "", 1_234_567), "Q-234567");
        assert_eq!(document_number("O", "   ", -1), "O-000001");
        assert_eq!(document_number("Q", "Q-CUSTOM", 42), "Q-CUSTOM");
        assert_eq!(document_number("O", "", 0), "O-000000");
    }

    #[test]
    fn test_amounts_accept_decimals_and_reject_nonsense() {
        assert_eq!(parse_amount("12.50"), Ok(Some(Decimal::new(1250, 2))));
        assert_eq!(parse_amount(""), Ok(None));
        assert_eq!(parse_amount("0"), Ok(Some(Decimal::ZERO)));
        assert!(parse_amount("not-a-number").is_err());
        assert!(parse_amount("-5").is_err(), "a negative amount is a mistake");
    }

    #[test]
    fn test_tax_rates_stay_inside_the_percent_range() {
        assert_eq!(parse_percent(None), Ok(Decimal::ZERO));
        assert_eq!(parse_percent(Some("18")), Ok(Decimal::new(18, 0)));
        assert!(parse_percent(Some("101")).is_err());
        assert!(parse_percent(Some("-1")).is_err());
        assert!(parse_percent(Some("x")).is_err());
    }

    #[test]
    fn test_currency_is_an_uppercase_iso_code_or_usd() {
        assert_eq!(normalize_currency("eur"), "EUR");
        assert_eq!(normalize_currency(" brl "), "BRL");
        assert_eq!(normalize_currency(""), "USD");
        assert_eq!(normalize_currency("EURO"), "USD");
        assert_eq!(normalize_currency("U1D"), "USD");
    }

    #[test]
    fn test_deal_doubles_convert_without_panicking_on_nan() {
        assert_eq!(decimal_from_f64(5000.0), Decimal::new(5000, 0));
        assert_eq!(decimal_from_f64(f64::NAN), Decimal::ZERO);
    }

    #[test]
    fn test_short_id_is_eight_hex_chars() {
        let id = Uuid::parse_str("c557685f-c000-46fc-8698-01a5600dacb3").unwrap_or(Uuid::nil());
        assert_eq!(short_id(id), "c557685f");
    }

    #[test]
    fn test_truncate_respects_multibyte_characters() {
        assert_eq!(truncate("ação", 2), "aç");
        assert_eq!(truncate("abc", 10), "abc");
    }
}
