//! Transport half of the Vault health probe (#3162, #3297): resolve the
//! connection from the environment, build the client, run one bounded request.
//!
//! The request runs on a blocking thread with its own single-threaded runtime.
//! A readiness probe measures the *dependency*, so it must not share a fate
//! with the process runtime: in production every request waited 5–13 s behind
//! a busy worker pool, this probe's 3 s deadline fired seconds late, and a
//! Vault that answered `curl` in 27 ms was reported `unreachable` (#3297).

use std::path::Path;
use std::time::Duration;

use crate::vault_status::{
    addr_configured, ca_cert_path, classify, skip_verify, VaultHealth, VaultState, HEALTH_PATH,
};

/// Everything the probe needs, resolved from the environment once so the HTTP
/// call can run on its own thread.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProbePlan {
    url: String,
    skip_verify: bool,
    ca_cert: String,
    ca_required: bool,
}

impl ProbePlan {
    /// `None` when Vault is not configured for this install at all.
    fn from_env() -> Option<Self> {
        if !addr_configured() {
            return None;
        }
        let addr = crate::vault_addr::pick_vault_addr(std::env::var("VAULT_ADDR").ok().as_deref());
        let (ca_cert, ca_required) = ca_cert_path();
        Some(Self {
            url: format!("{}{HEALTH_PATH}", addr.trim_end_matches('/')),
            skip_verify: skip_verify(),
            ca_cert,
            ca_required,
        })
    }
}

/// Builds the HTTP client for the probe. A certificate or configuration
/// failure is reported as a client-build error so the caller can say the probe
/// could not run instead of claiming a state it never observed.
///
/// The probe presents no client certificate: `SecretsManager` does not install
/// one on its Vault client either (`manager.rs` only logs that the files
/// exist), so a probe that required mTLS would disagree with the client whose
/// health it reports.
fn probe_client(plan: &ProbePlan, timeout: Duration) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(2)));

    if plan.skip_verify {
        log::warn!("Vault health probe runs with TLS verification disabled (VAULT_SKIP_VERIFY)");
        return builder
            .danger_accept_invalid_certs(true)
            .build()
            .map_err(|e| format!("could not build Vault probe client: {e}"));
    }

    if Path::new(&plan.ca_cert).is_file() {
        let pem = std::fs::read(&plan.ca_cert)
            .map_err(|e| format!("could not read Vault CA {}: {e}", plan.ca_cert))?;
        let certificate = reqwest::Certificate::from_pem(&pem)
            .map_err(|e| format!("could not parse Vault CA {}: {e}", plan.ca_cert))?;
        builder = builder.add_root_certificate(certificate);
    } else if plan.ca_required {
        // Falling back to the system roots here would verify the store against
        // public CAs after an operator explicitly pointed at a bundle: the
        // failure would surface as a TLS error or, worse, as a silent success.
        return Err(format!(
            "Vault CA {} does not exist (VAULT_CACERT)",
            plan.ca_cert
        ));
    }

    builder
        .build()
        .map_err(|e| format!("could not build Vault probe client: {e}"))
}

/// The error with its cause chain, because reqwest's `Display` prints only
/// "error sending request for url (…)" — the DNS, connect or TLS cause that an
/// operator needs lives in `source()` (#3297).
fn describe(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(" -> ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// Probes `/v1/sys/health` with a bounded timeout. Never fails: a probe that
/// cannot observe anything reports `probe_unavailable`, because a probe must
/// not become an outage of its own nor report a store that is fine as broken.
pub async fn probe(timeout: Duration) -> VaultHealth {
    let Some(plan) = ProbePlan::from_env() else {
        return VaultHealth::without_answer(VaultState::NotConfigured);
    };
    match tokio::task::spawn_blocking(move || probe_on_its_own_thread(&plan, timeout)).await {
        Ok(health) => health,
        Err(e) => {
            log::warn!("Vault health probe unavailable: probe task failed: {e}");
            VaultHealth::without_answer(VaultState::ProbeUnavailable)
        }
    }
}

fn probe_on_its_own_thread(plan: &ProbePlan, timeout: Duration) -> VaultHealth {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            log::warn!("Vault health probe unavailable: cannot start its runtime: {e}");
            return VaultHealth::without_answer(VaultState::ProbeUnavailable);
        }
    };
    runtime.block_on(probe_http(plan, timeout))
}

async fn probe_http(plan: &ProbePlan, timeout: Duration) -> VaultHealth {
    let client = match probe_client(plan, timeout) {
        Ok(client) => client,
        Err(e) => {
            // The probe never ran: no state was observed, so claiming
            // `unreachable` would report a healthy store as broken (#3297).
            log::warn!("Vault health probe unavailable: {e}");
            return VaultHealth::without_answer(VaultState::ProbeUnavailable);
        }
    };

    let response = match client.get(&plan.url).send().await {
        Ok(response) => response,
        Err(e) if e.is_timeout() => {
            // Our own budget ran out. The store may be slow, or the probe may
            // have waited on a busy machine, but nothing was observed either
            // way — "unreachable" is a claim this probe cannot make.
            log::warn!(
                "Vault health probe exceeded its {} ms budget: {}",
                timeout.as_millis(),
                describe(&e)
            );
            return VaultHealth::without_answer(VaultState::ProbeUnavailable);
        }
        Err(e) => {
            // warn, not debug: a probe that cannot reach the store is the one
            // signal an operator needs, and INFO-level production logs hid it.
            log::warn!("Vault health probe did not answer: {}", describe(&e));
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
