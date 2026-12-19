//! In-process registry for read-only feed adapters. A catalog entry alone
//! does not imply the provider implements the shared import protocol.

use std::sync::{Arc, LazyLock, Once, RwLock};

use botbanking::feed_provider::{BankFeedProvider, ProviderRegistry};

static ADAPTERS: LazyLock<RwLock<ProviderRegistry>> = LazyLock::new(|| {
    let mut registry = ProviderRegistry::new();
    registry.register(Arc::new(
        crate::banking_truelayer_provider::TruelayerFeedProvider::new(),
    ));
    RwLock::new(registry)
});
static DEFAULTS: Once = Once::new();

/// Register the shipped read-only feed adapters exactly once. The Plaid
/// adapter reads its credential envelope from the trusted ProviderContext and
/// enforces the selected account grants on every request.
pub fn ensure_default_adapters() {
    DEFAULTS.call_once(|| {
        register(Arc::new(crate::providers::plaid::PlaidFeedAdapter));
    });
}

pub fn register(adapter: Arc<dyn BankFeedProvider>) -> bool {
    if !crate::banking_core::is_banking_provider(adapter.provider_id()) {
        return false;
    }
    let Ok(mut adapters) = ADAPTERS.write() else {
        return false;
    };
    adapters.register(adapter);
    true
}

pub(crate) fn adapter_for(provider: &str) -> Option<Arc<dyn BankFeedProvider>> {
    ensure_default_adapters();
    ADAPTERS.read().ok()?.get(provider)
}
