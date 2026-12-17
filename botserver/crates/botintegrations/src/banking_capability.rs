//! Read-only Wise statement capability gate (#4393).
//!
//! This module is standard-library only so the offline `botcheck` harness can
//! execute the disable/rollback rules directly without a database, Vault,
//! network, browser or live provider. Disabling the statement capability is a
//! one-way gate for statement reads/imports only: profile and balance lookups,
//! legacy Wise transfer permissions, previously posted billing allocations and
//! previously verified statement evidence are never touched.

/// Operator kill-switch environment variable. Default is enabled; `off`,
/// `false`, `0`, `disabled` (or any unrecognized non-empty value) disable the
/// Wise statement capability.
pub const WISE_STATEMENT_CAPABILITY_ENV: &str = "INTEGRATION_WISE_STATEMENTS";

/// Per-connection capability key stored in `integration_connections.configuration`.
pub const WISE_STATEMENT_CAPABILITY_CONFIG_KEY: &str = "statement_capability";

/// Distinct failure code returned when the statement capability is disabled.
pub const ERR_STATEMENT_CAPABILITY_DISABLED: &str = "statement_capability_disabled";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatementCapability {
    Enabled,
    Disabled,
}

impl StatementCapability {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
        }
    }

    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// Parses one operator/configuration capability flag. Absent or blank values
/// return `None` so the caller keeps the default (enabled). Explicit false
/// tokens disable; unrecognized non-empty values fail closed.
pub fn parse_statement_capability_flag(raw: &str) -> Option<bool> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return None;
    }
    match normalized.as_str() {
        "on" | "true" | "1" | "yes" | "enabled" | "enable" | "active" => Some(true),
        _ => Some(false),
    }
}

/// Effective capability from the provider/operator flag and the per-connection
/// flag. Missing flags preserve the legacy enabled behavior; either explicit
/// disable removes the statement capability.
pub fn statement_capability(
    provider_flag: Option<&str>,
    connection_flag: Option<&str>,
) -> StatementCapability {
    let disabled = provider_flag
        .and_then(parse_statement_capability_flag)
        .map(|enabled| !enabled)
        .unwrap_or(false)
        || connection_flag
            .and_then(parse_statement_capability_flag)
            .map(|enabled| !enabled)
            .unwrap_or(false);
    if disabled {
        StatementCapability::Disabled
    } else {
        StatementCapability::Enabled
    }
}

/// Effective capability for one provider. The operator kill-switch applies to
/// Wise; a per-connection flag applies to any banking provider that opts into
/// statement capability configuration.
pub fn effective_statement_capability(
    provider_slug: &str,
    provider_flag: Option<&str>,
    connection_flag: Option<&str>,
) -> StatementCapability {
    let provider_flag = if provider_slug.trim().eq_ignore_ascii_case("wise") {
        provider_flag
    } else {
        None
    };
    statement_capability(provider_flag, connection_flag)
}

/// Capability gate for one provider action. Disabling the statement capability
/// only blocks statement actions; profile, balance and legacy transfer actions
/// keep their existing behavior.
pub fn capability_allows_action(capability: StatementCapability, action: &str) -> bool {
    let is_statement_action = action.trim().to_ascii_lowercase().contains("statement");
    if is_statement_action {
        capability.is_enabled()
    } else {
        true
    }
}

/// Synthetic evidence snapshot used by the offline rollback fixture. Disabling
/// the statement capability must leave every field unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatementEvidenceSnapshot {
    pub statement_scope_count: usize,
    pub last_verified_statement_start: Option<String>,
    pub last_verified_statement_end: Option<String>,
    pub last_verified_statement_currency: Option<String>,
    pub statement_transaction_count: usize,
    pub allocation_count: usize,
}

/// Applies the capability disable and returns the new capability together with
/// the preserved evidence snapshot. This is a pure policy helper: it has no
/// mutation path for consent evidence, imported statement rows or allocations.
pub fn disable_statement_capability(
    provider_flag: Option<&str>,
    connection_flag: Option<&str>,
    evidence: &StatementEvidenceSnapshot,
) -> (StatementCapability, StatementEvidenceSnapshot) {
    (
        statement_capability(provider_flag, connection_flag),
        evidence.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_flags_keep_capability_enabled_and_false_tokens_disable_it() {
        assert_eq!(statement_capability(None, None), StatementCapability::Enabled);
        assert_eq!(
            statement_capability(Some("on"), Some("true")),
            StatementCapability::Enabled
        );
        for flag in ["off", "false", "0", "no", "disabled", "disable"] {
            assert_eq!(
                statement_capability(Some(flag), None),
                StatementCapability::Disabled
            );
        }
        assert_eq!(
            statement_capability(None, Some("disabled")),
            StatementCapability::Disabled
        );
        assert_eq!(
            statement_capability(Some("unknown-token"), None),
            StatementCapability::Disabled
        );
    }

    #[test]
    fn disable_preserves_non_feed_actions_and_evidence() {
        let disabled = statement_capability(Some("off"), None);
        assert!(capability_allows_action(disabled, "wise.accounts.list"));
        assert!(capability_allows_action(disabled, "wise.balances.get"));
        assert!(capability_allows_action(disabled, "wise.transfers.create"));
        assert!(!capability_allows_action(disabled, "wise.statements.list"));
        let evidence = StatementEvidenceSnapshot {
            statement_scope_count: 2,
            last_verified_statement_start: Some("2026-01-01T00:00:00Z".to_string()),
            last_verified_statement_end: Some("2026-02-01T00:00:00Z".to_string()),
            last_verified_statement_currency: Some("USD, EUR".to_string()),
            statement_transaction_count: 3,
            allocation_count: 1,
        };
        let (capability, preserved) =
            disable_statement_capability(Some("off"), None, &evidence);
        assert_eq!(capability, StatementCapability::Disabled);
        assert_eq!(preserved, evidence);
    }
}
