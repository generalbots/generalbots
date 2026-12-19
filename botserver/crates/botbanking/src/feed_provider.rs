//! Provider-neutral read-only bank-feed contract (#4387).
//!
//! Adapters normalize every provider response into these types before the
//! staged importer sees it. Amounts are exact signed minor units in the
//! original currency; available and booked balances stay distinct; missing
//! identifiers are never fabricated.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::feed_model::{normalized_environment, FeedTransaction};

/// Trusted server-side context bound to one connection scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderContext {
    pub org_id: String,
    pub branch_id: String,
    pub bot_id: String,
    pub owner_user_id: String,
    pub connection_id: String,
    pub provider_slug: String,
    pub environment: String,
    /// Server-side credential envelope loaded from Vault for adapters that
    /// need provider credentials. Never serialized into outcomes or logs.
    pub credential_envelope: Option<String>,
}

impl ProviderContext {
    pub fn normalized(&self) -> Self {
        Self {
            provider_slug: self.provider_slug.trim().to_ascii_lowercase(),
            environment: normalized_environment(&self.environment),
            ..self.clone()
        }
    }
}

/// Stable authorized account identity. Masked label only, never a full
/// account number or online banking credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderAccount {
    pub external_account_id: String,
    pub masked_label: String,
    pub currency: String,
    pub account_type: String,
    pub institution_id: Option<String>,
    pub branch_code: Option<String>,
}

/// Broker/consent balances. Available and booked are never conflated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountBalances {
    pub currency: String,
    pub available_minor: Option<i64>,
    pub booked_minor: Option<i64>,
    pub as_of: Option<String>,
}

/// Inclusive start, exclusive end day window expressed as Unix epoch days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateWindow {
    pub start_day: i64,
    pub end_day: i64,
}

pub const MAX_WINDOW_DAYS: i64 = 90;
pub const DEFAULT_OVERLAP_DAYS: i64 = 3;

impl DateWindow {
    pub fn new(start_day: i64, end_day: i64) -> Result<Self, ProviderFetchError> {
        let window = Self { start_day, end_day };
        window.validate(MAX_WINDOW_DAYS)?;
        Ok(window)
    }

    pub fn span_days(&self) -> i64 {
        self.end_day - self.start_day
    }

    pub fn validate(&self, max_days: i64) -> Result<(), ProviderFetchError> {
        if self.end_day <= self.start_day {
            return Err(ProviderFetchError::InvalidResponse(
                "date window must have start < end".to_string(),
            ));
        }
        if self.span_days() > max_days.max(1) {
            return Err(ProviderFetchError::InvalidResponse(
                "date window exceeds the bounded maximum".to_string(),
            ));
        }
        Ok(())
    }

    /// Next bounded window with a small overlap so late-posted or modified
    /// rows inside the previous boundary are observed again. The overlap and
    /// total span are both bounded.
    pub fn next_overlapping(
        previous_end_day: i64,
        now_day: i64,
        overlap_days: i64,
        max_days: i64,
    ) -> Result<Self, ProviderFetchError> {
        let max_days = max_days.clamp(1, MAX_WINDOW_DAYS);
        let overlap = overlap_days.clamp(0, max_days.saturating_sub(1));
        let end_day = now_day.max(previous_end_day);
        let earliest = previous_end_day.saturating_sub(overlap);
        let start_day = earliest.max(end_day.saturating_sub(max_days));
        let window = Self { start_day, end_day };
        if window.end_day <= window.start_day {
            return Ok(Self {
                start_day: end_day.saturating_sub(1),
                end_day,
            });
        }
        window.validate(max_days)?;
        Ok(window)
    }
}

/// Incremental cursor or bounded overlapping date window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransactionQuery {
    Incremental { cursor: String },
    Window(DateWindow),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionPage {
    pub rows: Vec<FeedTransaction>,
    pub next_cursor: Option<String>,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePage {
    pub changes: Vec<FeedTransaction>,
    pub next_cursor: Option<String>,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderFetchError {
    Unauthorized,
    ConsentRevoked,
    NotFound,
    RateLimited { retry_after_seconds: Option<u64> },
    Transient(String),
    InvalidResponse(String),
}

impl ProviderFetchError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Transient(_)
        )
    }
}

pub type ProviderFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, ProviderFetchError>> + Send + 'a>>;

/// Shared read-only provider contract. No transfer, payment, Pix or mandate
/// method exists on this trait.
pub trait BankFeedProvider: Send + Sync {
    fn provider_id(&self) -> &str;

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::default()
    }

    fn list_accounts<'a>(
        &'a self,
        context: &'a ProviderContext,
    ) -> ProviderFuture<'a, Vec<ProviderAccount>>;

    fn fetch_balances<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
    ) -> ProviderFuture<'a, AccountBalances>;

    fn fetch_transaction_page<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
        query: &'a TransactionQuery,
        page_cursor: Option<&'a str>,
    ) -> ProviderFuture<'a, TransactionPage>;

    fn fetch_changes<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
        query: &'a TransactionQuery,
        page_cursor: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangePage>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub supports_incremental_cursor: bool,
    pub supports_date_windows: bool,
    pub supports_change_notifications: bool,
    pub requires_webhook_signature: bool,
}

impl Default for ProviderCapabilities {
    fn default() -> Self {
        Self {
            supports_incremental_cursor: true,
            supports_date_windows: true,
            supports_change_notifications: false,
            requires_webhook_signature: true,
        }
    }
}

/// Registry of provider adapters. No adapter means the connection reports an
/// honest unsupported/unavailable state instead of advancing success.
#[derive(Default)]
pub struct ProviderRegistry {
    providers: HashMap<String, Arc<dyn BankFeedProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, provider: Arc<dyn BankFeedProvider>) {
        let id = provider.provider_id().trim().to_ascii_lowercase();
        if !id.is_empty() {
            self.providers.insert(id, provider);
        }
    }

    pub fn get(&self, provider_id: &str) -> Option<Arc<dyn BankFeedProvider>> {
        self.providers
            .get(&provider_id.trim().to_ascii_lowercase())
            .cloned()
    }

    pub fn has(&self, provider_id: &str) -> bool {
        self.providers
            .contains_key(&provider_id.trim().to_ascii_lowercase())
    }
}

/// Fill only trusted server context fields; provider-supplied identifiers,
/// currency and signed amount are kept verbatim (or stay missing).
pub fn bind_transaction_to_context(
    context: &ProviderContext,
    account_id: &str,
    mut transaction: FeedTransaction,
) -> FeedTransaction {
    let context = context.normalized();
    transaction.branch_id = context.branch_id;
    transaction.provider_slug = context.provider_slug;
    transaction.environment = context.environment;
    transaction.connection_id = context.connection_id;
    transaction.source_account_id = account_id.trim().to_string();
    transaction
}

/// Parse an exact decimal amount into signed minor units without floats.
pub fn parse_exact_minor_units(raw: &str, decimals: u8) -> Option<i64> {
    if decimals > 6 {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (negative, body) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    if body.is_empty() || body.starts_with('.') || body.ends_with('.') {
        return None;
    }
    let mut parts = body.split('.');
    let whole = parts.next()?;
    let fraction = parts.next().unwrap_or("");
    if parts.next().is_some() {
        return None;
    }
    if !whole.chars().all(|c| c.is_ascii_digit())
        || !fraction.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let scale = 10_i64.checked_pow(u32::from(decimals))?;
    let whole_value: i64 = whole.parse().ok()?;
    let mut fraction_value: i64 = 0;
    for (index, digit) in fraction.chars().enumerate() {
        let value = i64::from(digit.to_digit(10)?);
        if index < usize::from(decimals) {
            fraction_value = fraction_value.checked_mul(10)?.checked_add(value)?;
        } else if value != 0 {
            return None;
        }
    }
    let remaining = usize::from(decimals).saturating_sub(fraction.len());
    for _ in 0..remaining {
        fraction_value = fraction_value.checked_mul(10)?;
    }
    let magnitude = whole_value.checked_mul(scale)?.checked_add(fraction_value)?;
    Some(if negative { -magnitude } else { magnitude })
}
