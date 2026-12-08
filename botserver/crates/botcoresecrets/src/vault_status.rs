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
//!
//! Two things are kept apart on purpose (#3297): a store that answered badly,
//! and a probe that never got to ask. A probe is a measurement of the
//! *dependency*, so it runs on its own thread and its own runtime — a busy
//! process must not turn its own missed deadline into "the store is down".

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
    /// No answer at all: the probe ran, and the connection was refused, reset
    /// or could not complete the TLS handshake.
    Unreachable,
    /// The probe could not be built or could not finish: no usable client
    /// (missing/unreadable CA, no TLS backend) or its budget expired before an
    /// answer arrived (#3297). Distinct from `Unreachable` on purpose: nothing
    /// was observed, so the store must not be reported as broken.
    ProbeUnavailable,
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
            Self::ProbeUnavailable => "probe_unavailable",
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
    pub(crate) fn without_answer(state: VaultState) -> Self {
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

/// The probe itself lives in [`crate::vault_probe`] (transport and threading);
/// this module owns the vocabulary an operator acts on.
pub use crate::vault_probe::probe;

pub(crate) fn skip_verify() -> bool {
    std::env::var("VAULT_SKIP_VERIFY").is_ok_and(|value| value == "true" || value == "1")
}

/// CA bundle used to verify the Vault listener: `VAULT_CACERT`, else the CA the
/// installer writes into the stack. Both names are on the environment
/// allowlist because they configure the connection *to* the secret store
/// (#3241) — nothing else here is read from the environment.
///
/// The flag says whether the path was configured explicitly: an explicitly
/// configured CA that is missing is a configuration error the probe must
/// report, while a stack default that has not been installed yet may fall back
/// to the system roots.
pub(crate) fn ca_cert_path() -> (String, bool) {
    if let Ok(value) = std::env::var("VAULT_CACERT") {
        if !value.trim().is_empty() {
            return (value, true);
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
    (format!("{stack}/conf/system/certificates/ca/ca.crt"), false)
}

#[cfg(test)]
#[path = "vault_status_https_tests.rs"]
mod https_tests;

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
