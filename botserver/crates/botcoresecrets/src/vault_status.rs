//! Vault/OpenBao health, classified into a state an operator can act on
//! (#3162).
//!
//! A sealed Vault is the failure mode that took the site down: `gbo/tables`
//! could not be read, the database pool could not be built, and the process
//! reported a generic connection error while a supervisor restarted it in a
//! loop. `/v1/sys/health` returns the real cause in its body — including the
//! `sealed` and `initialized` flags — but it answers `503` in exactly that
//! case, so a client that treats "non-2xx" as an opaque error never learns the
//! reason. This module keeps the distinction: body first, status code second.
//!
//! No token is sent and no secret value is read: the health endpoint is
//! unauthenticated by design, which is what makes it usable while Vault is
//! sealed and cannot serve a token-scoped read.

use std::path::Path;
use std::time::Duration;

/// Health endpoint, relative to the Vault address.
pub const HEALTH_PATH: &str = "/v1/sys/health";

/// What the probe learned. Every variant is a decision, not a symptom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultState {
    /// Address and token are not configured; Vault is not part of this build.
    NotConfigured,
    /// Reachable, unsealed and initialized.
    Ok,
    /// Unsealed standby; reads are served once the request is forwarded.
    Standby,
    /// Unsealed performance standby.
    PerformanceStandby,
    /// Reachable but sealed: no secret can be read until an operator unseals.
    Sealed,
    /// Reachable but never initialized: there is no store to unseal.
    NotInitialized,
    /// No answer at all (process down, wrong address, TLS refusal, timeout).
    Unreachable,
}

impl VaultState {
    /// Stable, secret-free name used in health payloads and log lines.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::Ok => "ok",
            Self::Standby => "standby",
            Self::PerformanceStandby => "performance_standby",
            Self::Sealed => "sealed",
            Self::NotInitialized => "not_initialized",
            Self::Unreachable => "unreachable",
        }
    }

    /// Whether secret reads can be served right now.
    #[must_use]
    pub fn serves_reads(self) -> bool {
        matches!(self, Self::Ok | Self::Standby | Self::PerformanceStandby)
    }

    /// Whether the state is a definite outage, as opposed to a dependency that
    /// may still answer from a cache. `Unreachable` is deliberately excluded:
    /// the process may be holding a cached credential, so it degrades rather
    /// than refusing traffic. Sealed and uninitialized cannot serve anything.
    #[must_use]
    pub fn blocks_service(self) -> bool {
        matches!(self, Self::Sealed | Self::NotInitialized)
    }
}

/// Result of one probe. `status_code` is `None` when no HTTP answer arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VaultHealth {
    pub state: VaultState,
    pub status_code: Option<u16>,
    pub initialized: bool,
    pub sealed: bool,
}

impl VaultHealth {
    fn without_answer(state: VaultState) -> Self {
        Self {
            state,
            status_code: None,
            initialized: false,
            sealed: false,
        }
    }

    /// One line naming the dependency and its state, e.g. `vault: sealed`.
    #[must_use]
    pub fn reason(&self) -> String {
        format!("vault: {}", self.state.as_str())
    }
}

/// Classifies a health answer. The JSON body wins when it is present because
/// Vault reports `sealed`/`initialized` there for every status code; the HTTP
/// status code is the fallback for a body that is missing or unparsable.
#[must_use]
pub fn classify(status_code: u16, body: Option<&serde_json::Value>) -> VaultState {
    if let Some(body) = body {
        // A fresh Vault answers `sealed: true` too, so `initialized: false`
        // has to win: "not initialised" is the diagnosable state, and an
        // operator who reads "sealed" would go looking for the unseal keys.
        if body.get("initialized").and_then(serde_json::Value::as_bool) == Some(false) {
            return VaultState::NotInitialized;
        }
        if body.get("sealed").and_then(serde_json::Value::as_bool) == Some(true) {
            return VaultState::Sealed;
        }
        if body
            .get("performance_standby")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            return VaultState::PerformanceStandby;
        }
        if body.get("standby").and_then(serde_json::Value::as_bool) == Some(true) {
            return VaultState::Standby;
        }
        return VaultState::Ok;
    }

    match status_code {
        200 => VaultState::Ok,
        429 | 473 => VaultState::Standby,
        472 => VaultState::PerformanceStandby,
        501 => VaultState::NotInitialized,
        503 => VaultState::Sealed,
        _ => VaultState::Unreachable,
    }
}

/// Whether `VAULT_ADDR` is set to a non-blank value. The platform default is
/// applied by [`crate::vault_addr::pick_vault_addr`], so the presence of the
/// variable — not the resolved address — decides "configured".
#[must_use]
pub fn addr_configured() -> bool {
    std::env::var("VAULT_ADDR").is_ok_and(|value| !value.trim().is_empty())
}

fn skip_verify() -> bool {
    std::env::var("VAULT_SKIP_VERIFY").is_ok_and(|value| value == "true" || value == "1")
}

/// CA bundle used to verify the Vault listener: `VAULT_CACERT`, else the CA the
/// installer writes into the stack. Both names are on the environment
/// allowlist because they configure the connection *to* the secret store
/// (#3241) — nothing else here is read from the environment.
fn ca_cert_path() -> String {
    if let Ok(value) = std::env::var("VAULT_CACERT") {
        if !value.trim().is_empty() {
            return value;
        }
    }
    let stack = std::env::var("BOTSERVER_STACK_PATH")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            std::env::var("GB_STACK_PATH")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| "/opt/gbo".to_string());
    format!("{stack}/conf/system/certificates/ca/ca.crt")
}

/// Builds the HTTP client for the probe. Certificate failures are reported as
/// a client-build error so the caller can classify the probe as unreachable
/// instead of claiming a state it never observed.
///
/// The probe presents no client certificate: `SecretsManager` does not install
/// one on its Vault client either (`manager.rs` only logs that the files
/// exist), so a probe that required mTLS would disagree with the client whose
/// health it reports.
fn probe_client(timeout: Duration) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(2)));

    if skip_verify() {
        log::warn!("Vault health probe runs with TLS verification disabled (VAULT_SKIP_VERIFY)");
        return builder
            .danger_accept_invalid_certs(true)
            .build()
            .map_err(|e| format!("could not build Vault probe client: {e}"));
    }

    let ca = ca_cert_path();
    if Path::new(&ca).is_file() {
        let pem = std::fs::read(&ca).map_err(|e| format!("could not read Vault CA: {e}"))?;
        let certificate = reqwest::Certificate::from_pem(&pem)
            .map_err(|e| format!("could not parse Vault CA: {e}"))?;
        builder = builder.add_root_certificate(certificate);
    }

    builder
        .build()
        .map_err(|e| format!("could not build Vault probe client: {e}"))
}

/// Probes `/v1/sys/health` with a bounded timeout. Never fails: an error is
/// classified as `Unreachable`, because a probe must not become an outage of
/// its own.
pub async fn probe(timeout: Duration) -> VaultHealth {
    if !addr_configured() {
        return VaultHealth::without_answer(VaultState::NotConfigured);
    }
    let addr = crate::vault_addr::pick_vault_addr(std::env::var("VAULT_ADDR").ok().as_deref());
    let url = format!("{}{HEALTH_PATH}", addr.trim_end_matches('/'));

    let client = match probe_client(timeout) {
        Ok(client) => client,
        Err(e) => {
            log::warn!("Vault health probe unavailable: {e}");
            return VaultHealth::without_answer(VaultState::Unreachable);
        }
    };

    let response = match client.get(&url).send().await {
        Ok(response) => response,
        Err(e) => {
            // warn, not debug: a probe that cannot reach the store is the one
            // signal an operator needs, and INFO-level production logs hid it.
            log::warn!("Vault health probe did not answer: {e}");
            return VaultHealth::without_answer(VaultState::Unreachable);
        }
    };

    let status_code = response.status().as_u16();
    let body_text = response.text().await.unwrap_or_default();
    let body: Option<serde_json::Value> = serde_json::from_str(&body_text).ok();
    let state = classify(status_code, body.as_ref());
    VaultHealth {
        state,
        status_code: Some(status_code),
        initialized: body
            .as_ref()
            .and_then(|value| value.get("initialized"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        sealed: body
            .as_ref()
            .and_then(|value| value.get("sealed"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(state == VaultState::Sealed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sealed_body_is_reported_as_sealed_even_with_a_503() {
        let body = json!({ "initialized": true, "sealed": true, "standby": false });
        assert_eq!(classify(503, Some(&body)), VaultState::Sealed);
    }

    #[test]
    fn an_uninitialized_body_outranks_the_status_code() {
        let body = json!({ "initialized": false, "sealed": true });
        assert_eq!(classify(501, Some(&body)), VaultState::NotInitialized);
    }

    #[test]
    fn an_active_node_is_ok() {
        let body = json!({ "initialized": true, "sealed": false, "standby": false });
        assert_eq!(classify(200, Some(&body)), VaultState::Ok);
    }

    #[test]
    fn standbys_are_distinguished() {
        let standby = json!({ "initialized": true, "sealed": false, "standby": true });
        assert_eq!(classify(429, Some(&standby)), VaultState::Standby);
        let perf = json!({
            "initialized": true,
            "sealed": false,
            "standby": true,
            "performance_standby": true
        });
        assert_eq!(classify(472, Some(&perf)), VaultState::PerformanceStandby);
    }

    #[test]
    fn without_a_body_the_status_code_decides() {
        assert_eq!(classify(200, None), VaultState::Ok);
        assert_eq!(classify(429, None), VaultState::Standby);
        assert_eq!(classify(472, None), VaultState::PerformanceStandby);
        assert_eq!(classify(473, None), VaultState::Standby);
        assert_eq!(classify(501, None), VaultState::NotInitialized);
        assert_eq!(classify(503, None), VaultState::Sealed);
        assert_eq!(classify(502, None), VaultState::Unreachable);
    }

    #[test]
    fn only_sealed_and_uninitialized_block_the_service() {
        assert!(VaultState::Sealed.blocks_service());
        assert!(VaultState::NotInitialized.blocks_service());
        assert!(!VaultState::Unreachable.blocks_service());
        assert!(!VaultState::Standby.blocks_service());
        assert!(!VaultState::NotConfigured.blocks_service());
    }

    #[test]
    fn reads_are_served_by_every_unsealed_state() {
        assert!(VaultState::Ok.serves_reads());
        assert!(VaultState::Standby.serves_reads());
        assert!(VaultState::PerformanceStandby.serves_reads());
        assert!(!VaultState::Sealed.serves_reads());
        assert!(!VaultState::Unreachable.serves_reads());
    }

    #[test]
    fn the_reason_names_the_dependency_and_the_state() {
        let health = VaultHealth::without_answer(VaultState::Sealed);
        assert_eq!(health.reason(), "vault: sealed");
        assert_eq!(health.status_code, None);
        assert_eq!(VaultState::NotInitialized.as_str(), "not_initialized");
    }
}
