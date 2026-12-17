//! Registered read-only TrueLayer feed adapter (#4392).
//!
//! The shared registry holds one stateless adapter. Each request receives the
//! connection's Vault credential envelope through `ProviderContext`; only the
//! access token from that envelope is sent as a bearer header. Every row
//! passes through the shared `botbanking::truelayer` normalization before the
//! common staged importer commits it. Only read endpoints exist here: no
//! mandate, payment initiation or transfer call is reachable.

use std::collections::HashMap;
use std::sync::RwLock;

use botbanking::feed_provider::{
    AccountBalances, BankFeedProvider, ChangePage, ProviderAccount, ProviderCapabilities,
    ProviderContext, ProviderFetchError, ProviderFuture, TransactionPage, TransactionQuery,
};
use botbanking::truelayer as tl;
use serde_json::Value;

use crate::providers::rest_client::{self, RestRequest, MAX_RESPONSE_BYTES};

const USER_AGENT: &str = "generalbots-botintegrations";
const MAX_TOKEN_LEN: usize = 4096;
const MAX_ACCOUNT_ID_LEN: usize = 128;

#[derive(Debug, Clone)]
struct CachedAccount {
    currency: String,
    timezone: String,
}

pub struct TruelayerFeedProvider {
    accounts: RwLock<HashMap<String, CachedAccount>>,
}

impl Default for TruelayerFeedProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl TruelayerFeedProvider {
    pub fn new() -> Self {
        Self {
            accounts: RwLock::new(HashMap::new()),
        }
    }

    fn cache_key(context: &ProviderContext, account_id: &str) -> String {
        format!("{}:{account_id}", context.connection_id)
    }

    fn remember_accounts(
        &self,
        context: &ProviderContext,
        entries: Vec<(String, CachedAccount)>,
    ) {
        if let Ok(mut cache) = self.accounts.write() {
            for (account_id, account) in entries {
                cache.insert(Self::cache_key(context, &account_id), account);
            }
        }
    }

    fn cached_account(
        &self,
        context: &ProviderContext,
        account_id: &str,
    ) -> Option<CachedAccount> {
        self.accounts
            .read()
            .ok()
            .and_then(|cache| cache.get(&Self::cache_key(context, account_id)).cloned())
    }

    async fn get_json(
        token: &str,
        path_and_query: &str,
        what: &str,
    ) -> Result<Value, ProviderFetchError> {
        let headers = vec![
            ("authorization", format!("Bearer {token}")),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ];
        let response = rest_client::send(RestRequest {
            method: reqwest::Method::GET,
            url: format!("{}{}", tl::DATA_BASE_URL, path_and_query),
            headers,
            body: None,
            response_cap: MAX_RESPONSE_BYTES,
        })
        .await
        .map_err(|_| ProviderFetchError::Transient("provider_unreachable".to_string()))?;
        match response.status {
            401 | 403 | 410 => {
                log::warn!(
                    "truelayer feed {what} requires renewed consent (status {})",
                    response.status
                );
                return Err(ProviderFetchError::ConsentRevoked);
            }
            404 => {
                log::warn!("truelayer feed {what} returned not found");
                return Err(ProviderFetchError::NotFound);
            }
            429 => {
                log::warn!("truelayer feed {what} was rate limited");
                return Err(ProviderFetchError::RateLimited {
                    retry_after_seconds: None,
                });
            }
            status if status >= 500 => {
                log::warn!("truelayer feed {what} unavailable with status {status}");
                return Err(ProviderFetchError::Transient(format!("status_{status}")));
            }
            status if !(200..300).contains(&status) => {
                log::warn!("truelayer feed {what} rejected with status {status}");
                return Err(ProviderFetchError::InvalidResponse(format!(
                    "{what} returned status {status}"
                )));
            }
            _ => {}
        }
        response.json(what).map_err(|_| {
            ProviderFetchError::InvalidResponse(format!("{what} returned malformed JSON"))
        })
    }

    async fn load_accounts(
        &self,
        context: &ProviderContext,
    ) -> Result<Vec<ProviderAccount>, ProviderFetchError> {
        let token = parse_credentials(context)?;
        let value = Self::get_json(&token, "/accounts", "accounts").await?;
        let results = value
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut accounts = Vec::new();
        let mut cached = Vec::new();
        for raw in results {
            let normalized = match tl::normalize_account(&raw, "", true) {
                Ok(account) => account,
                Err(error) => {
                    log::info!(
                        "truelayer feed skipped unavailable account: {}",
                        error.code()
                    );
                    continue;
                }
            };
            cached.push((
                normalized.provider_account_id.clone(),
                CachedAccount {
                    currency: normalized.currency.clone(),
                    timezone: normalized.timezone.clone(),
                },
            ));
            accounts.push(ProviderAccount {
                external_account_id: normalized.provider_account_id,
                masked_label: normalized.masked_account,
                currency: normalized.currency,
                account_type: normalized.account_type,
                institution_id: normalized.institution_id,
                branch_code: None,
            });
        }
        self.remember_accounts(context, cached);
        Ok(accounts)
    }

    async fn account_meta(
        &self,
        context: &ProviderContext,
        account_id: &str,
    ) -> Result<CachedAccount, ProviderFetchError> {
        if let Some(account) = self.cached_account(context, account_id) {
            return Ok(account);
        }
        self.load_accounts(context).await?;
        self.cached_account(context, account_id)
            .ok_or(ProviderFetchError::NotFound)
    }

    async fn load_balances(
        &self,
        context: &ProviderContext,
        account_id: &str,
    ) -> Result<AccountBalances, ProviderFetchError> {
        let token = parse_credentials(context)?;
        let path = format!("/accounts/{}/balance", urlencoding::encode(account_id));
        let value = Self::get_json(&token, &path, "balance").await?;
        let first = value
            .get("results")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .cloned()
            .unwrap_or(Value::Null);
        let meta = self.cached_account(context, account_id);
        let currency = first
            .get("currency")
            .and_then(Value::as_str)
            .map(tl::normalize_currency)
            .filter(|currency| !currency.is_empty())
            .or_else(|| meta.as_ref().map(|account| account.currency.clone()))
            .unwrap_or_default();
        Ok(AccountBalances {
            currency,
            available_minor: minor_units(first.get("available"))?,
            booked_minor: minor_units(first.get("current"))?,
            as_of: None,
        })
    }

    async fn load_transaction_page(
        &self,
        context: &ProviderContext,
        account_id: &str,
        query: &TransactionQuery,
    ) -> Result<TransactionPage, ProviderFetchError> {
        let token = parse_credentials(context)?;
        let account_id = account_id.trim();
        if account_id.is_empty() || account_id.len() > MAX_ACCOUNT_ID_LEN {
            return Err(ProviderFetchError::InvalidResponse(
                "account id is invalid".to_string(),
            ));
        }
        let meta = self.account_meta(context, account_id).await?;
        let (from, to) = match query {
            TransactionQuery::Window(window) => {
                if window.end_day <= window.start_day {
                    return Err(ProviderFetchError::InvalidResponse(
                        "date window must have start < end".to_string(),
                    ));
                }
                let start_date = epoch_day_to_date(window.start_day)?;
                let end_date = epoch_day_to_date(window.end_day)?;
                let retrieval =
                    tl::retrieval_window(start_date, end_date, &meta.timezone, 0).map_err(
                        |error| ProviderFetchError::InvalidResponse(error.code().to_string()),
                    )?;
                (retrieval.from_query(), retrieval.to_query())
            }
            TransactionQuery::Incremental { cursor } => {
                let trimmed = cursor.trim();
                if trimmed.is_empty() {
                    return Err(ProviderFetchError::InvalidResponse(
                        "incremental cursor is empty".to_string(),
                    ));
                }
                let parsed = chrono::DateTime::parse_from_rfc3339(trimmed).map_err(|_| {
                    ProviderFetchError::InvalidResponse(
                        "incremental cursor is not an RFC 3339 timestamp".to_string(),
                    )
                })?;
                let from = parsed
                    .with_timezone(&chrono::Utc)
                    .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
                let to = chrono::Utc::now()
                    .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
                (from, to)
            }
        };
        let mut query_string = String::new();
        rest_client::push_query_pair(&mut query_string, "from", &from);
        rest_client::push_query_pair(&mut query_string, "to", &to);
        let path = format!(
            "/accounts/{}/transactions?{}",
            urlencoding::encode(account_id),
            query_string
        );
        let value = Self::get_json(&token, &path, "transactions").await?;
        let raw_rows = value
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let import_context = tl::TruelayerImportContext {
            branch_id: context.branch_id.clone(),
            environment: context.environment.clone(),
            connection_id: context.connection_id.clone(),
            account_id: account_id.to_string(),
            currency: meta.currency,
            timezone: meta.timezone,
        };
        let mut rows = Vec::with_capacity(raw_rows.len());
        for raw in &raw_rows {
            let transaction = tl::normalize_transaction(&import_context, raw)
                .map_err(|error| ProviderFetchError::InvalidResponse(error.code().to_string()))?;
            rows.push(transaction);
        }
        Ok(TransactionPage {
            rows,
            next_cursor: None,
            complete: true,
        })
    }
}

fn parse_credentials(context: &ProviderContext) -> Result<String, ProviderFetchError> {
    let envelope = context
        .credential_envelope
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ProviderFetchError::Unauthorized)?;
    let value: Value = serde_json::from_str(envelope).map_err(|_| {
        ProviderFetchError::InvalidResponse(
            "credential envelope is not valid JSON".to_string(),
        )
    })?;
    let token = value
        .get("token")
        .or_else(|| value.get("access_token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ProviderFetchError::Unauthorized)?;
    if token.len() > MAX_TOKEN_LEN {
        return Err(ProviderFetchError::InvalidResponse(
            "credential token is too long".to_string(),
        ));
    }
    Ok(token.to_string())
}

fn epoch_day_to_date(day: i64) -> Result<chrono::NaiveDate, ProviderFetchError> {
    chrono::DateTime::<chrono::Utc>::from_timestamp(day.saturating_mul(86_400), 0)
        .map(|value| value.date_naive())
        .ok_or_else(|| ProviderFetchError::InvalidResponse("invalid date window".to_string()))
}

fn minor_units(value: Option<&Value>) -> Result<Option<i64>, ProviderFetchError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => {
            return Err(ProviderFetchError::InvalidResponse(
                "balance amount is not numeric".to_string(),
            ));
        }
    };
    if text.is_empty() {
        return Ok(None);
    }
    botbanking::feed_provider::parse_exact_minor_units(&text, 2)
        .map(Some)
        .ok_or_else(|| {
            ProviderFetchError::InvalidResponse("balance amount is invalid".to_string())
        })
}

impl BankFeedProvider for TruelayerFeedProvider {
    fn provider_id(&self) -> &str {
        tl::PROVIDER_SLUG
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_incremental_cursor: false,
            supports_date_windows: true,
            supports_change_notifications: false,
            requires_webhook_signature: true,
        }
    }

    fn list_accounts<'a>(
        &'a self,
        context: &'a ProviderContext,
    ) -> ProviderFuture<'a, Vec<ProviderAccount>> {
        Box::pin(self.load_accounts(context))
    }

    fn fetch_balances<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
    ) -> ProviderFuture<'a, AccountBalances> {
        Box::pin(self.load_balances(context, account_id))
    }

    fn fetch_transaction_page<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
        query: &'a TransactionQuery,
        _page_cursor: Option<&'a str>,
    ) -> ProviderFuture<'a, TransactionPage> {
        Box::pin(self.load_transaction_page(context, account_id, query))
    }

    fn fetch_changes<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
        query: &'a TransactionQuery,
        _page_cursor: Option<&'a str>,
    ) -> ProviderFuture<'a, ChangePage> {
        Box::pin(async move {
            let page = self.load_transaction_page(context, account_id, query).await?;
            Ok(ChangePage {
                changes: page.rows,
                next_cursor: page.next_cursor,
                complete: page.complete,
            })
        })
    }
}
