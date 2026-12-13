//! One money contract for commerce documents (#3598).
//!
//! Server-rendered documents (product grids, invoices, statements) must show
//! an exact amount and an explicit ISO 4217 currency. Presentation never
//! converts an amount and never treats an unknown currency as zero: a value
//! without a currency is unavailable (`—`).
//!
//! The suite formatter in `botui/ui/suite/js/gb-money.js` implements the same
//! rules with the active locale; this module is the neutral fallback used by
//! the Rust fragments and by printed/exported documents.

use std::fmt::Write as _;

/// Symbols that belong to more than one ISO 4217 currency. These are rendered
/// as a code so the amount can be followed without guessing the currency.
const AMBIGUOUS: &[&str] = &[
    "USD", "CAD", "AUD", "NZD", "SGD", "HKD", "MXN", "ARS", "CLP", "COP", "UYU", "SEK", "NOK",
    "DKK", "ISK", "CNY", "JPY", "KRW",
];

/// The character shown when an amount has no explicit currency.
pub const UNAVAILABLE: &str = "\u{2014}";

fn normalized(currency: &str) -> Option<String> {
    let code = currency.trim().to_uppercase();
    if code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(code)
    } else {
        None
    }
}

fn currency_symbol(code: &str) -> Option<&'static str> {
    match code {
        "EUR" => Some("\u{20ac}"),
        "GBP" => Some("\u{00a3}"),
        "BRL" => Some("R$"),
        "INR" => Some("\u{20b9}"),
        "ZAR" => Some("R"),
        _ => None,
    }
}

/// Insert thousands separators into the integer part of a decimal string.
fn group(integer: &str) -> String {
    let mut grouped = String::with_capacity(integer.len() + integer.len() / 3);
    let len = integer.len();
    for (index, ch) in integer.chars().enumerate() {
        if index > 0 && (len - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    grouped
}

fn split_amount(amount: &str) -> Option<(bool, String, String)> {
    let text = amount.trim();
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (unsigned, ""),
    };
    if whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((negative, whole.to_string(), fraction.to_string()))
}

fn precision(code: &str) -> usize {
    if code == "JPY" {
        0
    } else {
        2
    }
}

fn render(negative: bool, whole: &str, fraction: &str, currency: &str) -> String {
    let code = normalized(currency);
    let fraction = match code.as_deref() {
        None => return UNAVAILABLE.to_string(),
        Some(code) => {
            let places = precision(code);
            let mut digits = fraction.to_string();
            if places == 0 {
                digits.clear();
            }
            while digits.len() < places {
                digits.push('0');
            }
            digits
        }
    };
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    let whole = group(whole);
    match code.as_deref() {
        Some(code) => {
            if AMBIGUOUS.contains(&code) {
                let _ = write!(out, "{code} {whole}");
            } else if let Some(symbol) = currency_symbol(code) {
                let _ = write!(out, "{symbol}{whole}");
            } else {
                let _ = write!(out, "{whole} {code}");
            }
        }
        None => return UNAVAILABLE.to_string(),
    }
    if !fraction.is_empty() {
        let _ = write!(out, ".{fraction}");
    }
    out
}

/// Format an exact decimal amount with an explicit ISO 4217 currency.
///
/// The amount is parsed as text, never as a binary float, so a decimal input
/// such as `"12.30"` is preserved instead of becoming `12.3`.
pub fn format_amount(amount: &str, currency: &str) -> String {
    match split_amount(amount) {
        Some((negative, whole, fraction)) => render(negative, &whole, &fraction, currency),
        None => UNAVAILABLE.to_string(),
    }
}

/// Format an exact minor-unit amount (for example invoice cents).
pub fn format_minor(amount_minor: i64, currency: &str) -> String {
    let negative = amount_minor < 0;
    let absolute = amount_minor.unsigned_abs();
    let zero_decimal = normalized(currency)
        .as_deref()
        .map(|code| precision(code) == 0)
        .unwrap_or(false);
    let (whole, fraction) = if zero_decimal {
        (absolute.to_string(), String::new())
    } else {
        (
            (absolute / 100).to_string(),
            format!("{:02}", absolute % 100),
        )
    };
    render(negative, &whole, &fraction, currency)
}

/// An exact amount plus its currency, the contract shared by the suite apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Money {
    pub amount_minor: i64,
    pub currency: String,
}

impl Money {
    pub fn new(amount_minor: i64, currency: &str) -> Self {
        Self {
            amount_minor,
            currency: currency.trim().to_uppercase(),
        }
    }

    pub fn format(&self) -> String {
        format_minor(self.amount_minor, &self.currency)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ambiguous_symbol_is_replaced_by_its_code() {
        assert_eq!(format_amount("1234.5", "usd"), "USD 1,234.50");
        assert_eq!(format_amount("1234.5", "CAD"), "CAD 1,234.50");
    }

    #[test]
    fn unambiguous_currencies_keep_their_symbol() {
        assert_eq!(format_amount("1234.50", "BRL"), "R$1,234.50");
        assert_eq!(format_amount("10.00", "EUR"), "\u{20ac}10.00");
    }

    #[test]
    fn a_missing_currency_is_not_zero() {
        assert_eq!(format_amount("0", ""), UNAVAILABLE);
        assert_eq!(format_amount("12.30", "us"), UNAVAILABLE);
    }

    #[test]
    fn minor_units_and_unknown_codes_stay_explicit() {
        assert_eq!(format_minor(123450, "USD"), "USD 1,234.50");
        assert_eq!(format_minor(-5, "BRL"), "-R$0.05");
        assert_eq!(format_amount("10.00", "CHF"), "10.00 CHF");
    }

    #[test]
    fn more_fractional_digits_than_the_currency_default_are_preserved() {
        assert_eq!(format_amount("12.345", "USD"), "USD 12.345");
        assert_eq!(format_minor(1230, "JPY"), "JPY 1,230");
    }
}
