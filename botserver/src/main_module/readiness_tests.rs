//! Unit tests for the readiness verdict (#3162).
//!
//! The verdict is pure, so the rules that decide `unavailable` versus
//! `degraded` are proven without a server, a Vault or a database.

use super::verdict;
use botcoresecrets::VaultState;

#[test]
fn every_dependency_up_is_ok() {
    let result = verdict(false, false, VaultState::Ok);
    assert_eq!(result.status, "ok");
    assert!(!result.unavailable);
    assert!(result.reasons.is_empty());
}

#[test]
fn a_sealed_vault_makes_the_process_unavailable_and_says_why() {
    let result = verdict(false, false, VaultState::Sealed);
    assert_eq!(result.status, "unavailable");
    assert!(result.unavailable);
    assert_eq!(result.reasons, vec!["vault: sealed".to_string()]);
}

#[test]
fn an_uninitialized_vault_is_unavailable_too() {
    let result = verdict(false, false, VaultState::NotInitialized);
    assert!(result.unavailable);
    assert_eq!(result.reasons, vec!["vault: not_initialized".to_string()]);
}

/// A process holding a cached credential can keep serving, so an unreachable
/// Vault degrades instead of refusing traffic — the distinction the incident
/// needed: "sealed" and "down" are not the same answer.
#[test]
fn an_unreachable_vault_degrades_rather_than_refusing_traffic() {
    let result = verdict(false, false, VaultState::Unreachable);
    assert_eq!(result.status, "degraded");
    assert!(!result.unavailable);
    assert_eq!(result.reasons, vec!["vault: unreachable".to_string()]);
}

#[test]
fn a_vault_outside_the_build_is_not_a_finding() {
    let result = verdict(false, false, VaultState::NotConfigured);
    assert_eq!(result.status, "ok");
    assert!(result.reasons.is_empty());
}

#[test]
fn standby_serves_reads_and_is_ok() {
    assert_eq!(verdict(false, false, VaultState::Standby).status, "ok");
    assert_eq!(
        verdict(false, false, VaultState::PerformanceStandby).status,
        "ok"
    );
}

#[test]
fn postgres_failure_is_always_unavailable() {
    let result = verdict(true, false, VaultState::Ok);
    assert_eq!(result.status, "unavailable");
    assert!(result.unavailable);
    assert_eq!(result.reasons, vec!["postgres: probe failed".to_string()]);
}

#[test]
fn postgres_and_a_sealed_vault_report_both_reasons() {
    let result = verdict(true, true, VaultState::Sealed);
    assert!(result.unavailable);
    assert_eq!(
        result.reasons,
        vec!["postgres: probe failed".to_string(), "vault: sealed".to_string()]
    );
}

#[test]
fn a_secondary_dependency_failure_only_degrades() {
    let result = verdict(false, true, VaultState::Ok);
    assert_eq!(result.status, "degraded");
    assert!(!result.unavailable);
}
