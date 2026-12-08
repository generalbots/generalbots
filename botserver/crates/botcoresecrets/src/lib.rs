pub mod botmodels;
pub mod env_defaults;
pub mod hooks;
pub mod manager;
pub mod mtls;
pub mod paths;
pub mod peer;
pub mod registry;
pub mod resolve;
pub mod service_configs;
pub mod sync;
pub mod tenant;
pub mod token_source;
pub mod vault_addr;
/// The Vault health probe: transport, client and its own thread (#3297).
mod vault_probe;
pub mod vault_status;

pub use env_defaults::init_secrets_manager;
pub use botmodels::{
    botmodels_key_blocking, botmodels_key_from, botmodels_key_optional_blocking,
    botmodels_key_optional_from, BOTMODELS_SECRET_NAME, LOCAL_BOTMODELS_KEY,
};
pub use manager::SecretsManager;
pub use paths::SecretPaths;
pub use peer::peer_secret_sync;
pub use registry::{secret_names, spec as secret_spec, specs_in_group, SecretGroup, SecretSpec, SECRET_SPECS};
pub use resolve::{read_path_blocking, resolve_blocking, resolve_from, resolve_key_from, SecretError};
pub use service_configs::ServiceConfigResult;
pub use sync::{csrf_secret_sync, persist_csrf_secret_in_background, put_csrf_secret_sync, secret_sync};
pub use tenant::{alm_config, app_runtime, internal_api_token, TenantSecrets};
pub use token_source::{vault_env_configured, vault_token};
pub use vault_addr::{local_vault_addr, pick_vault_addr, vault_addr_from_env};
pub use vault_status::{probe as probe_vault, VaultHealth, VaultState};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::env;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapConfig {
    pub vault_addr: String,
    pub vault_token: String,
}

impl BootstrapConfig {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            vault_addr: env::var("VAULT_ADDR")?,
            vault_token: vault_token().ok_or_else(|| anyhow::anyhow!("VAULT_TOKEN is not set"))?,
        })
    }

    pub fn is_configured() -> bool {
        env::var("VAULT_ADDR").is_ok() && vault_token().is_some()
    }
}
