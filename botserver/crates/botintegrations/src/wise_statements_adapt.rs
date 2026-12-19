//! Wise statement response adaptation, row classification and stable merge.

use std::collections::BTreeSet;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::banking_core::is_read_only_scope;

use super::WiseStatementError;

fn decimal_minor(value: &Value) -> Option<i64> {
    let decimal = match value {
        Value::Number(number) => number.to_string().parse::<Decimal>().ok()?,
        Value::String(text) => text.trim().parse::<Decimal>().ok()?,
        _ => return None,
    };
    (decimal * Decimal::from(100))
        .round_dp(0)
        .to_i64()
}

fn money_pair(value: Option<&Value>) -> (Option<i64>, Option<String>) {
    let Some(object) = value.and_then(Value::as_object) else {
        return (None, None);
    };
    let minor = object.get("value").and_then(decimal_minor);
    let currency = object
        .get("currency")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_ascii_uppercase())
        .filter(|value| !value.is_empty());
    (minor, currency)
}

fn mask_description(raw: Option<&str>) -> Option<String> {
    let value = raw?.trim();
    if value.is_empty() {
        return None;
    }
    let mut result = String::new();
    let mut digits = String::new();
    let flush = |digits: &mut String, result: &mut String| {
        if digits.len() >= 4 {
            result.push_str("[redacted]");
        } else {
            result.push_str(digits);
        }
        digits.clear();
    };
    for character in value.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
            continue;
        }
        flush(&mut digits, &mut result);
        result.push(character);
        if result.chars().count() >= 120 {
            break;
        }
    }
    flush(&mut digits, &mut result);
    let trimmed = result.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WiseStatementRow {
    pub profile_id: String,
    pub balance_id: String,
    pub currency: String,
    pub external_id: Option<String>,
    pub source_key: Option<String>,
    pub source_reference: Option<String>,
    pub booking_date: String,
    pub direction: String,
    pub amount_minor: i64,
    pub original_currency: Option<String>,
    pub original_amount_minor: Option<i64>,
    pub fee_minor: i64,
    pub fee_currency: Option<String>,
    pub conversion_link: Option<String>,
    pub conversion_rate: Option<String>,
    pub movement_kind: String,
    pub is_internal_movement: bool,
    pub is_fee: bool,
    pub is_customer_receipt: bool,
    pub description_masked: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WiseStatementPage {
    pub profile_id: String,
    pub balance_id: String,
    pub currency: String,
    pub period_start: String,
    pub period_end: String,
    pub end_balance_minor: i64,
    pub complete: bool,
    pub rows: Vec<WiseStatementRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MergedWiseStatements {
    pub rows: Vec<WiseStatementRow>,
    pub duplicates_skipped: usize,
    pub fee_rows: usize,
    pub internal_movements: usize,
    pub customer_receipts: usize,
}

pub fn adapt_statement(
    profile_id: &str,
    balance_id: &str,
    currency: &str,
    interval_start: &str,
    interval_end: &str,
    response: &Value,
) -> Result<WiseStatementPage, WiseStatementError> {
    let object = response
        .as_object()
        .ok_or(WiseStatementError::PartialResponse)?;
    let query = object
        .get("query")
        .and_then(Value::as_object)
        .ok_or(WiseStatementError::PartialResponse)?;
    let transactions = object
        .get("transactions")
        .and_then(Value::as_array)
        .ok_or(WiseStatementError::PartialResponse)?;
    let end_balance = object
        .get("endOfStatementBalance")
        .and_then(Value::as_object)
        .ok_or(WiseStatementError::PartialResponse)?;
    if let Some(requested_currency) = query.get("currency").and_then(Value::as_str) {
        if !requested_currency.trim().eq_ignore_ascii_case(currency) {
            return Err(WiseStatementError::InvalidResponse);
        }
    }
    if let Some(account_id) = query.get("accountId") {
        let expected = balance_id.trim();
        let matches = account_id
            .as_str()
            .map(|value| value.trim() == expected)
            .or_else(|| account_id.as_i64().map(|value| value.to_string() == expected))
            .unwrap_or(false);
        if !matches {
            return Err(WiseStatementError::InvalidResponse);
        }
    }
    let end_balance_minor =
        decimal_minor(end_balance.get("value").unwrap_or(&Value::Null)).ok_or(
            WiseStatementError::PartialResponse,
        )?;
    let period_start = query
        .get("intervalStart")
        .and_then(Value::as_str)
        .unwrap_or(interval_start)
        .to_string();
    let period_end = query
        .get("intervalEnd")
        .and_then(Value::as_str)
        .unwrap_or(interval_end)
        .to_string();
    let normalized_currency = currency.trim().to_ascii_uppercase();
    let mut rows = Vec::with_capacity(transactions.len());
    for transaction in transactions {
        let entry = transaction
            .as_object()
            .ok_or(WiseStatementError::InvalidResponse)?;
        let booking_date = entry
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or(WiseStatementError::InvalidResponse)?
            .to_string();
        let amount_minor = entry
            .get("amount")
            .and_then(|amount| amount.get("value"))
            .and_then(decimal_minor)
            .ok_or(WiseStatementError::InvalidResponse)?;
        let declared_direction = entry
            .get("type")
            .and_then(Value::as_str)
            .map(|value| value.trim().to_ascii_uppercase())
            .unwrap_or_default();
        let is_credit = match declared_direction.as_str() {
            "CREDIT" => true,
            "DEBIT" => false,
            _ => amount_minor >= 0,
        };
        let signed_minor = if is_credit {
            amount_minor.abs()
        } else {
            -amount_minor.abs()
        };
        let details = entry
            .get("details")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let details_type = details
            .get("type")
            .and_then(Value::as_str)
            .map(|value| value.trim().to_ascii_uppercase())
            .unwrap_or_else(|| "UNKNOWN".to_string());
        let reference = entry
            .get("referenceNumber")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let (fee_minor, fee_currency) = money_pair(entry.get("totalFees"));
        let fee_minor = fee_minor.map(i64::abs).unwrap_or(0);
        let (original_amount_minor, original_currency) = money_pair(details.get("amount"));
        let is_internal = matches!(
            details_type.as_str(),
            "CONVERSION" | "INCOMING_CROSS_BALANCE" | "OUTGOING_CROSS_BALANCE"
        );
        let is_fee = details_type == "ACCRUAL_CHARGE"
            || (signed_minor < 0
                && details_type == "UNKNOWN"
                && details
                    .get("description")
                    .and_then(Value::as_str)
                    .map(|text| text.to_ascii_lowercase().contains("fee"))
                    .unwrap_or(false));
        let conversion_link = if is_internal {
            let kind = if details_type == "CONVERSION" {
                "conversion"
            } else {
                "cross-balance"
            };
            reference
                .as_ref()
                .map(|value| format!("wise:{kind}:{profile_id}:{balance_id}:{value}"))
        } else {
            None
        };
        let conversion_rate = details
            .get("rate")
            .and_then(Value::as_f64)
            .map(|value| value.to_string());
        let customer_receipt = is_credit
            && signed_minor > 0
            && !is_internal
            && !is_fee
            && !matches!(
                details_type.as_str(),
                "BALANCE_INTEREST"
                    | "BALANCE_ADJUSTMENT"
                    | "CARD_CASHBACK"
                    | "CARD_ORDER_CHECKOUT"
                    | "INVESTMENT_TRADE_ORDER"
            );
        let movement_kind = if is_internal {
            "internal_balance_movement"
        } else if is_fee {
            "fee"
        } else if customer_receipt {
            "customer_receipt"
        } else if !is_credit && signed_minor < 0 {
            "customer_payment"
        } else {
            "other"
        };
        let source_key = reference.as_ref().map(|value| {
            format!("wise:{balance_id}:{normalized_currency}:{value}")
        });
        rows.push(WiseStatementRow {
            profile_id: profile_id.trim().to_string(),
            balance_id: balance_id.trim().to_string(),
            currency: normalized_currency.clone(),
            external_id: reference.clone(),
            source_key,
            source_reference: reference,
            booking_date,
            direction: if is_credit { "credit" } else { "debit" }.to_string(),
            amount_minor: signed_minor,
            original_currency: original_currency.or_else(|| Some(normalized_currency.clone())),
            original_amount_minor,
            fee_minor,
            fee_currency,
            conversion_link,
            conversion_rate,
            movement_kind: movement_kind.to_string(),
            is_internal_movement: is_internal,
            is_fee,
            is_customer_receipt: customer_receipt,
            description_masked: mask_description(
                details.get("description").and_then(Value::as_str),
            ),
        });
    }
    Ok(WiseStatementPage {
        profile_id: profile_id.trim().to_string(),
        balance_id: balance_id.trim().to_string(),
        currency: normalized_currency,
        period_start,
        period_end,
        end_balance_minor,
        complete: true,
        rows,
    })
}

pub fn merge_statement_pages(pages: &[WiseStatementPage]) -> MergedWiseStatements {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut merged = MergedWiseStatements::default();
    for page in pages {
        for row in &page.rows {
            let dedupe_key = row.source_key.clone().or_else(|| {
                row.external_id.as_ref().map(|external_id| {
                    format!(
                        "{}:{}:{}",
                        row.balance_id,
                        row.currency.to_ascii_uppercase(),
                        external_id
                    )
                })
            });
            if let Some(key) = dedupe_key {
                if !seen.insert(key) {
                    merged.duplicates_skipped += 1;
                    continue;
                }
            }
            if row.is_fee {
                merged.fee_rows += 1;
            }
            if row.is_internal_movement {
                merged.internal_movements += 1;
            }
            if row.is_customer_receipt {
                merged.customer_receipts += 1;
            }
            merged.rows.push(row.clone());
        }
    }
    merged
}

/// A grant is sufficient for statement reads only when at least one
/// read-only scope names the statement resource. An older balance-only grant
/// stays active for balance reads and requires explicit re-authorization.
pub fn has_statement_scope(scopes: &[String]) -> bool {
    scopes.iter().any(|scope| {
        is_read_only_scope(scope)
            && scope.trim().to_ascii_lowercase().contains("statement")
    })
}
