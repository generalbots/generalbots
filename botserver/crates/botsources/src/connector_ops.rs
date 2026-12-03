//! Connector runtime operations: Vault-backed credential storage, connectivity
//! tests and sync schedule validation.
//!
//! Sensitive connector fields (api keys, OAuth client secrets, passwords) are
//! written to Vault at `secret/gbo/orgs/{org}/bots/{bot}/sources/{connector_id}`
//! and never persisted to the `connectors` table or echoed to the UI. The DB
//! row only keeps the vault path plus non-sensitive configuration.

use botcoresecrets::SecretsManager;
use serde_json::Value;
use std::collections::HashMap;

/// Auth-config keys considered sensitive and therefore vaulted.
const SENSITIVE_KEYS: &[&str] = &[
    "api_key",
    "api_key_header",
    "password",
    "oauth2_client_secret",
    "client_secret",
    "token",
    // #2052/#2054 — OAuth2 access and refresh tokens are bearer material and
    // must never land in the connectors row.
    "access_token",
    "refresh_token",
];

/// Strips sensitive fields out of an auth config JSON object, returning the
/// sanitized object and the map of secrets to vault. Non-object configs are
/// returned unchanged with no secrets.
pub fn split_sensitive_auth(config: &Value) -> (Value, HashMap<String, String>) {
    let Some(obj) = config.as_object() else {
        return (config.clone(), HashMap::new());
    };
    let mut sanitized = obj.clone();
    let mut secrets = HashMap::new();
    for key in SENSITIVE_KEYS {
        if let Some(value) = sanitized.remove(*key) {
            if let Some(s) = value.as_str() {
                if !s.is_empty() {
                    secrets.insert((*key).to_string(), s.to_string());
                }
            } else {
                secrets.insert((*key).to_string(), value.to_string());
            }
        }
    }
    (Value::Object(sanitized), secrets)
}

/// Vault KV2 path for a connector's secrets, scoped per org/bot.
pub fn secrets_path(org_id: &str, bot_id: &str, connector_id: &str) -> String {
    format!("gbo/orgs/{org_id}/bots/{bot_id}/sources/{connector_id}")
}

/// Persists the connector secrets in Vault. Logs a warning when Vault is not
/// configured so operators know credentials were not vaulted.
pub fn store_secrets(
    manager: &SecretsManager,
    path: &str,
    secrets: &HashMap<String, String>,
) {
    if secrets.is_empty() {
        return;
    }
    if !manager.is_enabled() {
        log::warn!(
            "connector secrets for {path} not vaulted: Vault is not configured"
        );
        return;
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    match rt {
        Ok(runtime) => {
            let result = runtime.block_on(manager.put_secret(path, secrets.clone()));
            if let Err(e) = result {
                log::error!("failed to store connector secrets at {path}: {e}");
            }
        }
        Err(e) => log::error!("failed to build runtime for secret storage: {e}"),
    }
}

/// Reads the vaulted secrets for a connector, if any.
pub fn load_secrets(manager: &SecretsManager, path: &str) -> HashMap<String, String> {
    if !manager.is_enabled() || path.is_empty() {
        return HashMap::new();
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    match rt {
        Ok(runtime) => match runtime.block_on(manager.get_secret(path)) {
            Ok(secrets) => secrets,
            Err(e) => {
                log::warn!("failed to read connector secrets at {path}: {e}");
                HashMap::new()
            }
        },
        Err(e) => {
            log::error!("failed to build runtime for secret read: {e}");
            HashMap::new()
        }
    }
}

/// Tests connectivity for a connector based on its type:
/// - HTTP-ish connectors (REST, GraphQL, sheets, sharepoint, SaaS) GET the
///   configured base URL, falling back to the first endpoint URL;
/// - databases (mysql, postgres) attempt a guarded TCP connect to host:port;
/// - unknown types fall back to an HTTP check against the first endpoint URL.
///
/// #3177 — every target goes through [`crate::connector_guard`] before a
/// socket is opened, and the returned detail is what is persisted in
/// `connectors.error_log`: it never contains the URL, host or port (those are
/// logged server-side by the guard). A refused target therefore cannot be used
/// as an internal port scanner.
///
/// Returns (ok, latency_ms, detail).
pub async fn test_connection(
    connector_type: &str,
    auth: &Value,
    endpoints: &Value,
) -> (bool, u64, String) {
    use crate::connector_guard::ProbeFailure;

    let started = std::time::Instant::now();
    let elapsed_ms = || started.elapsed().as_millis() as u64;

    if crate::connector_guard::is_database_connector(connector_type) {
        let target = match crate::connector_guard::db_target(connector_type, auth) {
            Ok(target) => target,
            Err(rejection) => {
                log::warn!(
                    "connector test refused ({}): invalid {} target",
                    rejection.as_str(),
                    connector_type
                );
                return (false, elapsed_ms(), rejection.to_string());
            }
        };
        let allowlist = crate::connector_guard::db_probe_allowlist();
        return match crate::connector_guard::probe_db_target(connector_type, &target, &allowlist)
            .await
        {
            Ok(()) => (true, elapsed_ms(), "TCP connect succeeded".to_string()),
            Err(ProbeFailure::Refused(rejection)) => (false, elapsed_ms(), rejection.to_string()),
            Err(ProbeFailure::Failed) => (false, elapsed_ms(), "TCP connect failed".to_string()),
        };
    }

    let base_url = auth.get("base_url").and_then(Value::as_str);
    let endpoint_url = endpoints
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|endpoint| endpoint.get("url"))
        .and_then(Value::as_str);
    // Same precedence as before: an explicit base URL wins, the first endpoint
    // URL is only the fallback. Both go through the same guard.
    let target = match base_url {
        Some(base) => crate::connector_guard::request_url(Some(base), None),
        None => crate::connector_guard::request_url(None, endpoint_url),
    };
    let url = match target {
        Ok(url) => url,
        Err(rejection) => {
            log::warn!(
                "connector test refused ({}): {} target has no usable url",
                rejection.as_str(),
                connector_type
            );
            return (false, elapsed_ms(), rejection.to_string());
        }
    };

    match crate::connector_guard::probe_http_target(url.as_str()).await {
        Ok(status) => {
            let ok = (200..400).contains(&status);
            (
                ok,
                elapsed_ms(),
                format!("HTTP GET completed with status {status}"),
            )
        }
        Err(ProbeFailure::Refused(rejection)) => (false, elapsed_ms(), rejection.to_string()),
        Err(ProbeFailure::Failed) => (false, elapsed_ms(), "HTTP GET failed".to_string()),
    }
}

/// Validates a cron-like schedule string. Accepts `*/n`, numeric, `*` and
/// comma lists across 5 standard fields (min hour dom mon dow).
pub fn validate_schedule(schedule: Option<&str>) -> Result<(), String> {
    let Some(raw) = schedule else {
        return Ok(());
    };
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(());
    }
    let fields: Vec<&str> = raw.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(format!(
            "schedule must have 5 cron fields (min hour dom mon dow), got {}",
            fields.len()
        ));
    }
    for field in fields {
        for part in field.split(',') {
            if part == "*" || part == "?" {
                continue;
            }
            if let Some(step) = part.strip_prefix("*/") {
                if step.parse::<u32>().map(|v| v >= 1).unwrap_or(false) {
                    continue;
                }
            }
            if let Some((lo, hi)) = part.split_once('-') {
                if lo.parse::<u32>().ok().zip(hi.parse::<u32>().ok()).is_some() {
                    continue;
                }
            }
            if part.parse::<u32>().is_err() {
                return Err(format!("invalid cron field: {part}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_sensitive_auth_extracts_secrets() {
        let config = serde_json::json!({
            "auth_type": "bearer",
            "api_key": "sk_live_123",
            "base_url": "https://api.example.com",
            "username": "bob"
        });
        let (sanitized, secrets) = split_sensitive_auth(&config);
        assert_eq!(secrets.get("api_key").map(String::as_str), Some("sk_live_123"));
        assert!(sanitized.get("api_key").is_none());
        assert_eq!(sanitized["username"], "bob");
        assert_eq!(sanitized["base_url"], "https://api.example.com");
    }

    #[test]
    fn oauth2_tokens_are_vaulted_not_persisted() {
        let config = serde_json::json!({
            "auth_type": "oauth2",
            "base_url": "https://api.example.com",
            "oauth2_client_id": "client-1",
            "oauth2_client_secret": "shh",
            "oauth2_token_url": "https://login.example/token",
            "access_token": "ya29.live",
            "refresh_token": "refresh-live",
            "expires_at": "2026-11-10T00:00:00Z"
        });
        let (sanitized, secrets) = split_sensitive_auth(&config);
        for key in ["access_token", "refresh_token", "oauth2_client_secret"] {
            assert!(
                sanitized.get(key).is_none(),
                "{key} must not stay in the row config"
            );
            assert!(secrets.contains_key(key), "{key} must be vaulted");
        }
        assert_eq!(sanitized["base_url"], "https://api.example.com");
        assert_eq!(sanitized["oauth2_client_id"], "client-1");
    }

    #[test]
    fn test_split_sensitive_auth_non_object() {
        let (sanitized, secrets) = split_sensitive_auth(&serde_json::json!("plain"));
        assert!(secrets.is_empty());
        assert_eq!(sanitized, serde_json::json!("plain"));
    }

    #[test]
    fn test_secrets_path_scoped_per_org_bot() {
        let p = secrets_path("org-1", "bot-1", "conn-1");
        assert_eq!(p, "gbo/orgs/org-1/bots/bot-1/sources/conn-1");
    }

    #[test]
    fn test_validate_schedule() {
        assert!(validate_schedule(None).is_ok());
        assert!(validate_schedule(Some("0 * * * *")).is_ok());
        assert!(validate_schedule(Some("*/15 * * * *")).is_ok());
        assert!(validate_schedule(Some("0 9 * * 1-5")).is_ok());
        assert!(validate_schedule(Some("0 9 * *")).is_err());
        assert!(validate_schedule(Some("bad * * * *")).is_err());
    }
}
