//! Scoped Vault policy and token provisioning (#2498).
//!
//! The root token exists only as a transient environment variable for the two
//! CLI calls below. The token handed to the sidecar can read `secret/gbo/*`
//! and health/mount metadata, but cannot manage policies, tokens, auth or raw
//! storage — those stay root-only and in memory during initialize.

use super::secret_store;
use anyhow::{Context, Result};
use botlib::security::SafeCommand;
use std::path::Path;

pub const SIDECAR_POLICY: &str = "gb-sidecar";

pub const SIDECAR_POLICY_TEXT: &str = r#"
# #2498 — scoped token for the botserver sidecar. No auth/, sys/raw, token
# creation or policy management: those remain root-only and in memory at init.
path "secret/data/gbo/*" {
  capabilities = ["create", "read", "update", "delete", "list"]
}
path "secret/metadata/gbo/*" {
  capabilities = ["create", "read", "update", "delete", "list"]
}
path "sys/health" {
  capabilities = ["read"]
}
path "sys/mounts" {
  capabilities = ["read"]
}
path "sys/capabilities-self" {
  capabilities = ["read"]
}
"#;

/// The sidecar token is periodic and renewed at every start. Its period is
/// ten years so that a desktop left closed for months keeps its Vault: the
/// root token is gone after the first run and OpenBao 2.7 refuses an
/// unauthenticated root generation, so a lapsed token cannot be replaced.
/// A period only takes effect up to the server's `max_lease_ttl`, which the
/// local config raises to the same value ([`lease_ttl_config_lines`]).
pub const SIDECAR_TOKEN_PERIOD: &str = "87600h";

/// Every other lease keeps OpenBao's own default lifetime.
pub const SERVER_DEFAULT_LEASE_TTL: &str = "768h";

/// The `config.hcl` lines that let the sidecar period apply in full.
pub fn lease_ttl_config_lines() -> [String; 2] {
    [
        format!("default_lease_ttl = \"{SERVER_DEFAULT_LEASE_TTL}\""),
        format!("max_lease_ttl = \"{SIDECAR_TOKEN_PERIOD}\""),
    ]
}

/// Arguments of the scoped token creation: one policy, periodic, orphan.
pub(super) fn scoped_token_args() -> Vec<String> {
    vec![
        "token".to_string(),
        "create".to_string(),
        "-orphan".to_string(),
        format!("-policy={SIDECAR_POLICY}"),
        format!("-period={SIDECAR_TOKEN_PERIOD}"),
        "-format=json".to_string(),
    ]
}

pub(super) fn vault_command(vault_bin: &Path) -> Result<SafeCommand> {
    let vault_bin_str = vault_bin.to_string_lossy().to_string();
    SafeCommand::new(&vault_bin_str).context("Cannot run vault")
}

/// TLS settings go into the environment: the CLI refuses flags placed before
/// its subcommand, which is where a builder-added flag would land.
pub(super) fn with_tls(mut command: SafeCommand, ca_cert: &Path) -> Result<SafeCommand> {
    if ca_cert.is_file() {
        command = command.env("VAULT_CACERT", &ca_cert.to_string_lossy())?;
    } else {
        log::debug!("Vault CA certificate not found; TLS verification skipped");
        command = command.env("VAULT_SKIP_VERIFY", "true")?;
    }
    Ok(command)
}

/// Create the scoped policy and token. The root token is passed only as a
/// short-lived environment variable to these two CLI invocations.
pub fn create_scoped_token(
    vault_addr: &str,
    root_token: &str,
    ca_cert: &Path,
    vault_bin: &Path,
) -> Result<String> {
    let policy_path = std::env::temp_dir().join(format!(
        "gb-vault-policy-{}-{SIDECAR_POLICY}.hcl",
        std::process::id()
    ));
    secret_store::write_private(&policy_path, SIDECAR_POLICY_TEXT)?;
    let policy_arg = policy_path.to_string_lossy().to_string();

    let command = with_tls(
        vault_command(vault_bin)?
            .env("VAULT_ADDR", vault_addr)?
            .env("VAULT_TOKEN", root_token)?,
        ca_cert,
    )?;
    let result = command
        .args(&["policy", "write", SIDECAR_POLICY])?
        .trusted_arg(&policy_arg)?
        .execute();
    if let Err(e) = std::fs::remove_file(&policy_path) {
        log::warn!("Failed to remove temporary policy file {}: {e}", policy_path.display());
    }
    match result {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            return Err(anyhow::anyhow!(
                "Cannot install the {} Vault policy: {}",
                SIDECAR_POLICY,
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        Err(error) => return Err(anyhow::anyhow!("Cannot install Vault policy: {error}")),
    }

    let command = with_tls(
        vault_command(vault_bin)?
            .env("VAULT_ADDR", vault_addr)?
            .env("VAULT_TOKEN", root_token)?,
        ca_cert,
    )?;
    let output = command
        .args(&scoped_token_args().iter().map(String::as_str).collect::<Vec<_>>())?
        .execute()?;
    if !output.status.success() {
        return Err(anyhow::anyhow!(
            "Cannot create scoped Vault token: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("Cannot parse scoped token response")?;
    let token = json["auth"]["client_token"]
        .as_str()
        .context("No client_token in scoped token response")?;
    Ok(token.to_string())
}

#[cfg(test)]
#[path = "vault_policy_tests.rs"]
mod tests;
