//! Transaction normalization for the TrueLayer connector (#4392).
//!
//! Kept separate from `truelayer.rs` so both modules stay under the file-size
//! limit. Every normalized row is committed through the shared `feed_core`
//! importer, which keys entries by branch, provider, environment, account,
//! currency and external transaction id.

use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::Value;

use crate::feed_core::{FeedLedger, FeedStatus, FeedTransaction, ImportSummary, StagedImport};
use crate::feed_model::normalized_environment;
use crate::truelayer::{
    local_booking_date, mask_text, normalize_currency, TruelayerError, TruelayerImportContext,
    TruelayerRejectedRow, PROVIDER_SLUG,
};

/// Result of one normalized TrueLayer window committed through the shared
/// staged importer. `rejected` rows failed normalization and never reached the
/// ledger; missing provider identities are quarantined by `feed_core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruelayerImportOutcome {
    pub summary: ImportSummary,
    pub rejected: Vec<TruelayerRejectedRow>,
}

/// Normalize a raw TrueLayer transaction page and commit it atomically via the
/// shared importer. Overlapping retrieval windows are safe because every row
/// is keyed by branch, provider, environment, account, currency and provider
/// transaction id. Inactive consent leaves the ledger untouched.
pub fn import_truelayer_transactions(
    ledger: &mut FeedLedger,
    context: &TruelayerImportContext,
    run_id: &str,
    raw_results: &[Value],
    consent_active: bool,
) -> Result<TruelayerImportOutcome, TruelayerError> {
    if context.connection_id.trim().is_empty() {
        return Err(TruelayerError::ImportFailed(
            "connection id is required".to_string(),
        ));
    }
    if context.account_id.trim().is_empty() {
        return Err(TruelayerError::MissingAccountId);
    }
    let (rows, rejected) = normalize_transactions(context, raw_results);
    let mut staged = StagedImport::begin(
        run_id,
        context.connection_id.trim(),
        ledger.checkpoint.cursor.clone(),
    );
    staged.stage_final_page(None, rows);
    let summary = staged.commit(ledger, consent_active).map_err(|error| {
        TruelayerError::ImportFailed(error.to_string())
    })?;
    Ok(TruelayerImportOutcome { summary, rejected })
}

fn parse_decimal(value: Option<&Value>) -> Option<Decimal> {
    match value? {
        Value::Number(number) => number.to_string().parse::<Decimal>().ok(),
        Value::String(text) => text.trim().parse::<Decimal>().ok(),
        _ => None,
    }
}

fn to_minor(amount: Decimal) -> Result<i64, TruelayerError> {
    let scaled = amount * Decimal::from(100);
    if scaled.fract() != Decimal::ZERO {
        return Err(TruelayerError::InvalidAmount(
            "amount has more than two decimal places".to_string(),
        ));
    }
    scaled
        .to_i64()
        .ok_or_else(|| TruelayerError::InvalidAmount("amount is out of range".to_string()))
}

fn parse_status(raw: &Value) -> FeedStatus {
    if raw.get("is_pending").and_then(Value::as_bool) == Some(true) {
        return FeedStatus::Pending;
    }
    let status = raw
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match status.as_str() {
        "pending" | "authorisation_pending" | "authorization_pending" | "unsettled" => {
            FeedStatus::Pending
        }
        "removed" | "deleted" | "cancelled" | "canceled" => FeedStatus::Removed,
        "reversed" | "refunded" => FeedStatus::Reversed,
        _ => FeedStatus::Posted,
    }
}

fn reference_from(raw: &Value) -> Option<String> {
    raw.get("reference")
        .and_then(Value::as_str)
        .or_else(|| {
            raw.get("meta")
                .and_then(|meta| meta.get("reference"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            raw.get("meta")
                .and_then(|meta| meta.get("provider_reference"))
                .and_then(Value::as_str)
        })
        .or_else(|| {
            raw.get("meta")
                .and_then(|meta| meta.get("transaction_reference"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| mask_text(value, 120))
}

fn booking_date_from(raw: &Value, timezone: &str) -> Result<String, TruelayerError> {
    if let Some(timestamp) = raw.get("timestamp").and_then(Value::as_str) {
        return Ok(local_booking_date(timestamp, timezone)?
            .format("%Y-%m-%d")
            .to_string());
    }
    let date_text = raw
        .get("booking_date")
        .or_else(|| raw.get("date"))
        .and_then(Value::as_str)
        .ok_or(TruelayerError::InvalidTimestamp)?;
    let date = NaiveDate::parse_from_str(date_text.trim(), "%Y-%m-%d")
        .map_err(|_| TruelayerError::InvalidTimestamp)?;
    Ok(date.format("%Y-%m-%d").to_string())
}

pub fn normalize_transaction(
    context: &TruelayerImportContext,
    raw: &Value,
) -> Result<FeedTransaction, TruelayerError> {
    let currency = normalize_currency(
        raw.get("currency")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(context.currency.as_str()),
    );
    if currency.len() != 3 || !currency.chars().all(|character| character.is_ascii_alphabetic()) {
        return Err(TruelayerError::InvalidCurrency(
            "currency must be a three-letter ISO code".to_string(),
        ));
    }
    let amount = parse_decimal(raw.get("amount")).ok_or_else(|| {
        TruelayerError::InvalidAmount("amount is missing or not numeric".to_string())
    })?;
    let transaction_type = raw
        .get("transaction_type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    let signed = match transaction_type.as_str() {
        "CREDIT" => amount.abs(),
        "DEBIT" => -amount.abs(),
        _ => amount,
    };
    let amount_minor = to_minor(signed)?;
    let booking_date = booking_date_from(raw, &context.timezone)?;
    let value_date = raw
        .get("value_date")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let external_id = raw
        .get("transaction_id")
        .or_else(|| raw.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let revision = raw
        .get("revision")
        .or_else(|| raw.get("version"))
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_i64().and_then(|number| u64::try_from(number).ok()))
        })
        .unwrap_or(0);
    let description_masked = raw
        .get("description")
        .and_then(Value::as_str)
        .map(|value| mask_text(value, 120));
    let reversal_of = raw
        .get("reversal_of")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    Ok(FeedTransaction {
        branch_id: context.branch_id.trim().to_string(),
        provider_slug: PROVIDER_SLUG.to_string(),
        environment: normalized_environment(&context.environment),
        connection_id: context.connection_id.trim().to_string(),
        source_account_id: context.account_id.trim().to_string(),
        external_id,
        revision,
        status: parse_status(raw),
        amount_minor,
        currency,
        booking_date,
        value_date,
        source_reference: reference_from(raw),
        reversal_of,
        description_masked,
    })
}

pub fn normalize_transactions(
    context: &TruelayerImportContext,
    raw_results: &[Value],
) -> (Vec<FeedTransaction>, Vec<TruelayerRejectedRow>) {
    let mut transactions = Vec::new();
    let mut rejected = Vec::new();
    for raw in raw_results {
        match normalize_transaction(context, raw) {
            Ok(transaction) => transactions.push(transaction),
            Err(error) => rejected.push(TruelayerRejectedRow {
                reason: error.code(),
            }),
        }
    }
    (transactions, rejected)
}
