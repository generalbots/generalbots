//! Exact money helpers shared by Products publication and Cloud checkout.
//!
//! Values stay in precise decimals until a single checked conversion to the
//! currency's smallest unit. Currencies do not all have two decimals: JPY has
//! none and KWD/BHD/OMR have three. Rounding is half-up on the currency minor
//! unit, never through `f64`.

use bigdecimal::BigDecimal;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoneyError {
    UnsupportedCurrency(String),
    InvalidAmount(String),
    NegativeAmount,
    Overflow,
}

impl std::fmt::Display for MoneyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedCurrency(currency) => write!(f, "unsupported currency: {currency}"),
            Self::InvalidAmount(value) => write!(f, "invalid decimal amount: {value}"),
            Self::NegativeAmount => write!(f, "negative amounts are not allowed"),
            Self::Overflow => write!(f, "amount overflows the currency minor unit range"),
        }
    }
}

impl std::error::Error for MoneyError {}

pub fn normalize_currency(currency: &str) -> String {
    currency.trim().to_ascii_uppercase()
}

/// Number of decimal places in the currency's minor unit.
pub fn currency_exponent(currency: &str) -> Option<u8> {
    let code = normalize_currency(currency);
    match code.as_str() {
        // Zero-decimal currencies.
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG"
        | "RWF" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => Some(0),
        // Three-decimal currencies.
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => Some(3),
        // Explicit two-decimal set. Unknown currencies are refused instead of
        // silently guessing an exponent.
        "AED" | "ARS" | "AUD" | "BGN" | "BRL" | "CAD" | "CHF" | "CNY" | "COP"
        | "CZK" | "DKK" | "EGP" | "EUR" | "GBP" | "HKD" | "HUF" | "IDR" | "ILS"
        | "INR" | "KES" | "MXN" | "MYR" | "NGN" | "NOK" | "NZD" | "PEN" | "PHP"
        | "PKR" | "PLN" | "QAR" | "RON" | "SAR" | "SEK" | "SGD" | "THB" | "TRY"
        | "TWD" | "USD" | "ZAR" => Some(2),
        _ => None,
    }
}

struct ParsedDecimal {
    negative: bool,
    digits: String,
    scale: u32,
}

fn parse_decimal(input: &str) -> Result<ParsedDecimal, MoneyError> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(MoneyError::InvalidAmount(input.to_string()));
    }
    let (negative, unsigned) = match raw.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, raw.strip_prefix('+').unwrap_or(raw)),
    };
    let exponent_pos = unsigned.find(|c| c == 'e' || c == 'E');
    let (mantissa, exponent) = match exponent_pos {
        Some(idx) => {
            let exp_part = &unsigned[idx + 1..];
            let exp = exp_part
                .parse::<i32>()
                .map_err(|_| MoneyError::InvalidAmount(input.to_string()))?;
            (&unsigned[..idx], exp)
        }
        None => (unsigned, 0),
    };
    let mut digits = String::with_capacity(mantissa.len());
    let mut frac_len: i32 = 0;
    let mut seen_dot = false;
    for ch in mantissa.chars() {
        match ch {
            '.' if !seen_dot => seen_dot = true,
            '0'..='9' => {
                digits.push(ch);
                if seen_dot {
                    frac_len += 1;
                }
            }
            _ => return Err(MoneyError::InvalidAmount(input.to_string())),
        }
    }
    if digits.is_empty() {
        return Err(MoneyError::InvalidAmount(input.to_string()));
    }
    let trimmed = digits.trim_start_matches('0').to_string();
    let digits = if trimmed.is_empty() { "0".to_string() } else { trimmed };
    let scale_i64 = frac_len as i64 - exponent as i64;
    if scale_i64 < 0 {
        let zeros = usize::try_from(-scale_i64)
            .map_err(|_| MoneyError::Overflow)?;
        if zeros > 64 {
            return Err(MoneyError::Overflow);
        }
        let mut shifted = digits;
        shifted.push_str(&"0".repeat(zeros));
        return Ok(ParsedDecimal {
            negative,
            digits: shifted,
            scale: 0,
        });
    }
    let scale = u32::try_from(scale_i64).map_err(|_| MoneyError::Overflow)?;
    if scale > 512 {
        return Err(MoneyError::Overflow);
    }
    Ok(ParsedDecimal {
        negative,
        digits,
        scale,
    })
}

fn parse_digits(digits: &str) -> Result<i128, MoneyError> {
    if digits.len() > 38 {
        // A zero with padding is still zero; anything else cannot fit.
        if digits.bytes().all(|b| b == b'0') {
            return Ok(0);
        }
        return Err(MoneyError::Overflow);
    }
    digits.parse::<i128>().map_err(|_| MoneyError::Overflow)
}

fn pow10_u128(power: u32) -> Option<i128> {
    if power > 38 {
        return None;
    }
    let mut value: i128 = 1;
    for _ in 0..power {
        value = value.checked_mul(10)?;
    }
    Some(value)
}

/// Convert a decimal amount to the currency minor unit with half-up rounding.
pub fn to_minor_units(amount: &BigDecimal, currency: &str) -> Result<i64, MoneyError> {
    let exponent = currency_exponent(currency)
        .ok_or_else(|| MoneyError::UnsupportedCurrency(currency.to_string()))?
        as u32;
    let parsed = parse_decimal(&amount.to_string())?;
    let unscaled = parse_digits(&parsed.digits)?;
    let minor: i128 = if parsed.scale <= exponent {
        let shift = exponent - parsed.scale;
        let factor = pow10_u128(shift).ok_or(MoneyError::Overflow)?;
        unscaled.checked_mul(factor).ok_or(MoneyError::Overflow)?
    } else {
        let drop = parsed.scale - exponent;
        match pow10_u128(drop) {
            Some(divisor) => {
                let quotient = unscaled / divisor;
                let remainder = unscaled % divisor;
                let doubled = remainder.checked_mul(2).ok_or(MoneyError::Overflow)?;
                if doubled >= divisor {
                    quotient + 1
                } else {
                    quotient
                }
            }
            None => 0,
        }
    };
    let signed = if parsed.negative { -minor } else { minor };
    i64::try_from(signed).map_err(|_| MoneyError::Overflow)
}

pub fn from_minor_units(minor: i64, currency: &str) -> Result<BigDecimal, MoneyError> {
    let exponent = currency_exponent(currency)
        .ok_or_else(|| MoneyError::UnsupportedCurrency(currency.to_string()))?
        as usize;
    let negative = minor < 0;
    let magnitude = minor.unsigned_abs().to_string();
    let text = if exponent == 0 {
        format!("{}{}", if negative { "-" } else { "" }, magnitude)
    } else {
        let padded = if magnitude.len() <= exponent {
            format!("{}{}", "0".repeat(exponent + 1 - magnitude.len()), magnitude)
        } else {
            magnitude
        };
        let split = padded.len() - exponent;
        format!(
            "{}{}.{}",
            if negative { "-" } else { "" },
            &padded[..split],
            &padded[split..]
        )
    };
    BigDecimal::from_str(&text).map_err(|_| MoneyError::InvalidAmount(text))
}

/// Apply a decimal tax rate (for example `0.075` for 7.5%) to a minor-unit
/// base, rounding half-up once in the currency's smallest unit.
pub fn apply_tax_rate(base_minor: i64, rate: &BigDecimal) -> Result<i64, MoneyError> {
    if base_minor < 0 {
        return Err(MoneyError::NegativeAmount);
    }
    let parsed = parse_decimal(&rate.to_string())?;
    if parsed.negative {
        return Err(MoneyError::NegativeAmount);
    }
    let numerator = parse_digits(&parsed.digits)?;
    let base = i128::from(base_minor);
    let product = base.checked_mul(numerator).ok_or(MoneyError::Overflow)?;
    let divisor = match pow10_u128(parsed.scale) {
        Some(d) => d,
        None => return Ok(0),
    };
    let quotient = product / divisor;
    let remainder = product % divisor;
    let rounded = if remainder.checked_mul(2).ok_or(MoneyError::Overflow)? >= divisor {
        quotient + 1
    } else {
        quotient
    };
    i64::try_from(rounded).map_err(|_| MoneyError::Overflow)
}

pub fn checked_mul_minor(unit_minor: i64, quantity: i64) -> Result<i64, MoneyError> {
    if unit_minor < 0 || quantity < 0 {
        return Err(MoneyError::NegativeAmount);
    }
    unit_minor
        .checked_mul(quantity)
        .ok_or(MoneyError::Overflow)
}

pub fn checked_add_minor(parts: &[i64]) -> Result<i64, MoneyError> {
    let mut total: i64 = 0;
    for part in parts {
        if *part < 0 {
            return Err(MoneyError::NegativeAmount);
        }
        total = total.checked_add(*part).ok_or(MoneyError::Overflow)?;
    }
    Ok(total)
}

pub fn format_minor(minor: i64, currency: &str) -> Result<String, MoneyError> {
    let exponent = currency_exponent(currency)
        .ok_or_else(|| MoneyError::UnsupportedCurrency(currency.to_string()))?;
    let decimal = from_minor_units(minor, currency)?;
    let mut text = decimal.to_string();
    if exponent > 0 {
        let needed = decimal.to_string().split('.').nth(1).map(str::len).unwrap_or(0);
        if needed < exponent as usize {
            if !text.contains('.') {
                text.push('.');
            }
            for _ in needed..exponent as usize {
                text.push('0');
            }
        }
    }
    Ok(format!("{} {}", text, normalize_currency(currency)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(text: &str) -> BigDecimal {
        BigDecimal::from_str(text).expect("valid decimal")
    }

    #[test]
    fn usd_uses_two_decimals_and_half_up_rounding() {
        assert_eq!(to_minor_units(&dec("3.99"), "usd"), Ok(399));
        assert_eq!(to_minor_units(&dec("6.985"), "USD"), Ok(699));
        assert_eq!(to_minor_units(&dec("0.004"), "USD"), Ok(0));
        assert_eq!(to_minor_units(&dec("0.005"), "USD"), Ok(1));
    }

    #[test]
    fn zero_decimal_and_three_decimal_currencies_are_not_forced_to_two() {
        assert_eq!(to_minor_units(&dec("399"), "JPY"), Ok(399));
        assert_eq!(to_minor_units(&dec("12.4"), "jpy"), Ok(12));
        assert_eq!(to_minor_units(&dec("1.234"), "KWD"), Ok(1234));
        assert_eq!(to_minor_units(&dec("1.2345"), "KWD"), Ok(1235));
    }

    #[test]
    fn scientific_notation_is_parsed_exactly() {
        assert_eq!(to_minor_units(&dec("1e-2"), "USD"), Ok(1));
        assert_eq!(to_minor_units(&dec("1.5E2"), "USD"), Ok(15000));
    }

    #[test]
    fn unknown_currency_is_refused() {
        assert_eq!(
            to_minor_units(&dec("10.00"), "ZZZ"),
            Err(MoneyError::UnsupportedCurrency("ZZZ".into()))
        );
    }

    #[test]
    fn tax_rounds_in_minor_units() {
        assert_eq!(apply_tax_rate(999, &dec("0.075")), Ok(75));
        assert_eq!(apply_tax_rate(1000, &dec("0.075")), Ok(75));
        assert_eq!(apply_tax_rate(333, &dec("0.05")), Ok(17));
        assert_eq!(apply_tax_rate(1000, &dec("0")), Ok(0));
    }

    #[test]
    fn minor_round_trip_pads_fractional_zeros() {
        assert_eq!(from_minor_units(399, "USD").map(|v| v.to_string()), Ok("3.99".into()));
        assert_eq!(from_minor_units(399, "JPY").map(|v| v.to_string()), Ok("399".into()));
        assert_eq!(format_minor(399, "USD"), Ok("3.99 USD".into()));
        assert_eq!(format_minor(5, "USD"), Ok("0.05 USD".into()));
        assert_eq!(format_minor(1234, "KWD"), Ok("1.234 KWD".into()));
        assert_eq!(format_minor(-5, "USD"), Ok("-0.05 USD".into()));
    }

    #[test]
    fn overflow_and_negative_inputs_are_typed_errors() {
        assert_eq!(checked_mul_minor(10, -1), Err(MoneyError::NegativeAmount));
        assert_eq!(checked_mul_minor(i64::MAX, 2), Err(MoneyError::Overflow));
        assert_eq!(apply_tax_rate(10, &dec("-0.1")), Err(MoneyError::NegativeAmount));
    }
}
