//! Retry read-only feed requests without changing account or pagination scope.

use std::time::Duration;

use botbanking::feed_provider::{
    AccountBalances, BankFeedProvider, ProviderAccount, ProviderContext, ProviderFetchError,
    ProviderFuture, TransactionPage, TransactionQuery,
};
use botbanking::feed_runtime::{retry_delay_after, RetryPolicy};

async fn retry<'a, T: 'a>(
    fetch: impl Fn() -> ProviderFuture<'a, T>,
) -> Result<T, ProviderFetchError> {
    let policy = RetryPolicy::default();
    let mut failures = 0;
    loop {
        let error = match fetch().await {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };
        failures += 1;
        let Some(delay) = retry_delay_after(policy, failures, &error) else {
            return Err(error);
        };
        tokio::time::sleep(Duration::from_secs(delay)).await;
    }
}

pub(crate) async fn list_accounts_with_retry(
    adapter: &dyn BankFeedProvider,
    context: &ProviderContext,
) -> Result<Vec<ProviderAccount>, ProviderFetchError> {
    retry(|| adapter.list_accounts(context)).await
}

pub(crate) async fn fetch_page_with_retry(
    adapter: &dyn BankFeedProvider,
    context: &ProviderContext,
    account_id: &str,
    query: &TransactionQuery,
    cursor: Option<&str>,
) -> Result<TransactionPage, ProviderFetchError> {
    retry(|| adapter.fetch_transaction_page(context, account_id, query, cursor)).await
}

pub(crate) async fn fetch_balances_with_retry(
    adapter: &dyn BankFeedProvider,
    context: &ProviderContext,
    account_id: &str,
) -> Result<AccountBalances, ProviderFetchError> {
    retry(|| adapter.fetch_balances(context, account_id)).await
}
