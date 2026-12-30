//! #4721 (Q05) — fail-closed runtime rollout config and enforcement.
//!
//! The embedded release matrix is static; deployments tune it through
//! `GB_OFFICE_RELEASE_*` flags, the opt-in tenant allowlist and a global
//! rollback switch. This loader parses only documented keys and strict boolean
//! values. Malformed values, non-Unicode env entries or unknown
//! `GB_OFFICE_RELEASE_*` keys invalidate the rollout config so every new Rust
//! write fails closed while legacy routes stay available.
//!
//! Rust writers call [`enforce_rust_write`] once before mutating or emitting
//! bytes. Native MPP writing stays disabled and shadow mode can never
//! perform a write, even when every flag is enabled.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::office_release_gates::{
    decide, policy, OfficeFormat, OfficeOperation, ReleaseContext, ReleaseDecision,
    ReleaseRefusal, ReleaseRoute, FLAG_PREFIX, MPP_NATIVE_WRITE_CODE, NATIVE_WRITE_DISABLED_CODE,
    OPT_IN_TENANTS_ENV, OUTPUT_FORMAT_MISMATCH_CODE, UNKNOWN_OUTPUT_CODE,
};

/// Global kill switch for every new Rust Office path.
pub const ROLLBACK_ENV: &str = "GB_OFFICE_RELEASE_ROLLBACK";
/// Refusal code when release runtime configuration is malformed or unknown.
pub const CONFIG_INVALID_CODE: &str = "office_release_config_invalid";
/// Refusal code while the global rollback switch is active.
pub const ROLLBACK_CODE: &str = "office_release_rollback_active";
/// Refusal code for any attempt to satisfy a write through read-only shadow.
pub const SHADOW_READ_ONLY_CODE: &str = "office_release_shadow_read_only";

/// Resolved runtime rollout policy. Tenant ids stay inside this type and are
/// never serialized by [`Self::to_json`] because `/api/product` is public.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRolloutPolicy {
    pub config_valid: bool,
    /// True when at least one `GB_OFFICE_RELEASE_*` key was supplied. An
    /// unconfigured process still fails closed for every new Rust writer
    /// (no feature/opt-in flag is enabled); this flag is honest reporting only.
    pub configured: bool,
    pub rollback_active: bool,
    pub enabled_flags: BTreeSet<String>,
    pub opted_in_tenants: BTreeSet<String>,
    pub unknown_flags: BTreeSet<String>,
    pub malformed_keys: BTreeSet<String>,
    pub errors: Vec<String>,
}

impl Default for ResolvedRolloutPolicy {
    fn default() -> Self {
        Self {
            config_valid: true,
            configured: false,
            rollback_active: false,
            enabled_flags: BTreeSet::new(),
            opted_in_tenants: BTreeSet::new(),
            unknown_flags: BTreeSet::new(),
            malformed_keys: BTreeSet::new(),
            errors: Vec::new(),
        }
    }
}

fn known_flag_names() -> BTreeSet<String> {
    let mut known = BTreeSet::new();
    for row in &policy().capabilities {
        known.insert(row.rust.feature_flag.clone());
        if let Some(flag) = row.rust.opt_in_flag.as_ref() {
            known.insert(flag.clone());
        }
        if let Some(flag) = row.rust.shadow_flag.as_ref() {
            known.insert(flag.clone());
        }
    }
    known
}

fn parse_bool(raw: &str) -> Result<bool, ()> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        _ => Err(()),
    }
}

fn parse_tenants(raw: &str) -> Result<BTreeSet<String>, ()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut tenants = BTreeSet::new();
    for token in trimmed.split(',') {
        let tenant = token.trim();
        if tenant.is_empty() || tenant.len() > 128 {
            return Err(());
        }
        if !tenant.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':' | '@')
        }) {
            return Err(());
        }
        tenants.insert(tenant.to_string());
    }
    Ok(tenants)
}

impl ResolvedRolloutPolicy {
    /// Parse explicit config/env pairs, e.g. from config.csv or a test map.
    #[must_use]
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let entries = pairs
            .into_iter()
            .map(|(key, value)| {
                (
                    key.as_ref().to_string(),
                    Some(value.as_ref().to_string()),
                )
            })
            .collect::<Vec<_>>();
        Self::parse_entries(entries)
    }

    /// Read only `GB_OFFICE_RELEASE_*` entries from the process environment.
    #[must_use]
    pub fn from_env() -> Self {
        let mut entries = Vec::new();
        for (key, value) in std::env::vars_os() {
            let key = match key.into_string() {
                Ok(key) => key,
                Err(raw) => {
                    let lossy = raw.to_string_lossy().into_owned();
                    if lossy.starts_with(FLAG_PREFIX) {
                        entries.push((lossy, None));
                    }
                    continue;
                }
            };
            if key.starts_with(FLAG_PREFIX) {
                entries.push((key, value.into_string().ok()));
            }
        }
        Self::parse_entries(entries)
    }

    fn parse_entries(entries: Vec<(String, Option<String>)>) -> Self {
        let known = known_flag_names();
        let configured = entries
            .iter()
            .any(|(key, _)| key.starts_with(FLAG_PREFIX));
        let mut resolved = Self {
            configured,
            ..Self::default()
        };
        let mut errors = Vec::new();
        for (key, value) in entries {
            if !key.starts_with(FLAG_PREFIX) {
                continue;
            }
            if key == OPT_IN_TENANTS_ENV {
                match value.as_deref().map(parse_tenants) {
                    Some(Ok(tenants)) => resolved.opted_in_tenants = tenants,
                    Some(Err(())) => {
                        resolved.config_valid = false;
                        resolved.malformed_keys.insert(key.clone());
                        errors.push(format!("malformed tenant allowlist in {key}"));
                    }
                    None => {
                        resolved.config_valid = false;
                        resolved.malformed_keys.insert(key.clone());
                        errors.push(format!("non-unicode value for {key}"));
                    }
                }
                continue;
            }
            if key == ROLLBACK_ENV {
                match value.as_deref().map(parse_bool) {
                    Some(Ok(active)) => resolved.rollback_active = active,
                    Some(Err(())) | None => {
                        resolved.config_valid = false;
                        resolved.rollback_active = true;
                        resolved.malformed_keys.insert(key.clone());
                        errors.push(format!("malformed rollback value for {key}"));
                    }
                }
                continue;
            }
            if !known.contains(&key) {
                resolved.config_valid = false;
                resolved.unknown_flags.insert(key.clone());
                errors.push(format!("unknown office release flag {key}"));
                continue;
            }
            match value.as_deref().map(parse_bool) {
                Some(Ok(true)) => {
                    resolved.enabled_flags.insert(key);
                }
                Some(Ok(false)) => {}
                Some(Err(())) => {
                    resolved.config_valid = false;
                    resolved.malformed_keys.insert(key.clone());
                    errors.push(format!("malformed boolean value for {key}"));
                }
                None => {
                    resolved.config_valid = false;
                    resolved.malformed_keys.insert(key.clone());
                    errors.push(format!("non-unicode value for {key}"));
                }
            }
        }
        errors.sort();
        errors.dedup();
        resolved.errors = errors;
        resolved
    }

    #[must_use]
    pub fn context(&self, tenant_id: Option<&str>) -> ReleaseContext {
        ReleaseContext {
            enabled_flags: self.enabled_flags.clone(),
            opted_in_tenants: self.opted_in_tenants.clone(),
            tenant_id: tenant_id.map(str::to_string),
        }
    }

    #[must_use]
    pub fn preflight_refusal_code(&self) -> Option<&'static str> {
        if !self.config_valid {
            Some(CONFIG_INVALID_CODE)
        } else if self.rollback_active {
            Some(ROLLBACK_CODE)
        } else {
            None
        }
    }

    /// Public, redacted rollout view for `/api/product`. It reports counts and
    /// flag names, never tenant ids or raw malformed values, and keeps the
    /// honest `live_proof: "not-run"` marker.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "status": "runtime-config-resolved",
            "live_proof": "not-run",
            "configured": self.configured,
            "config_valid": self.config_valid,
            "rollback_active": self.rollback_active,
            "enabled_flags": self.enabled_flags.iter().cloned().collect::<Vec<_>>(),
            "opted_in_tenant_count": self.opted_in_tenants.len(),
            "tenant_allowlist_configured": !self.opted_in_tenants.is_empty(),
            "unknown_flags": self.unknown_flags.iter().cloned().collect::<Vec<_>>(),
            "malformed_keys": self.malformed_keys.iter().cloned().collect::<Vec<_>>(),
            "errors": self.errors.clone(),
            "refusal_code": self.preflight_refusal_code(),
            "shadow_read_only": true,
            "mpp_native_write": {
                "enabled": false,
                "code": MPP_NATIVE_WRITE_CODE
            }
        })
    }
}

fn decision_route(decision: &ReleaseDecision) -> String {
    match decision {
        ReleaseDecision::Allow(grant) | ReleaseDecision::Shadow(grant) => grant.route.clone(),
        ReleaseDecision::Refuse(refusal) => refusal.route.clone(),
    }
}

fn release_refusal(code: &'static str, route: &str, reason: String) -> ReleaseDecision {
    ReleaseDecision::Refuse(ReleaseRefusal {
        code,
        route: route.to_string(),
        reason,
        fallback_allowed: false,
    })
}

/// Single fail-closed enforcement helper for future Rust writers. Native MPP
/// refusal is preserved first, then malformed config and the rollback switch
/// block every new Rust route, and a shadow write is refused explicitly.
#[must_use]
pub fn enforce_rust_write(
    format: OfficeFormat,
    operation: OfficeOperation,
    requested_output: Option<&str>,
    tenant_id: Option<&str>,
    rollout: &ResolvedRolloutPolicy,
) -> ReleaseDecision {
    let base = decide(
        format,
        operation,
        ReleaseRoute::Rust,
        requested_output,
        &rollout.context(tenant_id),
    );
    if matches!(
        &base,
        ReleaseDecision::Refuse(refusal)
            if matches!(
                refusal.code,
                MPP_NATIVE_WRITE_CODE
                    | NATIVE_WRITE_DISABLED_CODE
                    | UNKNOWN_OUTPUT_CODE
                    | OUTPUT_FORMAT_MISMATCH_CODE
            )
    ) {
        return base;
    }
    let route = decision_route(&base);
    if !rollout.config_valid {
        return release_refusal(
            CONFIG_INVALID_CODE,
            &route,
            "rollout configuration is malformed or has unknown flags; refusing new Rust writes"
                .to_string(),
        );
    }
    if rollout.rollback_active {
        return release_refusal(
            ROLLBACK_CODE,
            &route,
            "global office release rollback is active; refusing new Rust writes".to_string(),
        );
    }
    match base {
        ReleaseDecision::Shadow(grant) if operation.is_write() => release_refusal(
            SHADOW_READ_ONLY_CODE,
            &grant.route,
            "shadow mode is read-only and cannot satisfy a write".to_string(),
        ),
        other => other,
    }
}

#[cfg(test)]
#[path = "office_release_rollout_tests.rs"]
mod tests;
