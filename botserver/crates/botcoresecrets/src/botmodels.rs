//! The BotModels service key (#3238, #3242).
//!
//! `BOTMODELS_API_KEY` used to be a process variable with a `"starter"`
//! literal fallback in every caller. The credential now resolves from Vault
//! `secret/gbo/system/models` field `api_key`; the bundled pythonbox listens
//! with [`LOCAL_BOTMODELS_KEY`] when Vault holds none, which is why that one
//! literal still exists — in a single place instead of in each call site.

use crate::resolve::{resolve_blocking, resolve_from, SecretError};
use std::collections::HashMap;

/// The registry name of the installation-wide BotModels credential.
pub const BOTMODELS_SECRET_NAME: &str = "BOTMODELS_API_KEY";

/// Key the stack's BotModels pythonbox ships with. Not a credential: it is the
/// fixed key the local service accepts when no Vault value is configured.
pub const LOCAL_BOTMODELS_KEY: &str = "starter";

/// Resolves the key from an injected field map.
///
/// The map is the whole input: a test can hold `BOTMODELS_API_KEY` in the
/// environment and still see this function ignore it.
pub fn botmodels_key_from<F>(read: F) -> Result<String, SecretError>
where
    F: FnOnce(&'static str) -> Result<HashMap<String, String>, String>,
{
    resolve_from(BOTMODELS_SECRET_NAME, read)
}

/// Same as [`botmodels_key_from`], with an unconfigured Vault reported as
/// `None` for callers that must not assume a local BotModels.
pub fn botmodels_key_optional_from<F>(read: F) -> Option<String>
where
    F: FnOnce(&'static str) -> Result<HashMap<String, String>, String>,
{
    match botmodels_key_from(read) {
        Ok(key) if !key.trim().is_empty() => Some(key),
        Ok(_) => None,
        Err(error) => {
            log::debug!("{error}");
            None
        }
    }
}

/// The Vault key, or [`LOCAL_BOTMODELS_KEY`] when Vault has no value.
///
/// Callers that proxy to the installer-provisioned BotModels keep working on an
/// unconfigured stack, exactly as they did with the literal fallback.
pub fn botmodels_key_blocking() -> String {
    match resolve_blocking(BOTMODELS_SECRET_NAME) {
        Ok(key) if !key.trim().is_empty() => key,
        Ok(_) => {
            log::debug!("BOTMODELS_API_KEY is stored empty; using the local BotModels key");
            LOCAL_BOTMODELS_KEY.to_string()
        }
        Err(error) => {
            log::debug!("{error}; using the local BotModels key");
            LOCAL_BOTMODELS_KEY.to_string()
        }
    }
}

/// The Vault key only, `None` when Vault has no value.
pub fn botmodels_key_optional_blocking() -> Option<String> {
    match resolve_blocking(BOTMODELS_SECRET_NAME) {
        Ok(key) if !key.trim().is_empty() => Some(key),
        Ok(_) => None,
        Err(error) => {
            log::debug!("{error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault_map() -> HashMap<String, String> {
        HashMap::from([("api_key".to_string(), "vault-owned".to_string())])
    }

    #[test]
    fn a_vault_value_wins_over_the_environment() {
        std::env::set_var(BOTMODELS_SECRET_NAME, "environment-owned");
        let key = botmodels_key_from(|path| {
            assert_eq!(path, "gbo/system/models");
            Ok(vault_map())
        })
        .expect("the Vault value resolves");
        assert_eq!(key, "vault-owned");
        assert_ne!(key, "environment-owned");
    }

    #[test]
    fn the_environment_alone_does_not_configure_the_key() {
        std::env::set_var(BOTMODELS_SECRET_NAME, "environment-owned");
        let error = botmodels_key_from(|_| Ok(HashMap::new()))
            .expect_err("the environment configured BotModels");
        assert_eq!(
            error,
            SecretError::not_configured(BOTMODELS_SECRET_NAME, "gbo/system/models", "api_key")
        );
        assert!(!error.to_string().contains("environment-owned"));
        assert_eq!(botmodels_key_optional_from(|_| Ok(HashMap::new())), None);
    }

    #[test]
    fn the_local_default_is_the_pythonbox_key() {
        assert_eq!(LOCAL_BOTMODELS_KEY, "starter");
    }
}
