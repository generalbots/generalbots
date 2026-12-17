use std::sync::{Arc, Mutex};

use botcore::shared::utils::DbPool;

use crate::providers::plaid::PlaidRefreshQueue;
use crate::secrets::ConnectionVault;

/// Per-feature state for the integration connection control plane (#939).
///
/// Reuses the shared database pool; legacy handlers keep using the module
/// level pool in `db.rs` untouched.
#[derive(Clone)]
pub struct IntegrationState {
    pub pool: DbPool,
    pub vault: ConnectionVault,
    /// In-process coalescing queue fed by verified Plaid notifications.
    pub plaid_refresh: Arc<Mutex<PlaidRefreshQueue>>,
}

impl IntegrationState {
    pub fn new(pool: DbPool, vault: ConnectionVault) -> Self {
        Self {
            pool,
            vault,
            plaid_refresh: Arc::new(Mutex::new(PlaidRefreshQueue::new())),
        }
    }
}
