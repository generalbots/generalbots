//! The Drive connection (#3242).
//!
//! The store's address and credentials live in Vault `secret/gbo/drive`. The
//! two credentials are the registry's `OTTERIO_ACCESS_KEY` / `OTTERIO_SECRET_KEY`
//! entries; `host`, `port` and `bucket` are the non-secret fields of the same
//! path. [`botcoresecrets::read_path_blocking`] is the only reader, so a
//! process variable cannot configure Drive any more: when Vault is sealed or
//! unreachable the error is typed and names the path instead of silently
//! producing an empty store.

use super::*;
use botcoresecrets::{read_path_blocking, secret_spec, SecretError, SecretSpec};
use std::collections::HashMap;

/// The registry name whose path owns the Drive connection. The sibling
/// credential (`OTTERIO_SECRET_KEY`) resolves from the same path, so one read
/// serves both.
const DRIVE_SECRET_NAME: &str = "OTTERIO_ACCESS_KEY";

/// How many Vault reads a boot attempt makes. Vault may still be starting on a
/// fresh install or a container restart (#1200); the wait matches the previous
/// behaviour, one second between attempts.
const DRIVE_READ_ATTEMPTS: u32 = 10;

impl DriveConfig {
    /// Loads the Drive connection from Vault only (#3242).
    ///
    /// Never falls back to `OTTERIO_*` process variables. A sealed or
    /// unreachable Vault is reported as [`SecretError::VaultUnavailable`] after
    /// the retries, and a missing field as [`SecretError::NotConfigured`]; both
    /// carry the path and key but never a value.
    pub fn from_secrets() -> Result<Self, SecretError> {
        let spec = secret_spec(DRIVE_SECRET_NAME).ok_or_else(|| SecretError::UnknownName {
            name: DRIVE_SECRET_NAME.to_string(),
        })?;

        let mut last_error = SecretError::vault_unavailable(spec.name, spec.vault_path);
        for attempt in 0..DRIVE_READ_ATTEMPTS {
            match read_path_blocking(spec.name, spec.vault_path) {
                Ok(fields) => return parse_drive_fields(spec, &fields),
                Err(error) => {
                    log::warn!(
                        "DriveConfig: attempt {}/{} could not read secret/{}: {error}",
                        attempt + 1,
                        DRIVE_READ_ATTEMPTS,
                        spec.vault_path
                    );
                    last_error = error;
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
        }
        Err(last_error)
    }
}

/// Builds the connection from the fields of `secret/gbo/drive`.
///
/// The map is the whole input, which is what makes "an environment variable
/// alone configures nothing" a property of the function.
fn parse_drive_fields(
    spec: &'static SecretSpec,
    fields: &HashMap<String, String>,
) -> Result<DriveConfig, SecretError> {
    let host = required_field(spec, fields, "host")?;
    let port = required_field(spec, fields, "port")?;
    let access_key = required_field(spec, fields, spec.vault_key)?;
    let secret_key = required_field(spec, fields, "secret")?;
    let bucket = required_field(spec, fields, "bucket")?;

    // Optional backend selection (#1468). `endpoint` wins when set, so an
    // operator can point at B2 or R2 by URL alone; `host` and `port` remain the
    // OtterIO-shaped default.
    let endpoint = match optional_field(fields, "endpoint") {
        Some(endpoint) => endpoint.trim_end_matches('/').to_string(),
        None => format!("http://{host}:{port}"),
    };
    let backend = optional_field(fields, "backend").unwrap_or("otterio");
    let region = optional_field(fields, "region").unwrap_or("auto");
    let fallback_endpoint = optional_field(fields, "fallback_endpoint")
        .map(|endpoint| endpoint.trim_end_matches('/').to_string())
        .unwrap_or_default();

    Ok(DriveConfig {
        endpoint,
        bucket: bucket.to_string(),
        region: region.to_string(),
        access_key: access_key.to_string(),
        secret_key: secret_key.to_string(),
        server: format!("{host}:{port}"),
        backend: backend.to_string(),
        fallback_endpoint,
    })
}

fn required_field<'a>(
    spec: &'static SecretSpec,
    fields: &'a HashMap<String, String>,
    key: &'static str,
) -> Result<&'a str, SecretError> {
    optional_field(fields, key)
        .ok_or_else(|| SecretError::not_configured(spec.name, spec.vault_path, key))
}

fn optional_field<'a>(fields: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    fields
        .get(key)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
#[path = "from_vault_tests.rs"]
mod from_vault_tests;
