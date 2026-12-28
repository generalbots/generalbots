//! #4383 — exact invoice money calculation shared by create, edit and quote
//! paths. Inputs are parsed as decimal text (never binary floating point) and
//! all line/header arithmetic runs in integer minor units with half-up
//! rounding once per stored amount.

use std::fmt;
use std::str::FromStr;

use bigdecimal::BigDecimal;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer};
use sha2::{Digest, Sha256};

use crate::commerce::money::{
    currency_exponent, from_minor_units, normalize_currency, to_minor_units,
};

const PERCENT_DENOMINATOR: i128 = 10_000;
const MAX_QUANTITY_HUNDREDTHS: i64 = 9_999_999_999;
const MAX_MINOR_ZERO_DECIMAL: i64 = 9_999_999_999_999;
const MAX_MINOR_TWO_DECIMAL: i64 = 999_999_999_999_999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecimalInput {
    raw: String,
}

impl DecimalInput {
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn from_decimal(value: &BigDecimal) -> Self {
        Self { raw: value.to_string() }
    }
}

impl<'de> Deserialize<'de> for DecimalInput {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct DecimalInputVisitor;

        impl<'de> Visitor<'de> for DecimalInputVisitor {
            type Value = DecimalInput;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a finite decimal number or decimal string")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(DecimalInput {
                    raw: value.to_string(),
                })
            }

            fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(DecimalInput { raw: value })
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
                if !value.is_finite() {
                    return Err(E::custom("amount must be finite"));
                }
                Ok(DecimalInput {
                    raw: value.to_string(),
                })
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(DecimalInput {
                    raw: value.to_string(),
                })
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(DecimalInput {
                    raw: value.to_string(),
                })
            }
        }

        deserializer.deserialize_any(DecimalInputVisitor)
    }
}

pub struct InvoiceLineNumbers<'a> {
    pub quantity: &'a DecimalInput,
    pub unit_price: &'a DecimalInput,
    pub discount_percent: Option<&'a DecimalInput>,
    pub tax_rate: Option<&'a DecimalInput>,
}

pub struct CalculatedLine {
    pub quantity: BigDecimal,
    pub unit_price: BigDecimal,
    pub discount_percent: BigDecimal,
    pub tax_rate: BigDecimal,
    pub amount: BigDecimal,
    pub amount_minor: i64,
}

pub struct InvoiceTotals {
    pub subtotal: BigDecimal,
    pub tax_rate: BigDecimal,
    pub tax_amount: BigDecimal,
    pub discount_percent: BigDecimal,
    pub discount_amount: BigDecimal,
    pub total: BigDecimal,
    pub amount_paid: BigDecimal,
    pub amount_due: BigDecimal,
    pub subtotal_minor: i64,
    pub tax_amount_minor: i64,
    pub discount_amount_minor: i64,
    pub total_minor: i64,
}

pub struct CalculatedInvoice {
    pub currency: String,
    pub totals: InvoiceTotals,
    pub lines: Vec<CalculatedLine>,
}

fn parse_decimal(input: &str, field: &str) -> Result<BigDecimal, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(format!("{field} must be a valid decimal number"));
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("nan") || lower.contains("inf") {
        return Err(format!("{field} must be finite"));
    }
    BigDecimal::from_str(trimmed).map_err(|_| format!("{field} must be a valid decimal number"))
}

fn max_minor_for_currency(currency: &str) -> Result<i64, String> {
    match currency_exponent(currency) {
        Some(0) => Ok(MAX_MINOR_ZERO_DECIMAL),
        Some(2) => Ok(MAX_MINOR_TWO_DECIMAL),
        Some(_) => Err("currency scale is not supported".to_string()),
        None => Err("currency is not supported".to_string()),
    }
}

pub fn canonical_percent(
    input: Option<&DecimalInput>,
    field: &str,
) -> Result<(BigDecimal, i64), String> {
    let value = match input {
        Some(input) => parse_decimal(input.as_str(), field)?,
        None => BigDecimal::from(0),
    };
    canonical_percent_value(&value, field)
}

fn canonical_percent_value(value: &BigDecimal, field: &str) -> Result<(BigDecimal, i64), String> {
    let zero = BigDecimal::from(0);
    let hundred = BigDecimal::from(100);
    if value < &zero || value > &hundred {
        return Err(format!("{field} must be between 0 and 100"));
    }
    let basis_points = to_minor_units(value, "USD")
        .map_err(|_| format!("{field} is out of range"))?;
    if !(0..=PERCENT_DENOMINATOR as i64).contains(&basis_points) {
        return Err(format!("{field} must be between 0 and 100"));
    }
    let canonical = from_minor_units(basis_points, "USD")
        .map_err(|_| format!("{field} is out of range"))?;
    Ok((canonical, basis_points))
}

fn round_half_up(numerator: i128, denominator: i128) -> Result<i128, String> {
    if denominator <= 0 {
        return Err("invalid rounding denominator".to_string());
    }
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    let doubled = remainder
        .checked_mul(2)
        .ok_or_else(|| "amount is out of range".to_string())?;
    if doubled >= denominator {
        quotient
            .checked_add(1)
            .ok_or_else(|| "amount is out of range".to_string())
    } else {
        Ok(quotient)
    }
}

fn decimal_from_minor(minor: i64, currency: &str) -> Result<BigDecimal, String> {
    from_minor_units(minor, currency).map_err(|_| "amount is out of range".to_string())
}

fn checked_minor(value: i128, max_minor: i64, label: &str) -> Result<i64, String> {
    if value < 0 || value > i128::from(max_minor) {
        return Err(format!("{label} is out of range"));
    }
    i64::try_from(value).map_err(|_| format!("{label} is out of range"))
}

pub fn calculate_invoice(
    currency: &str,
    tax_rate: Option<&DecimalInput>,
    discount_percent: Option<&DecimalInput>,
    lines: &[InvoiceLineNumbers],
) -> Result<CalculatedInvoice, String> {
    let currency = normalize_currency(currency);
    let max_minor = max_minor_for_currency(&currency)?;
    let (tax_rate_bd, tax_bp) = canonical_percent(tax_rate, "tax_rate")?;
    let (discount_percent_bd, discount_bp) =
        canonical_percent(discount_percent, "discount_percent")?;

    let mut calculated_lines = Vec::with_capacity(lines.len());
    let mut subtotal_minor: i64 = 0;

    for line in lines {
        let quantity_value = parse_decimal(line.quantity.as_str(), "quantity")?;
        let quantity_hundredths = to_minor_units(&quantity_value, "USD")
            .map_err(|_| "quantity is out of range".to_string())?;
        if quantity_hundredths <= 0 {
            return Err("quantity must be greater than zero".to_string());
        }
        if quantity_hundredths > MAX_QUANTITY_HUNDREDTHS {
            return Err("quantity is out of range".to_string());
        }
        let canonical_quantity = from_minor_units(quantity_hundredths, "USD")
            .map_err(|_| "quantity is out of range".to_string())?;
        if canonical_quantity.normalized() != quantity_value.normalized() {
            return Err("quantity supports at most 2 decimal places".to_string());
        }

        let unit_price_value = parse_decimal(line.unit_price.as_str(), "unit_price")?;
        if unit_price_value < BigDecimal::from(0) {
            return Err("unit_price must not be negative".to_string());
        }
        let unit_minor = to_minor_units(&unit_price_value, &currency)
            .map_err(|_| "unit_price is out of range".to_string())?;
        if unit_minor < 0 || unit_minor > max_minor {
            return Err("unit_price is out of range".to_string());
        }
        let canonical_unit_price = decimal_from_minor(unit_minor, &currency)?;

        let (item_discount_bd, item_discount_bp) =
            canonical_percent(line.discount_percent, "discount_percent")?;
        let (item_tax_bd, _) = canonical_percent(line.tax_rate, "tax_rate")?;

        let numerator = i128::from(unit_minor)
            .checked_mul(i128::from(quantity_hundredths))
            .and_then(|value| value.checked_mul(i128::from(10_000 - item_discount_bp)))
            .ok_or_else(|| "line amount is out of range".to_string())?;
        let amount_minor_i128 = round_half_up(numerator, 100 * PERCENT_DENOMINATOR)?;
        let amount_minor = checked_minor(amount_minor_i128, max_minor, "line amount")?;
        let amount_bd = decimal_from_minor(amount_minor, &currency)?;

        let next_subtotal = i128::from(subtotal_minor)
            .checked_add(i128::from(amount_minor))
            .ok_or_else(|| "subtotal is out of range".to_string())?;
        subtotal_minor = checked_minor(next_subtotal, max_minor, "subtotal")?;

        calculated_lines.push(CalculatedLine {
            quantity: canonical_quantity,
            unit_price: canonical_unit_price,
            discount_percent: item_discount_bd,
            tax_rate: item_tax_bd,
            amount: amount_bd,
            amount_minor,
        });
    }

    let discount_amount_i128 = round_half_up(
        i128::from(subtotal_minor)
            .checked_mul(i128::from(discount_bp))
            .ok_or_else(|| "discount amount is out of range".to_string())?,
        PERCENT_DENOMINATOR,
    )?;
    let discount_amount_minor = checked_minor(
        discount_amount_i128,
        max_minor,
        "discount amount",
    )?;
    let taxable_minor = subtotal_minor
        .checked_sub(discount_amount_minor)
        .ok_or_else(|| "taxable amount is out of range".to_string())?;
    let tax_amount_i128 = round_half_up(
        i128::from(taxable_minor)
            .checked_mul(i128::from(tax_bp))
            .ok_or_else(|| "tax amount is out of range".to_string())?,
        PERCENT_DENOMINATOR,
    )?;
    let tax_amount_minor = checked_minor(tax_amount_i128, max_minor, "tax amount")?;
    let total_i128 = i128::from(taxable_minor)
        .checked_add(i128::from(tax_amount_minor))
        .ok_or_else(|| "total is out of range".to_string())?;
    let total_minor = checked_minor(total_i128, max_minor, "total")?;

    let subtotal = decimal_from_minor(subtotal_minor, &currency)?;
    let discount_amount = decimal_from_minor(discount_amount_minor, &currency)?;
    let tax_amount = decimal_from_minor(tax_amount_minor, &currency)?;
    let total = decimal_from_minor(total_minor, &currency)?;
    let amount_paid = decimal_from_minor(0, &currency)?;

    Ok(CalculatedInvoice {
        currency,
        totals: InvoiceTotals {
            subtotal,
            tax_rate: tax_rate_bd,
            tax_amount,
            discount_percent: discount_percent_bd,
            discount_amount,
            total: total.clone(),
            amount_paid,
            amount_due: total,
            subtotal_minor,
            tax_amount_minor,
            discount_amount_minor,
            total_minor,
        },
        lines: calculated_lines,
    })
}

pub fn recalculate_invoice_totals(
    currency: &str,
    subtotal: &BigDecimal,
    discount_percent: &BigDecimal,
    tax_rate: &BigDecimal,
    amount_paid: &BigDecimal,
) -> Result<InvoiceTotals, String> {
    let currency = normalize_currency(currency);
    let max_minor = max_minor_for_currency(&currency)?;
    let subtotal_minor = to_minor_units(subtotal, &currency)
        .map_err(|_| "subtotal is out of range".to_string())?;
    if subtotal_minor < 0 || subtotal_minor > max_minor {
        return Err("subtotal is out of range".to_string());
    }
    let (discount_percent_bd, discount_bp) =
        canonical_percent_value(discount_percent, "discount_percent")?;
    let (tax_rate_bd, tax_bp) = canonical_percent_value(tax_rate, "tax_rate")?;
    let paid_minor = to_minor_units(amount_paid, &currency)
        .map_err(|_| "amount_paid is out of range".to_string())?;
    if paid_minor < 0 || paid_minor > max_minor {
        return Err("amount_paid is out of range".to_string());
    }

    let discount_amount_i128 = round_half_up(
        i128::from(subtotal_minor)
            .checked_mul(i128::from(discount_bp))
            .ok_or_else(|| "discount amount is out of range".to_string())?,
        PERCENT_DENOMINATOR,
    )?;
    let discount_amount_minor =
        checked_minor(discount_amount_i128, max_minor, "discount amount")?;
    let taxable_minor = subtotal_minor
        .checked_sub(discount_amount_minor)
        .ok_or_else(|| "taxable amount is out of range".to_string())?;
    let tax_amount_i128 = round_half_up(
        i128::from(taxable_minor)
            .checked_mul(i128::from(tax_bp))
            .ok_or_else(|| "tax amount is out of range".to_string())?,
        PERCENT_DENOMINATOR,
    )?;
    let tax_amount_minor = checked_minor(tax_amount_i128, max_minor, "tax amount")?;
    let total_minor = checked_minor(
        i128::from(taxable_minor)
            .checked_add(i128::from(tax_amount_minor))
            .ok_or_else(|| "total is out of range".to_string())?,
        max_minor,
        "total",
    )?;
    let due_minor = total_minor
        .checked_sub(paid_minor)
        .ok_or_else(|| "balance is out of range".to_string())?;

    Ok(InvoiceTotals {
        subtotal: decimal_from_minor(subtotal_minor, &currency)?,
        tax_rate: tax_rate_bd,
        tax_amount: decimal_from_minor(tax_amount_minor, &currency)?,
        discount_percent: discount_percent_bd,
        discount_amount: decimal_from_minor(discount_amount_minor, &currency)?,
        total: decimal_from_minor(total_minor, &currency)?,
        amount_paid: decimal_from_minor(paid_minor, &currency)?,
        amount_due: decimal_from_minor(due_minor, &currency)?,
        subtotal_minor,
        tax_amount_minor,
        discount_amount_minor,
        total_minor,
    })
}

pub fn fingerprint_parts(parts: &[String]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(raw: &str) -> DecimalInput {
        DecimalInput {
            raw: raw.to_string(),
        }
    }

    #[test]
    fn create_amount_examples_match_the_stored_line_and_header_values() {
        let quantity_two = decimal("2");
        let price_twelve_fifty = decimal("12.50");
        let quantity_one = decimal("1");
        let price_four_seventy_five = decimal("4.75");
        let lines = [
            InvoiceLineNumbers {
                quantity: &quantity_two,
                unit_price: &price_twelve_fifty,
                discount_percent: None,
                tax_rate: None,
            },
            InvoiceLineNumbers {
                quantity: &quantity_one,
                unit_price: &price_four_seventy_five,
                discount_percent: None,
                tax_rate: None,
            },
        ];
        let invoice = calculate_invoice("USD", None, None, &lines).expect("valid amounts");
        assert_eq!(invoice.lines[0].amount.to_string(), "25.00");
        assert_eq!(invoice.lines[1].amount.to_string(), "4.75");
        assert_eq!(invoice.totals.subtotal.to_string(), "29.75");
        assert_eq!(invoice.totals.total.to_string(), "29.75");
        assert_eq!(invoice.totals.amount_due.to_string(), "29.75");

        let quantity_three = decimal("3");
        let price_ten_cents = decimal("0.10");
        let single_line = [InvoiceLineNumbers {
            quantity: &quantity_three,
            unit_price: &price_ten_cents,
            discount_percent: None,
            tax_rate: None,
        }];
        let invoice = calculate_invoice("USD", None, None, &single_line).expect("valid amount");
        assert_eq!(invoice.lines[0].amount.to_string(), "0.30");
        assert_eq!(invoice.totals.total.to_string(), "0.30");
        assert_eq!(invoice.totals.amount_due.to_string(), "0.30");
    }
}
