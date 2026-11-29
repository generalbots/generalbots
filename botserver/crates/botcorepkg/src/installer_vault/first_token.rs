//! Issues the server's scoped Vault token on a first run, in an order that
//! holds on a slow machine.
//!
//! Right after `operator unseal` a Raft-backed Vault is still a standby node
//! (health 429) until it wins its own election; on a starved machine that
//! window lasts many seconds, and a policy or token call made inside it can
//! fail. The root token lives only in memory during the first run, so a lost
//! attempt cannot be repeated later: this step waits until Vault is active,
//! retries the token creation a bounded number of times, stores the token and
//! reads it back before the first run may continue. No token is ever logged.

use log::{info, warn};
use std::time::Duration;

/// What `sys/health` answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultHealth {
    Active,
    Standby,
    Sealed,
    Uninitialized,
    NoAnswer,
}

/// Maps the HTTP status of `GET /v1/sys/health` (no query options).
pub fn classify_health(status: Option<u16>) -> VaultHealth {
    match status {
        Some(200) => VaultHealth::Active,
        Some(429) | Some(472) | Some(473) => VaultHealth::Standby,
        Some(503) => VaultHealth::Sealed,
        Some(501) => VaultHealth::Uninitialized,
        _ => VaultHealth::NoAnswer,
    }
}

/// How long the first run may wait and how often it may try.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// Longest wait for Vault to become active, per wait.
    pub active_wait: Duration,
    pub poll: Duration,
    pub create_attempts: u32,
}

impl Budget {
    /// Generous for a starved first run, still bounded: the wizard shows a
    /// failure instead of reporting a half-ready vault.
    pub const FIRST_RUN: Budget = Budget {
        active_wait: Duration::from_secs(240),
        poll: Duration::from_secs(2),
        create_attempts: 5,
    };
}

/// The Vault operations this step needs; the CLI implements them, tests fake them.
pub trait FirstTokenOps {
    fn health(&self) -> VaultHealth;
    /// Feeds the stored unseal keys again (a lost unseal call leaves Vault sealed).
    fn unseal(&self);
    /// A new scoped token, or why it could not be made (never a secret).
    fn create_scoped(&self) -> Result<String, String>;
    fn store(&self, token: &str) -> Result<(), String>;
    fn stored(&self) -> Option<String>;
    fn pause(&self, duration: Duration);
    /// Time since the step began (a fake clock in tests).
    fn elapsed(&self) -> Duration;
}

/// Waits until Vault is active, unsealing it again when it reports sealed.
pub fn wait_active<O: FirstTokenOps>(ops: &O, budget: Budget) -> Result<(), String> {
    let began = ops.elapsed();
    loop {
        let state = ops.health();
        match state {
            VaultHealth::Active => return Ok(()),
            VaultHealth::Sealed => ops.unseal(),
            _ => {}
        }
        if ops.elapsed().saturating_sub(began) >= budget.active_wait {
            return Err(format!(
                "the vault was not active after {} seconds (last state: {state:?})",
                budget.active_wait.as_secs()
            ));
        }
        ops.pause(budget.poll);
    }
}

/// Creates, stores and verifies the scoped token. Returns the token for this
/// process; the error names the step that failed.
pub fn issue_first_token<O: FirstTokenOps>(ops: &O, budget: Budget) -> Result<String, String> {
    let attempts = budget.create_attempts.max(1);
    let mut last = String::new();
    for attempt in 1..=attempts {
        wait_active(ops, budget)?;
        match ops.create_scoped() {
            Ok(token) => {
                ops.store(&token)?;
                if ops.stored().as_deref() != Some(token.as_str()) {
                    return Err("the stored server token does not read back".to_string());
                }
                info!("Scoped Vault token created and stored (attempt {attempt} of {attempts})");
                return Ok(token);
            }
            Err(reason) => {
                warn!("Scoped Vault token attempt {attempt} of {attempts} failed: {reason}");
                last = reason;
                if attempt < attempts {
                    ops.pause(budget.poll * attempt);
                }
            }
        }
    }
    Err(format!("creating the server token failed {attempts} times: {last}"))
}

#[cfg(test)]
#[path = "first_token_tests.rs"]
mod tests;
