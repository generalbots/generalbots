//! TrueLayer Data API v1 connector policy and normalization (#4392).
//!
//! This module is pure: it never reads Vault, never performs network I/O and
//! never logs raw provider payloads. The HTTP adapter in `botintegrations`
//! calls these rules before returning sanitized data, and the shared importer
//! in `feed_core` owns duplicate detection and atomic commits.

use chrono::{DateTime, NaiveDate, SecondsFormat, TimeZone, Utc};
use chrono_tz::Tz;
use serde_json::Value;

pub const PROVIDER_SLUG: &str = "truelayer";
pub const API_VERSION: &str = "v1";
pub const DATA_BASE_URL: &str = "https://api.truelayer.com/data/v1";
pub const AUTH_URL: &str = "https://auth.truelayer.com/";
pub const TOKEN_URL: &str = "https://auth.truelayer.com/connect/token";

/// Read-only Data API scopes. Payment, mandate and transfer scopes are never
/// requested or accepted for a bank-feed connection.
pub const READ_ONLY_SCOPES: [&str; 4] = [
    "accounts",
    "balance",
    "transactions",
    "offline_access",
];

/// Explicit deployment allowlist. TrueLayer is not blanket-available across
/// every European market; unsupported countries stay unavailable.
pub const SUPPORTED_COUNTRIES: [&str; 11] = [
    "GB", "IE", "FR", "DE", "NL", "BE", "ES", "IT", "PT", "FI", "AT",
];
pub const SUPPORTED_CURRENCIES: [&str; 2] = ["GBP", "EUR"];
pub const BUSINESS_ACCOUNT_TYPES: [&str; 2] = ["business_checking", "business_savings"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TruelayerError {
    UnsupportedMarket {
        country: String,
        currency: String,
        account_type: String,
    },
    MissingAccountId,
    InvalidTimestamp,
    InvalidAmount(String),
    InvalidCurrency(String),
    InvalidTimezone,
    InvalidWindow,
    ScopeNotReadOnly(String),
    MissingPermission { permission: String },
    AccountNotGranted,
    ImportFailed(String),
}

impl TruelayerError {
    /// Sanitized code safe for logs, evidence and audit metadata.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedMarket { .. } => "unsupported_market",
            Self::MissingAccountId => "missing_account_id",
            Self::InvalidTimestamp => "invalid_timestamp",
            Self::InvalidAmount(_) => "invalid_amount",
            Self::InvalidCurrency(_) => "invalid_currency",
            Self::InvalidTimezone => "invalid_timezone",
            Self::InvalidWindow => "invalid_window",
            Self::ScopeNotReadOnly(_) => "scope_not_read_only",
            Self::MissingPermission { .. } => "missing_read_permission",
            Self::AccountNotGranted => "account_not_granted",
            Self::ImportFailed(_) => "import_failed",
        }
    }
}

impl std::fmt::Display for TruelayerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedMarket {
                country,
                currency,
                account_type,
            } => write!(
                formatter,
                "market is not enabled for this deployment: {country}/{currency}/{account_type}"
            ),
            Self::MissingAccountId => formatter.write_str("account id is required"),
            Self::InvalidTimestamp => formatter.write_str("timestamp is not a valid ISO date"),
            Self::InvalidAmount(reason) => write!(formatter, "invalid amount: {reason}"),
            Self::InvalidCurrency(reason) => write!(formatter, "invalid currency: {reason}"),
            Self::InvalidTimezone => formatter.write_str("invalid reporting timezone"),
            Self::InvalidWindow => formatter.write_str("invalid retrieval window"),
            Self::ScopeNotReadOnly(scope) => write!(formatter, "scope is not read-only: {scope}"),
            Self::MissingPermission { permission } => {
                write!(formatter, "grant is missing required read permission: {permission}")
            }
            Self::AccountNotGranted => formatter.write_str("account is not in the selected grant"),
            Self::ImportFailed(reason) => write!(formatter, "import failed: {reason}"),
        }
    }
}

impl std::error::Error for TruelayerError {}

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
    pub timezone: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruelayerImportContext {
    pub branch_id: String,
    pub environment: String,
    pub connection_id: String,
    pub account_id: String,
    pub currency: String,
    pub timezone: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruelayerRejectedRow {
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TruelayerRetrievalWindow {
    pub from_local: NaiveDate,
    pub to_local: NaiveDate,
    pub from_utc: DateTime<Utc>,
    pub to_utc: DateTime<Utc>,
}

impl TruelayerRetrievalWindow {
    pub fn from_query(&self) -> String {
        self.from_utc
            .to_rfc3339_opts(SecondsFormat::Secs, true)
    }

    pub fn to_query(&self) -> String {
        self.to_utc.to_rfc3339_opts(SecondsFormat::Secs, true)
    }
}

pub fn normalize_country(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

pub fn normalize_currency(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

pub fn expected_currency(country: &str) -> Option<&'static str> {
    let country = normalize_country(country);
    if country == "GB" {
        return Some("GBP");
    }
    if SUPPORTED_COUNTRIES.contains(&country.as_str()) {
        return Some("EUR");
    }
    None
}

pub fn default_timezone(country: &str) -> Option<&'static str> {
    match normalize_country(country).as_str() {
        "GB" => Some("Europe/London"),
        "IE" => Some("Europe/Dublin"),
        "FR" => Some("Europe/Paris"),
        "DE" => Some("Europe/Berlin"),
        "NL" => Some("Europe/Amsterdam"),
        "BE" => Some("Europe/Brussels"),
        "ES" => Some("Europe/Madrid"),
        "IT" => Some("Europe/Rome"),
        "PT" => Some("Europe/Lisbon"),
        "FI" => Some("Europe/Helsinki"),
        "AT" => Some("Europe/Vienna"),
        _ => None,
    }
}

pub fn normalize_account_type(raw: &str) -> Option<&'static str> {
    let normalized = raw
        .trim()
        .to_ascii_uppercase()
        .replace([' ', '-'], "_");
    match normalized.as_str() {
        "TRANSACTION" | "CURRENT" | "CHECKING" | "BUSINESS_CHECKING" => {
            Some("business_checking")
        }
        "SAVINGS" | "BUSINESS_SAVINGS" => Some("business_savings"),
        _ => None,
    }
}

/// True only when the provider is enabled for the deployment, the location is
/// in the explicit allowlist, the account currency matches that market, and
/// the account type is a supported business account.
pub fn market_supported(
    provider_enabled: bool,
    country: &str,
    currency: &str,
    account_type: &str,
) -> bool {
    if !provider_enabled {
        return false;
    }
    let country = normalize_country(country);
    let currency = normalize_currency(currency);
    let Some(expected) = expected_currency(&country) else {
        return false;
    };
    if expected != currency || !SUPPORTED_CURRENCIES.contains(&currency.as_str()) {
        return false;
    }
    normalize_account_type(account_type).is_some()
}

pub fn mask_text(value: &str, max_chars: usize) -> String {
    let mut output: Vec<char> = Vec::new();
    let mut run: Vec<char> = Vec::new();
    for character in value.trim().chars() {
        if character.is_ascii_digit() {
            run.push(character);
            continue;
        }
        flush_digit_run(&mut output, &mut run);
        if character.is_control() {
            continue;
        }
        output.push(character);
    }
    flush_digit_run(&mut output, &mut run);
    output
        .into_iter()
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_string()
}

fn flush_digit_run(output: &mut Vec<char>, run: &mut Vec<char>) {
    if run.is_empty() {
        return;
    }
    if run.len() >= 6 {
        output.extend("••••".chars());
        output.extend(run.iter().rev().take(4).rev());
    } else {
        output.extend(run.iter().copied());
    }
    run.clear();
}

pub fn masked_account(account: &Value) -> String {
    let raw = account
        .get("account_number")
        .and_then(|number| {
            number.as_str().or_else(|| {
                number.as_object().and_then(|object| {
                    ["number", "bban", "iban", "pan"]
                        .iter()
                        .find_map(|key| object.get(*key).and_then(Value::as_str))
                })
            })
        })
        .or_else(|| account.get("account_id").and_then(Value::as_str))
        .unwrap_or("");
    let compact: String = raw
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    if compact.len() <= 4 {
        return "••••".to_string();
    }
    let tail = &compact[compact.len() - 4..];
    format!("••••{tail}")
}

pub fn normalize_account(
    raw: &Value,
    deployment_country: &str,
    provider_enabled: bool,
) -> Result<NormalizedAccount, TruelayerError> {
    let account_id = raw
        .get("account_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(TruelayerError::MissingAccountId)?
        .to_string();
    let provider = raw.get("provider");
    let country = raw
        .get("country")
        .and_then(Value::as_str)
        .map(normalize_country)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| normalize_country(deployment_country));
    let currency = normalize_currency(
        raw.get("currency")
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let raw_account_type = raw
        .get("account_type")
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(account_type) = normalize_account_type(raw_account_type) else {
        return Err(TruelayerError::UnsupportedMarket {
            country,
            currency,
            account_type: mask_text(raw_account_type, 32),
        });
    };
    if !market_supported(provider_enabled, &country, &currency, account_type) {
        return Err(TruelayerError::UnsupportedMarket {
            country,
            currency,
            account_type: account_type.to_string(),
        });
    }
    let timezone = default_timezone(&country)
        .ok_or(TruelayerError::InvalidTimezone)?
        .to_string();
    let institution_id = raw
        .get("institution_id")
        .and_then(Value::as_str)
        .or_else(|| {
            provider
                .and_then(|value| value.get("provider_id"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let institution_name = raw
        .get("institution_name")
        .and_then(Value::as_str)
        .or_else(|| {
            provider
                .and_then(|value| value.get("display_name"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let display_name_masked = mask_text(
        raw.get("display_name")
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
        timezone,
    })
}

/// Convert an instant to the account's civil (reporting) date. This is
/// DST-aware because `chrono-tz` resolves the local offset at that instant.
pub fn local_booking_date(timestamp: &str, timezone: &str) -> Result<NaiveDate, TruelayerError> {
    let tz: Tz = timezone
        .trim()
        .parse()
        .map_err(|_| TruelayerError::InvalidTimezone)?;
    let parsed =
        DateTime::parse_from_rfc3339(timestamp.trim()).map_err(|_| TruelayerError::InvalidTimestamp)?;
    Ok(parsed.with_timezone(&tz).date_naive())
}

/// UTC start-inclusive / end-exclusive bounds for one civil day, honoring
/// daylight-saving transitions (23 or 25 hour days).
pub fn local_day_bounds(
    date: NaiveDate,
    timezone: &str,
) -> Result<(DateTime<Utc>, DateTime<Utc>), TruelayerError> {
    let tz: Tz = timezone
        .trim()
        .parse()
        .map_err(|_| TruelayerError::InvalidTimezone)?;
    let next = date.succ_opt().ok_or(TruelayerError::InvalidWindow)?;
    let start_naive = date
        .and_hms_opt(0, 0, 0)
        .ok_or(TruelayerError::InvalidWindow)?;
    let end_naive = next
        .and_hms_opt(0, 0, 0)
        .ok_or(TruelayerError::InvalidWindow)?;
    let start_local = tz
        .from_local_datetime(&start_naive)
        .earliest()
        .ok_or(TruelayerError::InvalidWindow)?;
    let end_local = tz
        .from_local_datetime(&end_naive)
        .earliest()
        .ok_or(TruelayerError::InvalidWindow)?;
    Ok((
        start_local.with_timezone(&Utc),
        end_local.with_timezone(&Utc),
    ))
}

/// Provider retrieval window with an explicit overlap so late-settling rows
/// at the edge are re-fetched. The shared importer deduplicates them by
/// stable source key and keeps the intended local booking date.
pub fn retrieval_window(
    start_date: NaiveDate,
    end_date_exclusive: NaiveDate,
    timezone: &str,
    overlap_days: i64,
) -> Result<TruelayerRetrievalWindow, TruelayerError> {
    if end_date_exclusive <= start_date {
        return Err(TruelayerError::InvalidWindow);
    }
    let overlap = overlap_days.max(0);
    let padded_start = start_date
        .checked_sub_signed(chrono::Duration::days(overlap))
        .ok_or(TruelayerError::InvalidWindow)?;
    let (from_utc, _) = local_day_bounds(padded_start, timezone)?;
    let (_, to_utc) = local_day_bounds(end_date_exclusive, timezone)?;
    Ok(TruelayerRetrievalWindow {
        from_local: padded_start,
        to_local: end_date_exclusive,
        from_utc,
        to_utc,
    })
}

pub use crate::truelayer_import::{
    import_truelayer_transactions, normalize_transaction, normalize_transactions,
    TruelayerImportOutcome,
};
pub use crate::truelayer_eligibility::*;
