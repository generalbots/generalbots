//! Plaid read-only bank-feed policy, eligibility and normalization (#4391).
//!
//! This module is pure: it never reads Vault, never performs network I/O and
//! never logs raw provider payloads. The HTTP adapter in `botintegrations`
//! calls these rules before returning sanitized data, and the shared importer
//! in `feed_core` owns duplicate detection and atomic commits.
//!
//! Plaid Transactions Sync returns one cursor per Item while access is granted
//! per account. The cursor stays at Item scope and every added, modified and
//! removed row is filtered against the selected account grants. Posted rows
//! supersede their pending_transaction_id reference without duplicating writes.

mod plaid_eligibility;
mod plaid_import;
mod plaid_state;

pub use plaid_eligibility::*;
pub use plaid_import::*;
pub use plaid_state::*;

use serde_json::Value;

pub const PROVIDER_SLUG: &str = "plaid";
pub const SANDBOX_BASE_URL: &str = "https://sandbox.plaid.com";
pub const PRODUCTION_BASE_URL: &str = "https://production.plaid.com";
pub const HOSTED_LINK_BASE_URL: &str = "https://hosted.plaid.com/link";

/// Countries with an explicit Plaid/Transactions evaluation path. Canadian
/// availability is validated independently from US availability.
pub const SUPPORTED_COUNTRIES: [&str; 2] = ["US", "CA"];
pub const SUPPORTED_CURRENCIES: [&str; 2] = ["USD", "CAD"];
pub const BUSINESS_ACCOUNT_TYPES: [&str; 2] = ["business_checking", "business_savings"];

/// Read-only products/scopes requested from Plaid Link. Transfer, funding,
/// payment initiation, auth/identity and investment products are excluded.
pub const READ_ONLY_PRODUCTS: [&str; 1] = ["transactions"];
pub const READ_ONLY_SCOPES: [&str; 3] = [
    "accounts.read",
    "balances.read",
    "transactions.read",
];

pub const LIMIT_UNSUPPORTED_COUNTRY: &str = "unsupported_country";
pub const LIMIT_MISSING_TRANSACTIONS_PRODUCT: &str = "missing_transactions_product";
pub const LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT: &str = "unsupported_business_account";
pub const LIMIT_ACCOUNT_NOT_GRANTED: &str = "account_not_granted";
pub const LIMIT_MISSING_PERMISSION: &str = "missing_read_permission";
pub const LIMIT_CURRENCY_MISMATCH: &str = "currency_mismatch";
pub const LIMIT_UNSUPPORTED_ACCOUNT_TYPE: &str = "unsupported_account_type";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaidError {
    MissingAccountId,
    MissingInstitutionId,
    UnsupportedCountry { country: String },
    UnsupportedMarket {
        country: String,
        currency: String,
        account_type: String,
    },
    MissingTransactionsProduct { institution_id: String },
    UnsupportedBusinessAccount { institution_id: String },
    CurrencyMismatch { country: String, currency: String },
    MissingPermission { permission: String },
    AccountNotGranted,
    InvalidEnvironment(String),
    ForbiddenProduct(String),
    InvalidAmount(String),
    InvalidCurrency(String),
    InvalidDate,
    InvalidItemScope,
    ConsentRevoked,
    MutationDuringPagination,
    RateLimited,
    ItemLoginRequired,
    InstitutionDown,
    ProductUnavailable,
    IncompletePages,
    IncompleteRun(String),
    Shared(String),
}

impl PlaidError {
    /// Sanitized code safe for logs, evidence and audit metadata.
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingAccountId => "missing_account_id",
            Self::MissingInstitutionId => "missing_institution_id",
            Self::UnsupportedCountry { .. } => LIMIT_UNSUPPORTED_COUNTRY,
            Self::UnsupportedMarket { .. } => "unsupported_market",
            Self::MissingTransactionsProduct { .. } => LIMIT_MISSING_TRANSACTIONS_PRODUCT,
            Self::UnsupportedBusinessAccount { .. } => LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT,
            Self::CurrencyMismatch { .. } => LIMIT_CURRENCY_MISMATCH,
            Self::MissingPermission { .. } => LIMIT_MISSING_PERMISSION,
            Self::AccountNotGranted => LIMIT_ACCOUNT_NOT_GRANTED,
            Self::InvalidEnvironment(_) => "invalid_environment",
            Self::ForbiddenProduct(_) => "forbidden_product",
            Self::InvalidAmount(_) => "invalid_amount",
            Self::InvalidCurrency(_) => "invalid_currency",
            Self::InvalidDate => "invalid_date",
            Self::InvalidItemScope => "item_scope_mismatch",
            Self::ConsentRevoked => "consent_revoked",
            Self::MutationDuringPagination => "transactions_sync_mutation_during_pagination",
            Self::RateLimited => "provider_rate_limited",
            Self::ItemLoginRequired => "reauthorization_required",
            Self::InstitutionDown => "institution_down",
            Self::ProductUnavailable => "product_unavailable",
            Self::IncompletePages => "import_incomplete",
            Self::IncompleteRun(_) => "import_incomplete",
            Self::Shared(_) => "import_failed",
        }
    }

    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::RateLimited | Self::InstitutionDown | Self::ProductUnavailable)
    }
}

impl std::fmt::Display for PlaidError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingAccountId => formatter.write_str("account id is required"),
            Self::MissingInstitutionId => formatter.write_str("institution id is required"),
            Self::UnsupportedCountry { country } => write!(
                formatter,
                "Plaid institution is not available in a supported country (US or CA): {country}"
            ),
            Self::UnsupportedMarket {
                country,
                currency,
                account_type,
            } => write!(
                formatter,
                "Plaid account is not supported for this deployment: {country}/{currency}/{account_type}"
            ),
            Self::MissingTransactionsProduct { institution_id } => write!(
                formatter,
                "Plaid institution {institution_id} does not list the Transactions product; transaction history cannot be imported"
            ),
            Self::UnsupportedBusinessAccount { institution_id } => write!(
                formatter,
                "Plaid institution {institution_id} does not support business accounts for read-only transaction feeds"
            ),
            Self::CurrencyMismatch { country, currency } => write!(
                formatter,
                "Plaid account currency {currency} does not match the selected country {country}"
            ),
            Self::MissingPermission { permission } => write!(
                formatter,
                "Plaid grant is missing the required read permission: {permission}"
            ),
            Self::AccountNotGranted => {
                formatter.write_str("Plaid account is not in the selected grant")
            }
            Self::InvalidEnvironment(reason) => {
                write!(formatter, "invalid Plaid environment: {reason}")
            }
            Self::ForbiddenProduct(product) => {
                write!(formatter, "Plaid product is not allowed for read-only feeds: {product}")
            }
            Self::InvalidAmount(reason) => write!(formatter, "invalid amount: {reason}"),
            Self::InvalidCurrency(reason) => write!(formatter, "invalid currency: {reason}"),
            Self::InvalidDate => formatter.write_str("transaction date is not a valid ISO date"),
            Self::InvalidItemScope => {
                formatter.write_str("Plaid sync cursor belongs to another Item")
            }
            Self::ConsentRevoked => formatter.write_str("banking consent is no longer active"),
            Self::MutationDuringPagination => {
                formatter.write_str("Plaid transaction data mutated during pagination")
            }
            Self::RateLimited => formatter.write_str("Plaid rate limited this refresh"),
            Self::ItemLoginRequired => {
                formatter.write_str("Plaid Item requires reauthorization")
            }
            Self::InstitutionDown => formatter.write_str("Plaid institution is temporarily unavailable"),
            Self::ProductUnavailable => {
                formatter.write_str("Plaid product is unavailable for this Item")
            }
            Self::IncompletePages => {
                formatter.write_str("Plaid transaction pages were incomplete")
            }
            Self::IncompleteRun(reason) => write!(formatter, "Plaid import incomplete: {reason}"),
            Self::Shared(reason) => write!(formatter, "Plaid import failed: {reason}"),
        }
    }
}

impl std::error::Error for PlaidError {}

pub fn normalize_country(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

pub fn normalize_currency(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

pub fn normalize_environment(raw: &str) -> Result<&'static str, PlaidError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "sandbox" => Ok("sandbox"),
        "production" | "live" => Ok("production"),
        other => Err(PlaidError::InvalidEnvironment(other.to_string())),
    }
}

pub fn environment_base_url(environment: &str) -> Result<&'static str, PlaidError> {
    match normalize_environment(environment)? {
        "sandbox" => Ok(SANDBOX_BASE_URL),
        "production" => Ok(PRODUCTION_BASE_URL),
        _ => Err(PlaidError::InvalidEnvironment(environment.to_string())),
    }
}

pub fn hosted_link_url(link_token: &str) -> String {
    format!(
        "{HOSTED_LINK_BASE_URL}?link_token={}",
        urlencoding_encode(link_token)
    )
}

fn urlencoding_encode(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(byte as char)
            }
            _ => output.push_str(&format!("%{byte:02X}")),
        }
    }
    output
}

pub fn expected_currency(country: &str) -> Option<&'static str> {
    match normalize_country(country).as_str() {
        "US" => Some("USD"),
        "CA" => Some("CAD"),
        _ => None,
    }
}

pub fn normalize_account_type(raw: &str) -> Option<&'static str> {
    let normalized = raw
        .trim()
        .to_ascii_uppercase()
        .replace([' ', '-', '/'], "_");
    match normalized.as_str() {
        "TRANSACTION" | "CURRENT" | "CHECKING" | "BUSINESS_CHECKING"
        | "DEPOSITORY_CHECKING" | "DEPOSITORY" => Some("business_checking"),
        "SAVINGS" | "BUSINESS_SAVINGS" | "DEPOSITORY_SAVINGS" => Some("business_savings"),
        _ => None,
    }
}

pub(crate) fn normalize_plaid_account_type(raw: &Value) -> Option<&'static str> {
    if let Some(explicit) = raw.get("account_type").and_then(Value::as_str) {
        return normalize_account_type(explicit);
    }
    let kind = raw
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let subtype = raw
        .get("subtype")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match (kind.as_str(), subtype.as_str()) {
        ("depository", "checking") => Some("business_checking"),
        ("depository", "savings") => Some("business_savings"),
        _ => None,
    }
}

/// True only when the provider is enabled for the deployment, the location is
/// in the explicit US/CA allowlist, the account currency matches that market,
/// and the account type is a supported business account.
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

pub fn masked_account(raw: &Value) -> String {
    if let Some(mask) = raw
        .get("mask")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| value.len() == 4 && value.chars().all(|c| c.is_ascii_digit()))
    {
        return format!("••••{mask}");
    }
    let raw_number = raw
        .get("account_number")
        .and_then(Value::as_str)
        .or_else(|| raw.get("account_id").and_then(Value::as_str))
        .unwrap_or("");
    let compact: String = raw_number
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    if compact.len() <= 4 {
        return "••••".to_string();
    }
    let tail = &compact[compact.len() - 4..];
    format!("••••{tail}")
}

pub fn build_link_token_payload(
    client_id: &str,
    secret: &str,
    client_user_id: &str,
    country: &str,
    language: &str,
    webhook: Option<&str>,
    redirect_uri: Option<&str>,
) -> Result<Value, PlaidError> {
    if client_id.trim().is_empty() || secret.trim().is_empty() {
        return Err(PlaidError::InvalidEnvironment(
            "client_id and secret are required".to_string(),
        ));
    }
    if client_user_id.trim().is_empty() {
        return Err(PlaidError::InvalidItemScope);
    }
    let country = normalize_country(country);
    if !SUPPORTED_COUNTRIES.contains(&country.as_str()) {
        return Err(PlaidError::UnsupportedCountry { country });
    }
    let mut payload = serde_json::json!({
        "client_id": client_id.trim(),
        "secret": secret.trim(),
        "user": { "client_user_id": client_user_id.trim() },
        "client_name": "General Bots",
        "products": READ_ONLY_PRODUCTS,
        "country_codes": [country],
        "language": if language.trim().is_empty() { "en" } else { language.trim() },
        "transactions": { "days_requested": 90 }
    });
    if let Some(webhook) = webhook.map(str::trim).filter(|value| value.starts_with("https://")) {
        payload["webhook"] = Value::String(webhook.to_string());
    }
    if let Some(redirect) = redirect_uri.map(str::trim).filter(|value| {
        value.starts_with("https://") || value.starts_with("http://localhost")
    }) {
        payload["redirect_uri"] = Value::String(redirect.to_string());
    }
    Ok(payload)
}
