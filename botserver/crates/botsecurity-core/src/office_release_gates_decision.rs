//! Pure release-gate decisions for the #4721 (Q05) capability matrix.

use std::collections::BTreeSet;

use super::{
    policy, CapabilityRow, LegacyStage, NativeWriteCapability, OfficeFormat, OfficeOperation,
    ReleasePolicy, RustStage, MPP_NATIVE_WRITE_CODE, NATIVE_WRITE_DISABLED_CODE,
    OPT_IN_TENANTS_ENV, OUTPUT_FORMAT_MISMATCH_CODE, UNKNOWN_OUTPUT_CODE,
};

/// Which route family the caller selected explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseRoute {
    Legacy,
    Rust,
}

/// Runtime flags supplied by config.csv / environment or a caller's test
/// harness. Missing flags are simply not enabled; nothing defaults on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseContext {
    pub enabled_flags: BTreeSet<String>,
    pub opted_in_tenants: BTreeSet<String>,
    pub tenant_id: Option<String>,
}

impl ReleaseContext {
    /// Read only the documented release switches and tenant allowlist through
    /// `lookup`. Pure and deterministic for tests; no process environment is
    /// touched unless [`Self::from_env`] is used by the caller.
    pub fn from_lookup<F>(tenant_id: Option<&str>, mut lookup: F) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let mut enabled_flags = BTreeSet::new();
        for row in &policy().capabilities {
            for flag in [
                Some(&row.rust.feature_flag),
                row.rust.opt_in_flag.as_ref(),
                row.rust.shadow_flag.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                if lookup(flag.as_str()).is_some_and(|value| flag_value_enabled(value.as_str())) {
                    enabled_flags.insert(flag.to_string());
                }
            }
        }
        let mut opted_in_tenants = BTreeSet::new();
        if let Some(raw) = lookup(OPT_IN_TENANTS_ENV) {
            for tenant in raw.split(',').map(str::trim).filter(|value| !value.is_empty()) {
                opted_in_tenants.insert(tenant.to_string());
            }
        }
        Self {
            enabled_flags,
            opted_in_tenants,
            tenant_id: tenant_id.map(str::to_string),
        }
    }

    /// Resolve the same documented runtime rollout switches as
    /// [`crate::office_release_rollout::ResolvedRolloutPolicy::from_env`].
    /// Keeping the process read in that one rollout loader preserves its
    /// malformed/unknown-key validation and avoids a second ad-hoc env scan.
    #[must_use]
    pub fn from_env(tenant_id: Option<&str>) -> Self {
        crate::office_release_rollout::ResolvedRolloutPolicy::from_env().context(tenant_id)
    }

    #[must_use]
    pub fn with_flag(mut self, flag: &str) -> Self {
        self.enabled_flags.insert(flag.to_string());
        self
    }

    #[must_use]
    pub fn with_flags(mut self, flags: &[&str]) -> Self {
        for flag in flags {
            self.enabled_flags.insert((*flag).to_string());
        }
        self
    }

    #[must_use]
    pub fn with_opted_in_tenant(mut self, tenant: &str) -> Self {
        self.opted_in_tenants.insert(tenant.to_string());
        self
    }

    #[must_use]
    pub fn flag_enabled(&self, flag: &str) -> bool {
        self.enabled_flags.contains(flag)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseGrant {
    pub route: String,
    pub mode: &'static str,
    /// False for contract-only rows that no runtime handler calls yet.
    pub wired: bool,
    pub renderer: String,
    pub version: String,
    pub write_allowed: bool,
    pub shadow_read_only: bool,
    pub rollback_stop_flag: Option<String>,
    pub silent_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseRefusal {
    pub code: &'static str,
    pub route: String,
    pub reason: String,
    pub fallback_allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseDecision {
    Allow(ReleaseGrant),
    Shadow(ReleaseGrant),
    Refuse(ReleaseRefusal),
}

impl ReleaseDecision {
    #[must_use]
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow(_) | Self::Shadow(_))
    }

    #[must_use]
    pub fn write_allowed(&self) -> bool {
        matches!(self, Self::Allow(grant) if grant.write_allowed)
    }

    #[must_use]
    pub fn code(&self) -> Option<&'static str> {
        match self {
            Self::Refuse(refusal) => Some(refusal.code),
            Self::Allow(_) | Self::Shadow(_) => None,
        }
    }
}

fn flag_value_enabled(value: &str) -> bool {
    matches!(value.trim(), "1") || value.trim().eq_ignore_ascii_case("true")
}

fn validate_requested_output(
    table: &ReleasePolicy,
    format: OfficeFormat,
    requested_output: Option<&str>,
) -> Option<ReleaseDecision> {
    let raw = requested_output?.trim();
    if raw.is_empty() {
        return None;
    }
    let normalized = raw.to_ascii_lowercase();
    let Some((_, entry)) = table
        .native_write
        .iter()
        .find(|(_, entry)| entry.matches_output(&normalized))
    else {
        return Some(refuse(
            UNKNOWN_OUTPUT_CODE,
            "native_write",
            format!("requested output {raw:?} has no native-write capability entry"),
        ));
    };
    if !entry.enabled || !entry.native_write {
        let route = if entry.format == "mpp" {
            "project.mpp_native".to_string()
        } else {
            format!("native_write.{}", entry.format)
        };
        let reason = entry
            .reason
            .clone()
            .unwrap_or_else(|| format!("native write for {} is disabled", entry.format));
        return Some(refuse(native_write_code(entry), &route, reason));
    }
    if entry.product_format != format {
        return Some(refuse(
            OUTPUT_FORMAT_MISMATCH_CODE,
            "native_write",
            format!(
                "requested output {} belongs to {}, not {}",
                entry.format,
                entry.product_format.as_str(),
                format.as_str()
            ),
        ));
    }
    None
}

fn native_write_code(entry: &NativeWriteCapability) -> &'static str {
    match entry.code.as_deref() {
        Some(MPP_NATIVE_WRITE_CODE) => MPP_NATIVE_WRITE_CODE,
        _ => NATIVE_WRITE_DISABLED_CODE,
    }
}

fn refuse(code: &'static str, route: &str, reason: String) -> ReleaseDecision {
    ReleaseDecision::Refuse(ReleaseRefusal {
        code,
        route: route.to_string(),
        reason,
        // A refused new write is never retried through a hidden fallback.
        fallback_allowed: false,
    })
}

fn grant(
    route: String,
    mode: &'static str,
    row: &CapabilityRow,
    operation: OfficeOperation,
    stop_flag: Option<String>,
) -> ReleaseGrant {
    ReleaseGrant {
        route,
        mode,
        wired: row.rust.wired,
        renderer: row.renderer.clone(),
        version: row.version.clone(),
        write_allowed: operation.is_write(),
        shadow_read_only: false,
        rollback_stop_flag: stop_flag,
        silent_fallback: false,
    }
}

fn decide_legacy(row: &CapabilityRow, operation: OfficeOperation) -> ReleaseDecision {
    match row.legacy.stage {
        LegacyStage::LegacyStable => match row.legacy.route.as_deref() {
            Some(route) if !route.is_empty() => ReleaseDecision::Allow(ReleaseGrant {
                route: route.to_string(),
                mode: "legacy_stable",
                wired: true,
                renderer: "legacy".to_string(),
                version: "legacy".to_string(),
                write_allowed: operation.is_write(),
                shadow_read_only: false,
                rollback_stop_flag: None,
                silent_fallback: false,
            }),
            _ => refuse(
                "office_release_legacy_unsupported",
                "legacy",
                "legacy route is not declared for this capability".to_string(),
            ),
        },
        LegacyStage::Unsupported => refuse(
            "office_release_legacy_unsupported",
            row.legacy.route.as_deref().unwrap_or("legacy"),
            "legacy route does not implement this operation".to_string(),
        ),
    }
}

fn decide_rust(
    row: &CapabilityRow,
    operation: OfficeOperation,
    context: &ReleaseContext,
) -> ReleaseDecision {
    let route = row.rust.route.as_str();
    if !matches!(row.rust.stage, RustStage::Disabled | RustStage::Unsupported)
        && !context.flag_enabled(&row.rust.feature_flag)
    {
        return refuse(
            "office_release_feature_disabled",
            route,
            format!("feature flag {} is not enabled", row.rust.feature_flag),
        );
    }
    match row.rust.stage {
        RustStage::Disabled => refuse(
            "office_release_disabled",
            route,
            "new Rust route is disabled for this capability".to_string(),
        ),
        RustStage::Unsupported => refuse(
            "office_release_unsupported",
            route,
            "new Rust route is unsupported for this capability".to_string(),
        ),
        RustStage::ShadowReadOnly => match row.rust.shadow_flag.as_deref() {
            Some(flag) if context.flag_enabled(flag) => ReleaseDecision::Shadow(ReleaseGrant {
                route: route.to_string(),
                mode: "shadow_read_only",
                wired: row.rust.wired,
                renderer: row.renderer.clone(),
                version: row.version.clone(),
                // Shadow mode compares read-only output and never writes.
                write_allowed: false,
                shadow_read_only: true,
                rollback_stop_flag: Some(row.rust.feature_flag.clone()),
                silent_fallback: false,
            }),
            _ => refuse(
                "office_release_shadow_disabled",
                route,
                format!(
                    "shadow flag {} is not enabled",
                    row.rust.shadow_flag.as_deref().unwrap_or("<missing>")
                ),
            ),
        },
        RustStage::OptInTestTenants => {
            let Some(opt_in_flag) = row.rust.opt_in_flag.as_deref() else {
                return refuse(
                    "office_release_opt_in_missing",
                    route,
                    "test-tenant opt-in flag is missing".to_string(),
                );
            };
            if !context.flag_enabled(opt_in_flag) {
                return refuse(
                    "office_release_opt_in_required",
                    route,
                    format!("opt-in flag {opt_in_flag} is not enabled"),
                );
            }
            let Some(tenant) = context
                .tenant_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                return refuse(
                    "office_release_tenant_required",
                    route,
                    "test-tenant opt-in requires a tenant id".to_string(),
                );
            };
            if !context.opted_in_tenants.contains(tenant) {
                return refuse(
                    "office_release_tenant_not_opted_in",
                    route,
                    format!("tenant {tenant} is not in the opt-in test allowlist"),
                );
            }
            ReleaseDecision::Allow(grant(
                route.to_string(),
                "opt_in_test_tenants",
                row,
                operation,
                Some(row.rust.feature_flag.clone()),
            ))
        }
        RustStage::Stable => ReleaseDecision::Allow(grant(
            route.to_string(),
            "stable",
            row,
            operation,
            Some(row.rust.feature_flag.clone()),
        )),
    }
}

/// Pure gate decision for one explicitly selected route. Unknown capability
/// rows fail closed; native MPP writing is refused even when every flag is on.
#[must_use]
pub fn decide(
    format: OfficeFormat,
    operation: OfficeOperation,
    route: ReleaseRoute,
    requested_output: Option<&str>,
    context: &ReleaseContext,
) -> ReleaseDecision {
    let table = policy();
    if !table.fail_closed {
        return refuse(
            "office_release_policy_not_fail_closed",
            "unknown",
            "release matrix is not marked fail-closed".to_string(),
        );
    }
    if let Some(decision) = validate_requested_output(table, format, requested_output) {
        return decision;
    }
    let mut matches = table
        .capabilities
        .iter()
        .filter(|row| row.format == format && row.operation == operation);
    let Some(row) = matches.next() else {
        return refuse(
            "office_release_unknown_capability",
            "unknown",
            format!("no capability row for {}/{}", format.as_str(), operation.as_str()),
        );
    };
    if matches.next().is_some() {
        return refuse(
            "office_release_ambiguous_capability",
            "unknown",
            format!(
                "duplicate capability rows for {}/{}",
                format.as_str(),
                operation.as_str()
            ),
        );
    }
    match route {
        ReleaseRoute::Legacy => decide_legacy(row, operation),
        ReleaseRoute::Rust => decide_rust(row, operation, context),
    }
}

/// Name-based entry point for adapters/tests that receive strings from a
/// request; unrecognised names are refused without guessing.
#[must_use]
pub fn decide_by_names(
    format_name: &str,
    operation_name: &str,
    route: ReleaseRoute,
    requested_output: Option<&str>,
    context: &ReleaseContext,
) -> ReleaseDecision {
    let Some(format) = OfficeFormat::parse(format_name) else {
        return refuse(
            "office_release_unknown_format",
            "unknown",
            format!("unknown office format {format_name:?}"),
        );
    };
    let Some(operation) = OfficeOperation::parse(operation_name) else {
        return refuse(
            "office_release_unknown_operation",
            "unknown",
            format!("unknown office operation {operation_name:?}"),
        );
    };
    decide(format, operation, route, requested_output, context)
}
