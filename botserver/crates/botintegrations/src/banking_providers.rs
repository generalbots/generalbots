//! In-process registry for read-only feed adapters. A catalog entry alone
//! does not imply the provider implements the shared import protocol.

use std::sync::{Arc, LazyLock, RwLock};

use botbanking::feed_provider::{BankFeedProvider, ProviderRegistry};

static ADAPTERS: LazyLock<RwLock<ProviderRegistry>> =
    LazyLock::new(|| RwLock::new(ProviderRegistry::new()));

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
    ADAPTERS.read().ok()?.get(provider)
}
