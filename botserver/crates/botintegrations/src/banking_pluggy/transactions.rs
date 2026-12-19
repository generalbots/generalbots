use std::collections::BTreeSet;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::Value;

use botbanking::feed_core::{FeedBalance, FeedStatus, FeedTransaction};

use super::accounts::optional_text;
use super::{normalize_environment, PLUGGY_PROVIDER};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluggyTransactionPage {
    pub rows: Vec<Value>,
    pub next_cursor: Option<String>,
    pub complete: bool,
}

/// Apply Pluggy cursor semantics: `nextPage` (or `nextCursor`) null/empty
/// closes the snapshot; any non-empty value is passed back unchanged.
pub fn parse_transaction_page(raw: &Value) -> Result<PluggyTransactionPage, String> {
    let rows = raw
        .get("results")
        .or_else(|| raw.get("items"))
        .or_else(|| raw.get("transactions"))
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| raw.as_array().cloned())
        .ok_or_else(|| "transaction page results are missing".to_string())?;
    let next_cursor = [
        raw.get("nextPage"),
        raw.get("nextCursor"),
        raw.get("next_page"),
        raw.get("pagination").and_then(|value| value.get("nextPage")),
    ]
    .into_iter()
    .flatten()
    .find_map(|value| value.as_str())
    .map(str::trim)
    .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("null"))
    .map(str::to_string);
    Ok(PluggyTransactionPage {
        rows,
        complete: next_cursor.is_none(),
        next_cursor,
    })
}

#[derive(Debug, Clone)]
pub struct PluggyCursorGuard {
    seen: BTreeSet<String>,
    pages: usize,
    max_pages: usize,
}

impl PluggyCursorGuard {
    pub fn new(max_pages: usize) -> Self {
        Self {
            seen: BTreeSet::new(),
            pages: 0,
            max_pages: max_pages.max(1),
        }
    }

    pub fn register(&mut self, cursor: Option<&str>) -> Result<(), String> {
        if self.pages >= self.max_pages {
            return Err("provider_cursor_page_limit".to_string());
        }
        if let Some(cursor) = cursor.map(str::trim).filter(|value| !value.is_empty()) {
            if !self.seen.insert(cursor.to_string()) {
                return Err("provider_cursor_loop".to_string());
            }
        }
        self.pages += 1;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluggyMappingContext {
    pub branch_id: String,
    pub connection_id: String,
    pub environment: String,
    pub account_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedPluggyTransaction {
    pub transaction: FeedTransaction,
    pub bank_reference: Option<String>,
    pub booking_time: Option<String>,
    pub fee_minor: i64,
    pub pix_receipt_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluggyMapError {
    MissingAccountId,
    InvalidCurrency,
    UnsupportedCurrency(String),
    MissingBookingDate,
    InvalidAmount,
}

impl PluggyMapError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingAccountId => "missing_account_id",
            Self::InvalidCurrency => "invalid_currency",
            Self::UnsupportedCurrency(_) => "unsupported_currency",
            Self::MissingBookingDate => "missing_booking_date",
            Self::InvalidAmount => "invalid_amount",
        }
    }
}

fn parse_decimal(value: Option<&Value>) -> Option<Decimal> {
    match value? {
        Value::Number(number) => number.to_string().parse::<Decimal>().ok(),
        Value::String(text) => text.trim().parse::<Decimal>().ok(),
        _ => None,
    }
}

fn to_minor(amount: Decimal) -> Result<i64, PluggyMapError> {
    let scaled = amount * Decimal::from(100);
    if scaled.fract() != Decimal::ZERO {
        return Err(PluggyMapError::InvalidAmount);
    }
    scaled.to_i64().ok_or(PluggyMapError::InvalidAmount)
}

fn parse_fee_minor(raw: &Value) -> Result<i64, PluggyMapError> {
    let mut total = Decimal::ZERO;
    for key in ["fee", "feeAmount", "charge", "tariff"] {
        if let Some(amount) = parse_decimal(raw.get(key)) {
            total += amount.abs();
        }
    }
    if let Some(fees) = raw.get("fees") {
        match fees {
            Value::Array(items) => {
                for item in items {
                    let amount = parse_decimal(Some(item))
                        .or_else(|| parse_decimal(item.get("amount")))
                        .ok_or(PluggyMapError::InvalidAmount)?;
                    total += amount.abs();
                }
            }
            other => {
                let amount = parse_decimal(Some(other)).ok_or(PluggyMapError::InvalidAmount)?;
                total += amount.abs();
            }
        }
    }
    to_minor(total)
}

fn sanitize_description(raw: Option<String>) -> Option<String> {
    let raw = raw?;
    let mut characters: Vec<char> = Vec::new();
    let mut digits = 0usize;
    for character in raw.trim().chars() {
        if character.is_ascii_digit() {
            digits += 1;
            if digits <= 4 {
                characters.push(character);
            } else if digits == 5 {
                for _ in 0..4 {
                    characters.pop();
                }
                characters.extend("••••".chars());
            }
            continue;
        }
        digits = 0;
        if !character.is_control() {
            characters.push(character);
        }
    }
    let text: String = characters.into_iter().take(120).collect();
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn booking_date_from(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return parsed.format("%Y-%m-%d").to_string();
    }
    if trimmed.len() >= 10
        && trimmed.as_bytes().get(4) == Some(&b'-')
        && trimmed.as_bytes().get(7) == Some(&b'-')
    {
        return trimmed[..10].to_string();
    }
    trimmed.to_string()
}

fn map_status(raw: &Value) -> FeedStatus {
    if raw.get("isPending").and_then(Value::as_bool) == Some(true) {
        return FeedStatus::Pending;
    }
    let status = optional_text(raw, &["status", "lifecycleStatus", "state"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    if status.contains("pending")
        || status.contains("authoriz")
        || status.contains("schedul")
        || status.contains("process")
    {
        return FeedStatus::Pending;
    }
    if status.contains("remov") || status.contains("delet") || status.contains("cancel") {
        return FeedStatus::Removed;
    }
    if status.contains("revers") || status.contains("refund") {
        return FeedStatus::Reversed;
    }
    FeedStatus::parse(&status).unwrap_or(FeedStatus::Pending)
}

/// Map one Pluggy transaction into the shared importer record. BRL is the only
/// supported currency; Pix receipts are incoming records only; fees stay
/// available in `fee_minor` without changing the credited amount.
pub fn map_transaction(
    raw: &Value,
    context: &PluggyMappingContext,
) -> Result<MappedPluggyTransaction, PluggyMapError> {
    let account_id = context.account_id.trim();
    if account_id.is_empty() {
        return Err(PluggyMapError::MissingAccountId);
    }
    let currency = optional_text(raw, &["currencyCode", "currency"])
        .unwrap_or_default()
        .to_ascii_uppercase();
    if currency.is_empty() {
        return Err(PluggyMapError::InvalidCurrency);
    }
    if currency != "BRL" {
        return Err(PluggyMapError::UnsupportedCurrency(currency));
    }
    let booking_time = optional_text(
        raw,
        &[
            "bookingDate",
            "bookingTime",
            "date",
            "paymentDate",
            "postedAt",
            "createdAt",
        ],
    );
    let booking_date = booking_time
        .as_deref()
        .map(booking_date_from)
        .ok_or(PluggyMapError::MissingBookingDate)?;
    let amount = parse_decimal(
        raw.get("amount")
            .or_else(|| raw.get("amountInAccountCurrency")),
    )
    .ok_or(PluggyMapError::InvalidAmount)?;
    let direction = optional_text(raw, &["creditDebitType", "direction", "nature", "type"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_debit = direction.contains("debit")
        || direction.contains("saida")
        || direction.contains("out");
    let mut signed = if is_debit {
        -amount.abs()
    } else if direction.contains("credit")
        || direction.contains("entrada")
        || direction.contains("in")
    {
        amount.abs()
    } else {
        amount
    };
    let pix_receipt_id = optional_text(
        raw,
        &[
            "pixReceiptId",
            "pixEndToEndId",
            "endToEndId",
            "end_to_end_id",
            "receiptId",
        ],
    );
    if pix_receipt_id.is_some() && !is_debit {
        signed = signed.abs();
    }
    let amount_minor = to_minor(signed)?;
    let fee_minor = parse_fee_minor(raw)?;
    let bank_reference = optional_text(
        raw,
        &[
            "providerCode",
            "providerId",
            "bankReference",
            "reference",
            "documentNumber",
            "sourceReference",
        ],
    );
    let external_id = optional_text(raw, &["id", "transactionId", "externalId"]);
    let reversal_of = optional_text(raw, &["reversalOf", "reversedTransactionId", "originalTransactionId"]);
    let description = optional_text(raw, &["description", "descriptionRaw", "memo", "name"]);
    let value_date = optional_text(raw, &["valueDate", "paymentDate"])
        .map(|value| booking_date_from(&value))
        .filter(|value| value != &booking_date);
    let environment = normalize_environment(Some(&context.environment))
        .unwrap_or_else(|_| "sandbox".to_string());
    let transaction = FeedTransaction {
        branch_id: context.branch_id.trim().to_string(),
        provider_slug: PLUGGY_PROVIDER.to_string(),
        environment,
        connection_id: context.connection_id.trim().to_string(),
        source_account_id: account_id.to_string(),
        external_id,
        revision: raw
            .get("revision")
            .or_else(|| raw.get("version"))
            .and_then(Value::as_u64)
            .unwrap_or(1),
        status: map_status(raw),
        amount_minor,
        currency,
        booking_date,
        value_date,
        source_reference: bank_reference.clone().or_else(|| pix_receipt_id.clone()),
        reversal_of,
        description_masked: sanitize_description(description),
    };
    Ok(MappedPluggyTransaction {
        transaction,
        bank_reference,
        booking_time,
        fee_minor,
        pix_receipt_id,
    })
}

fn lookup_balance<'a>(raw: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(rest) = key.strip_prefix("balance.") {
        return raw.get("balance").and_then(|value| value.get(rest));
    }
    raw.get(key).or_else(|| {
        raw.get("balance")
            .filter(|value| value.is_object())
            .or_else(|| raw.get("balances").filter(|value| value.is_object()))
            .and_then(|value| value.get(key))
    })
}

pub fn map_balance(raw: &Value, context: &PluggyMappingContext) -> Option<FeedBalance> {
    let account_id = context.account_id.trim();
    if account_id.is_empty() {
        return None;
    }
    let currency = optional_text(raw, &["currencyCode", "currency"])
        .unwrap_or_else(|| "BRL".to_string())
        .to_ascii_uppercase();
    if currency != "BRL" {
        return None;
    }
    let parse_side = |keys: &[&str]| -> Option<i64> {
        let value = keys.iter().find_map(|key| lookup_balance(raw, key))?;
        parse_decimal(Some(value)).and_then(|amount| to_minor(amount).ok())
    };
    let available_minor = parse_side(&[
        "available",
        "availableBalance",
        "available_balance",
        "balance.available",
    ]);
    let booked_minor = parse_side(&["booked", "bookedBalance", "balance", "amount"]);
    let environment = normalize_environment(Some(&context.environment))
        .unwrap_or_else(|_| "sandbox".to_string());
    Some(FeedBalance {
        branch_id: context.branch_id.trim().to_string(),
        provider_slug: PLUGGY_PROVIDER.to_string(),
        environment,
        source_account_id: account_id.to_string(),
        currency,
        available_minor,
        booked_minor,
        as_of: optional_text(raw, &["asOf", "updatedAt", "fetchedAt"]),
    })
}
