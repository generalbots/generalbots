//! The only reader for the credentials in [`crate::registry`] (#3242).
//!
//! A credential resolves from Vault or it does not resolve. There is no
//! environment branch to disable, because there is no environment read: the
//! resolver receives a field map (production: a strict Vault read; tests: an
//! injected map) and nothing else. That is what makes "an env value alone is
//! ignored" a property of the type, not of a flag.
//!
//! Failures are typed and sanitized. [`SecretError`] carries the *name*, the
//! Vault *path* and the *key* — all `&'static str` from the registry — and
//! never the value, so a log line or an HTTP error can name where to fix the
//! problem without leaking what was stored.

use crate::manager::SecretsManager;
use crate::registry::{self, SecretSpec};
use std::collections::HashMap;
use std::time::Duration;

/// How long a synchronous Vault read may take before the caller treats Vault as
/// unreachable. Matches the other blocking secret helpers in this crate.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a credential could not be resolved.
///
/// `Debug`/`Display` never include a secret value: every field is metadata that
/// already appears in the source registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    /// The name is not part of the #3242 contract (a programming error, e.g. a
    /// new credential read through the resolver before it was registered).
    UnknownName { name: String },
    /// Vault is not configured or did not answer for the path.
    VaultUnavailable {
        name: &'static str,
        path: &'static str,
    },
    /// Vault answered, but the field is absent or empty.
    NotConfigured {
        name: &'static str,
        path: &'static str,
        key: &'static str,
    },
}

impl SecretError {
    /// The failure for an empty/absent field; public so a caller that reads a
    /// key outside the registry (e.g. a non-secret client id) reports the same
    /// shape.
    pub fn not_configured(
        name: &'static str,
        path: &'static str,
        key: &'static str,
    ) -> Self {
        Self::NotConfigured { name, path, key }
    }

    /// The failure for a path Vault does not answer.
    pub fn vault_unavailable(name: &'static str, path: &'static str) -> Self {
        Self::VaultUnavailable { name, path }
    }

    /// The Vault location a resolved value came from, for a log line that
    /// confirms provenance without the value.
    pub fn location(&self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::UnknownName { .. } => None,
            Self::VaultUnavailable { path, .. } => Some((path, "")),
            Self::NotConfigured { path, key, .. } => Some((path, key)),
        }
    }
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownName { name } => write!(
                f,
                "{name} is not a credential in the #3242 registry; add it to \
                 botcoresecrets::registry before reading it"
            ),
            Self::VaultUnavailable { name, path } => write!(
                f,
                "secret {name} is unavailable: Vault did not answer for {path} \
                 (set VAULT_ADDR/VAULT_TOKEN; the value is never read from the environment)"
            ),
            Self::NotConfigured { name, path, key } => write!(
                f,
                "secret {name} is not configured: set {key} in Vault {path}"
            ),
        }
    }
}

impl std::error::Error for SecretError {}

/// The value of `spec.vault_key` from an injected field map.
///
/// The map is the whole input: a test can hold an environment variable set and
/// still see this function ignore it.
pub fn resolve_key_from<F>(spec: &'static SecretSpec, read: F) -> Result<String, SecretError>
where
    F: FnOnce(&'static str) -> Result<HashMap<String, String>, String>,
{
    let fields = read(spec.vault_path).map_err(|_| SecretError::VaultUnavailable {
        name: spec.name,
        path: spec.vault_path,
    })?;
    usable(fields.get(spec.vault_key)).ok_or(SecretError::NotConfigured {
        name: spec.name,
        path: spec.vault_path,
        key: spec.vault_key,
    })
}

/// Resolves a registered credential name from an injected reader.
pub fn resolve_from<F>(name: &str, read: F) -> Result<String, SecretError>
where
    F: FnOnce(&'static str) -> Result<HashMap<String, String>, String>,
{
    let spec = registry::spec(name).ok_or_else(|| SecretError::UnknownName {
        name: name.to_string(),
    })?;
    resolve_key_from(spec, read)
}

/// Reads every field of a Vault path, strictly (never from the environment).
///
/// `name` is the credential whose absence the error must name; it is metadata
/// only, so any label of the same shape works for a path read shared by two
/// keys (the directory client id/secret pair).
pub fn read_path_blocking(
    name: &'static str,
    path: &'static str,
) -> Result<HashMap<String, String>, SecretError> {
    let manager = SecretsManager::get().map_err(|e| {
        log::debug!("SecretsManager unavailable for {path}: {e}");
        SecretError::VaultUnavailable { name, path }
    })?;
    if !manager.is_enabled() {
        return Err(SecretError::VaultUnavailable { name, path });
    }

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let built = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let result = match built {
            Ok(rt) => rt.block_on(async move { manager.get_secret_strict(path).await }),
            Err(e) => Err(anyhow::anyhow!("could not start the secret reader: {e}")),
        };
        if let Err(e) = tx.send(result) {
            log::warn!("Secret read for {path} could not be delivered: {e}");
        }
    });

    let fields = rx
        .recv_timeout(READ_TIMEOUT)
        .map_err(|_| {
            log::warn!("Secret read for {path} did not finish in time");
            SecretError::VaultUnavailable { name, path }
        })?
        .map_err(|e| {
            log::debug!("Vault read for {path} failed: {e}");
            SecretError::VaultUnavailable { name, path }
        })?;

    Ok(fields)
}

/// Blocking resolver for a registered credential. Safe to call from a sync
/// caller and from a `spawn_blocking` task; it never touches the caller's
/// runtime.
pub fn resolve_blocking(name: &str) -> Result<String, SecretError> {
    let spec = registry::spec(name).ok_or_else(|| SecretError::UnknownName {
        name: name.to_string(),
    })?;
    let fields = read_path_blocking(spec.name, spec.vault_path)?;
    usable(fields.get(spec.vault_key)).ok_or(SecretError::NotConfigured {
        name: spec.name,
        path: spec.vault_path,
        key: spec.vault_key,
    })
}

/// A field that carries a value: present and not blank.
fn usable(value: Option<&String>) -> Option<String> {
    value
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;
