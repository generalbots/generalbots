//! Plaid account and transaction normalization into the shared feed model (#4391).

use chrono::NaiveDate;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde_json::Value;

use crate::feed_core::{FeedStatus, FeedTransaction};
use crate::plaid::{
    expected_currency, mask_text, masked_account, market_supported, normalize_country,
    normalize_currency, normalize_plaid_account_type, PlaidError, PROVIDER_SLUG,
    SUPPORTED_CURRENCIES,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedAccount {
    pub provider_account_id: String,
    pub institution_id: Option<String>,
    pub institution_name: Option<String>,
    pub display_name_masked: String,
    pub masked_account: String,
    pub currency: String,
    pub country: String,
    pub account_type: String,
}

impl NormalizedAccount {
    /// Identity keeps institution, account id, country and currency separate so
    /// two institutions or currencies can never collapse into one row.
    pub fn identity_key(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}",
            PROVIDER_SLUG,
            self.institution_id.as_deref().unwrap_or(""),
            self.country,
            self.currency,
            self.provider_account_id
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidImportContext {
    pub branch_id: String,
    pub connection_id: String,
    pub environment: String,
    pub account_id: String,
    pub currency: String,
    pub country: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidRejectedRow {
    pub reason: &'static str,
}

pub fn normalize_account(
    raw: &Value,
    deployment_country: &str,
    provider_enabled: bool,
) -> Result<NormalizedAccount, PlaidError> {
    let account_id = raw
        .get("account_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(PlaidError::MissingAccountId)?
        .to_string();
    let institution = raw.get("institution");
    let institution_id = raw
        .get("institution_id")
        .and_then(Value::as_str)
        .or_else(|| institution.and_then(|value| value.get("institution_id")).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let institution_name = raw
        .get("institution_name")
        .and_then(Value::as_str)
        .or_else(|| institution.and_then(|value| value.get("name")).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let country = raw
        .get("country")
        .or_else(|| raw.get("country_code"))
        .and_then(Value::as_str)
        .map(normalize_country)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| normalize_country(deployment_country));
    let balances = raw.get("balances");
    let currency = normalize_currency(
        raw.get("currency")
            .or_else(|| raw.get("iso_currency_code"))
            .and_then(Value::as_str)
            .or_else(|| {
                balances
                    .and_then(|value| value.get("iso_currency_code"))
                    .and_then(Value::as_str)
            })
            .or_else(|| {
                balances
                    .and_then(|value| value.get("unofficial_currency_code"))
                    .and_then(Value::as_str)
            })
            .unwrap_or(""),
    );
    let Some(account_type) = normalize_plaid_account_type(raw) else {
        let raw_type = raw
            .get("account_type")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                let kind = raw.get("type").and_then(Value::as_str).unwrap_or("unknown");
                let subtype = raw.get("subtype").and_then(Value::as_str).unwrap_or("unknown");
                Some(format!("{kind}/{subtype}"))
            })
            .unwrap_or_else(|| "unknown".to_string());
        return Err(PlaidError::UnsupportedMarket {
            country: if country.is_empty() { "unknown".to_string() } else { country },
            currency: if currency.is_empty() { "unknown".to_string() } else { currency },
            account_type: mask_text(&raw_type, 40),
        });
    };
    let Some(expected) = expected_currency(&country) else {
        return Err(PlaidError::UnsupportedCountry { country });
    };
    if currency != expected {
        return Err(PlaidError::CurrencyMismatch { country, currency });
    }
    if !market_supported(provider_enabled, &country, &currency, account_type) {
        return Err(PlaidError::UnsupportedMarket {
            country,
            currency,
            account_type: account_type.to_string(),
        });
    }
    let display_name_masked = mask_text(
        raw.get("name")
            .or_else(|| raw.get("official_name"))
            .and_then(Value::as_str)
            .unwrap_or(""),
        80,
    );
    Ok(NormalizedAccount {
        provider_account_id: account_id,
        institution_id,
        institution_name,
        display_name_masked,
        masked_account: masked_account(raw),
        currency,
        country,
        account_type: account_type.to_string(),
    })
}

fn parse_decimal(value: Option<&Value>) -> Option<Decimal> {
    match value? {
        Value::Number(number) => number.to_string().parse::<Decimal>().ok(),
        Value::String(text) => text.trim().parse::<Decimal>().ok(),
        _ => None,
    }
}

fn to_minor(amount: Decimal, currency: &str) -> Result<i64, PlaidError> {
    if !SUPPORTED_CURRENCIES.contains(&currency) {
        return Err(PlaidError::InvalidCurrency(
            "currency must be a supported three-letter ISO code (USD or CAD)".to_string(),
        ));
    }
    let scaled = amount * Decimal::from(100);
    if scaled.fract() != Decimal::ZERO {
        return Err(PlaidError::InvalidAmount(
            "amount has more than two decimal places".to_string(),
        ));
    }
    scaled
        .to_i64()
        .ok_or_else(|| PlaidError::InvalidAmount("amount is out of range".to_string()))
}

fn parse_transaction_date(raw: &Value) -> Result<String, PlaidError> {
    let date_text = raw
        .get("date")
        .or_else(|| raw.get("booking_date"))
        .and_then(Value::as_str)
        .ok_or(PlaidError::InvalidDate)?;
    let date = NaiveDate::parse_from_str(date_text.trim(), "%Y-%m-%d")
        .map_err(|_| PlaidError::InvalidDate)?;
    Ok(date.format("%Y-%m-%d").to_string())
}

/// True for Plaid's pending rows. Plaid's `pending` flag is authoritative;
/// missing values fall back to explicit status fields.
pub fn is_pending_transaction(raw: &Value) -> bool {
    if let Some(pending) = raw.get("pending").and_then(Value::as_bool) {
        return pending;
    }
    matches!(
        raw.get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "pending" | "unsettled"
    )
}

/// Normalize one Plaid transaction into the shared feed model. Plaid amounts
/// are positive for outflows, so the sign is inverted: positive feed amounts
/// are credits received into the account. Currency is never invented when the
/// provider and account both omit it.
pub fn normalize_transaction(
    context: &PlaidImportContext,
    raw: &Value,
) -> Result<FeedTransaction, PlaidError> {
    let currency = normalize_currency(
        raw.get("iso_currency_code")
            .or_else(|| raw.get("unofficial_currency_code"))
            .or_else(|| raw.get("currency"))
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(context.currency.as_str()),
    );
    if !SUPPORTED_CURRENCIES.contains(&currency.as_str()) {
        return Err(PlaidError::InvalidCurrency(
            "currency must be a supported three-letter ISO code (USD or CAD)".to_string(),
        ));
    }
    let amount = parse_decimal(raw.get("amount"))
        .ok_or_else(|| PlaidError::InvalidAmount("amount is missing or not numeric".to_string()))?;
    // Plaid: positive amount = money leaving the account (debit).
    let amount_minor = to_minor(-amount, &currency)?;
    let booking_date = parse_transaction_date(raw)?;
    let external_id = raw
        .get("transaction_id")
        .or_else(|| raw.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let pending_reference = raw
        .get("pending_transaction_id")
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
        .get("merchant_name")
        .and_then(Value::as_str)
        .or_else(|| raw.get("name").and_then(Value::as_str))
        .map(|value| mask_text(value, 120));
    let value_date = raw
        .get("authorized_date")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let status = if is_pending_transaction(raw) {
        FeedStatus::Pending
    } else {
        FeedStatus::Posted
    };
    Ok(FeedTransaction {
        branch_id: context.branch_id.trim().to_string(),
        provider_slug: PROVIDER_SLUG.to_string(),
        environment: crate::feed_model::normalized_environment(&context.environment),
        connection_id: context.connection_id.trim().to_string(),
        source_account_id: context.account_id.trim().to_string(),
        external_id,
        revision,
        status,
        amount_minor,
        currency,
        booking_date,
        value_date,
        source_reference: pending_reference,
        reversal_of: None,
        description_masked,
    })
}

pub fn normalize_transactions(
    context: &PlaidImportContext,
    raw_results: &[Value],
) -> (Vec<FeedTransaction>, Vec<PlaidRejectedRow>) {
    let mut transactions = Vec::new();
    let mut rejected = Vec::new();
    for raw in raw_results {
        match normalize_transaction(context, raw) {
            Ok(transaction) => transactions.push(transaction),
            Err(error) => rejected.push(PlaidRejectedRow {
                reason: error.code(),
            }),
        }
    }
    (transactions, rejected)
}
