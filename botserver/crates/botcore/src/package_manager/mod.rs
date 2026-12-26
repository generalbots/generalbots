pub mod cache;
pub mod certs_utils;
pub mod component;
pub mod container;
pub mod installer;
pub mod os;
pub mod safe_staging;
pub mod setup;
pub mod stalwart_oidc;
pub mod server_token;
pub mod openbao_boot;
pub mod alm_setup;

// #1347/#1732 — the plugin registry's single implementation lives in
// botcorepkg (the crate this module already depends on); the copies that used
// to exist here were the drift risk. This re-export makes the boot path
// (state_builder.rs -> botcorepkg::plugin::init_global_registry) and the
// PLUGIN CALL keyword (botbasic_system -> botcorepkg::plugin) resolve to
// the same registry with one canonical import path available.
//
// The component registry follows the same direction: this crate's
// `installer::PackageManager` reuses
// `botcorepkg::installer::PackageManager::all_components()` for its component
// table (see `installer/with_base_path.rs`), so a component is declared once in
// `botcorepkg/src/installer_regs/`. Do not add a parallel `register_*` list
// here.
pub use botcorepkg::plugin;
pub use cache::{CacheResult, DownloadCache};
pub use container::{ContainerOperations, ContainerSettings, NatRule};
pub use installer::PackageManager;
pub mod cli;
pub mod facade;

/// Merge the OAuth material produced by Zitadel into the existing Directory
/// secret.  The installer seeds the same Vault object with the PostgreSQL
/// password used by the `zitadel` role.  Replacing the object during the first
/// OAuth bootstrap drops that password and makes the next automatic restart
/// fail with PostgreSQL error 28P01.
fn merge_directory_secret(
    mut existing: std::collections::HashMap<String, String>,
    config: &setup::DirectoryConfig,
) -> std::collections::HashMap<String, String> {
    existing.insert("url".to_string(), config.base_url.clone());
    existing.insert("issuer_url".to_string(), config.issuer_url.clone());
    existing.insert("issuer".to_string(), config.issuer.clone());
    existing.insert("client_id".to_string(), config.client_id.clone());
    existing.insert("client_secret".to_string(), config.client_secret.clone());
    existing.insert("redirect_uri".to_string(), config.redirect_uri.clone());
    existing.insert("project_id".to_string(), config.project_id.clone());
    existing.insert("api_url".to_string(), config.api_url.clone());
    if let Some(key) = config.service_account_key.as_deref() {
        existing.insert("service_account_key".to_string(), key.to_string());
    }
    if let Some(id) = config.stalwart_client_id.as_deref() {
        existing.insert("stalwart_client_id".to_string(), id.to_string());
    }
    if let Some(secret) = config.stalwart_client_secret.as_deref() {
        existing.insert("stalwart_client_secret".to_string(), secret.to_string());
    }
    existing
}
use serde::{Serialize, Deserialize};

/// Generate a cryptographically strong random string for passwords, tokens, etc.
pub fn generate_random_string(length: usize) -> String {
    let charset = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    (0..length)
        .map(|_| {
            let idx = rng.random_range(0..charset.len());
            charset[idx] as char
        })
        .collect()
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallMode {
    Local,
    Container,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsType {
    Linux,
    MacOS,
    Windows,
}
#[derive(Debug)]
pub struct ComponentInfo {
    pub name: &'static str,
    pub termination_command: &'static str,
}
pub fn get_all_components() -> Vec<ComponentInfo> {
    vec![
        ComponentInfo {
            name: "tables",
            termination_command: "postgres",
        },
        ComponentInfo {
            name: "cache",
            termination_command: "redis-server",
        },
        ComponentInfo {
            name: "drive",
            termination_command: "otterio",
        },
        ComponentInfo {
            name: "llm",
            termination_command: "llama-server",
        },
    ]
}
pub use alm_setup::setup_alm;





/// Initialize Directory (Zitadel) with default admin user and OAuth application
/// This should be called after Zitadel has started and is responding
#[cfg(feature = "directory")]
pub async fn setup_directory() -> anyhow::Result<crate::package_manager::setup::DirectoryConfig> {
    use std::path::PathBuf;
    use crate::shared::utils::get_stack_path;

    let stack_path = get_stack_path();

    let config_path = PathBuf::from(&stack_path).join("conf/system/directory_config.json");
    
    // Default base_url for local Zitadel instance
    let base_url = "http://localhost:8300".to_string();

    // Check if config already exists in Vault first
    if let Ok(secrets_manager) = botcoresecrets::SecretsManager::get() {
        if secrets_manager.is_enabled() {
            if let Ok(secrets) = secrets_manager.get_secret(botcoresecrets::SecretPaths::DIRECTORY).await {
                // Use URL from Vault if available
                let base_url = secrets.get("url").cloned().unwrap_or_else(|| base_url.clone());
                
                if let (Some(client_id), Some(client_secret)) = (secrets.get("client_id"), secrets.get("client_secret")) {
                    // Validate that credentials are real, not placeholders
                    let is_valid = !client_id.is_empty()
                        && !client_secret.is_empty()
                        && client_secret != "..."
                        && client_id.contains('@') // OAuth client IDs contain @
                        && client_secret.len() > 10; // Real secrets are longer than placeholders

                    if is_valid {
                        log::info!("Directory already configured with OAuth client in Vault");
                        // Reconstruct config from Vault
                        let config = crate::package_manager::setup::DirectoryConfig {
                            base_url: base_url.clone(),
                            issuer_url: secrets.get("issuer_url").cloned().unwrap_or_else(|| base_url.clone()),
                            issuer: secrets.get("issuer").cloned().unwrap_or_else(|| base_url.clone()),
                            client_id: client_id.clone(),
                            client_secret: client_secret.clone(),
                            redirect_uri: secrets.get("redirect_uri").cloned().unwrap_or_else(|| "/auth/callback".to_string()),
                            project_id: match secrets.get("project_id") {
                                Some(project_id) => project_id.clone(),
                                None => String::new(),
                            },
                            api_url: secrets.get("api_url").cloned().unwrap_or_else(|| base_url.clone()),
                            service_account_key: secrets.get("service_account_key").cloned(),
                            stalwart_client_id: secrets.get("stalwart_client_id").cloned(),
                            stalwart_client_secret: secrets.get("stalwart_client_secret").cloned(),
                        };
                        return Ok(config);
                    }
                }
            }
        }
    }

    // Check if config already exists with valid OAuth client in file
    if config_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&config_path) {
            if let Ok(config) = serde_json::from_str::<crate::package_manager::setup::DirectoryConfig>(&content) {
                // Validate that credentials are real, not placeholders
                let is_valid = !config.client_id.is_empty()
                    && !config.client_secret.is_empty()
                    && config.client_secret != "..."
                    && config.client_id.contains('@')
                    && config.client_secret.len() > 10;

                if is_valid {
                    log::info!("Directory already configured with OAuth client");
                    return Ok(config);
                }
            }
        }
    }

    // Initialize directory with default credentials
    let mut directory_setup = crate::package_manager::setup::DirectorySetup::new(base_url.clone(), config_path.clone());
    let config = directory_setup.initialize().await
        .map_err(|e| anyhow::anyhow!("Failed to initialize directory: {}", e))?;

    // Store credentials in Vault
    if let Ok(secrets_manager) = botcoresecrets::SecretsManager::get() {
        if secrets_manager.is_enabled() {
            match secrets_manager
                .get_secret_strict(botcoresecrets::SecretPaths::DIRECTORY)
                .await
            {
                Ok(existing) => {
                    let secrets = merge_directory_secret(existing, &config);
                    match secrets_manager
                        .put_secret(botcoresecrets::SecretPaths::DIRECTORY, secrets)
                        .await
                    {
                        Ok(_) => log::info!("Directory credentials stored in Vault"),
                        Err(e) => log::warn!("Failed to store directory credentials in Vault: {}", e),
                    }
                }
                Err(e) => {
                    // Do not replace a secret we could not read.  A transient
                    // Vault failure must never erase the database credential.
                    log::warn!(
                        "Could not read existing Directory secret; preserving it and skipping OAuth write: {}",
                        e
                    );
                }
            }
        }
    }

    Ok(config)
}

#[cfg(test)]
mod directory_secret_tests {
    use super::merge_directory_secret;
    use crate::package_manager::setup::DirectoryConfig;
    use std::collections::HashMap;

    #[test]
    fn oauth_bootstrap_preserves_installer_database_password() {
        let mut existing = HashMap::new();
        existing.insert("password".to_string(), "persisted-role-password".to_string());
        existing.insert("host".to_string(), "localhost".to_string());
        let config = DirectoryConfig {
            base_url: "http://localhost:8300".to_string(),
            issuer_url: "http://localhost:8300".to_string(),
            issuer: "http://localhost:8300".to_string(),
            client_id: "client@example".to_string(),
            client_secret: "oauth-secret".to_string(),
            redirect_uri: "/auth/callback".to_string(),
            project_id: "project".to_string(),
            api_url: "http://localhost:8300".to_string(),
            service_account_key: None,
            stalwart_client_id: None,
            stalwart_client_secret: None,
        };

        let merged = merge_directory_secret(existing, &config);
        assert_eq!(merged.get("password"), Some(&"persisted-role-password".to_string()));
        assert_eq!(merged.get("host"), Some(&"localhost".to_string()));
        assert_eq!(merged.get("client_id"), Some(&"client@example".to_string()));
    }
}

use rand::Rng;
