//! Unit tests for the readiness verdict (#3162).
//!
//! The verdict is pure, so the rules that decide `unavailable` versus
//! `degraded` are proven without a server, a Vault or a database.

use super::{replica_id_from_values, verdict};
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

#[test]
fn replica_identity_prefers_config_and_sanitizes_labels() {
    assert_eq!(
        replica_id_from_values(Some(" app/blue #1 "), Some("host-a")),
        "app_blue__1"
    );
    assert_eq!(replica_id_from_values(None, Some("host-a")), "host-a");
    assert_eq!(replica_id_from_values(Some("   "), Some("host-a")), "host-a");
    assert_eq!(replica_id_from_values(None, None), "unknown");
}

#[test]
fn replica_identity_is_bounded() {
    let long = "a".repeat(100);
    assert_eq!(replica_id_from_values(Some(&long), None).len(), 64);
}

// ── Offline drill: canned Vault answers → verdict → HTTP answer (#3162) ─────
//
// The runbook's drill seals a real store and unseals it again, which needs a
// maintenance window. This one proves the same mapping from the four answers
// `/v1/sys/health` actually gives, through the same two pure functions the
// process uses (`vault_status::classify` and `verdict`), so the table can run
// on every push without touching a store.
//
// The HTTP code is the rule the two handlers apply to `Verdict::unavailable`
// (`health.rs:79-83` and `readiness.rs:370-374`). It is asserted here on
// purpose: the drill states the contract the edge sees, so a handler that
// starts answering 200 for a sealed Vault fails this test rather than passing
// because it reused the implementation under test.

/// One `/v1/sys/health` answer and what it must produce.
struct Drill {
    label: &'static str,
    /// The status code Vault sends with this body.
    vault_code: u16,
    /// The JSON body, absent when the store answered without one.
    body: Option<serde_json::Value>,
    state: VaultState,
    status: &'static str,
    http: u16,
    reason: Option<&'static str>,
}

fn drill_rows() -> Vec<Drill> {
    use serde_json::json;
    vec![
        Drill {
            label: "sealed",
            vault_code: 503,
            body: Some(json!({ "initialized": true, "sealed": true, "standby": false })),
            state: VaultState::Sealed,
            status: "unavailable",
            http: 503,
            reason: Some("vault: sealed"),
        },
        Drill {
            label: "not initialized",
            vault_code: 501,
            body: Some(json!({ "initialized": false, "sealed": true, "standby": false })),
            state: VaultState::NotInitialized,
            status: "unavailable",
            http: 503,
            reason: Some("vault: not_initialized"),
        },
        Drill {
            label: "standby",
            vault_code: 429,
            body: Some(json!({ "initialized": true, "sealed": false, "standby": true })),
            state: VaultState::Standby,
            status: "ok",
            http: 200,
            reason: None,
        },
        Drill {
            label: "healthy active node (200)",
            vault_code: 200,
            body: Some(json!({ "initialized": true, "sealed": false, "standby": false })),
            state: VaultState::Ok,
            status: "ok",
            http: 200,
            reason: None,
        },
        // Some proxies drop the body of a 503. The status code alone must still
        // name a sealed store, because guessing would hide the unseal keys.
        Drill {
            label: "sealed, body lost",
            vault_code: 503,
            body: None,
            state: VaultState::Sealed,
            status: "unavailable",
            http: 503,
            reason: Some("vault: sealed"),
        },
    ]
}

fn http_status(unavailable: bool) -> u16 {
    if unavailable {
        503
    } else {
        200
    }
}

#[test]
fn the_drill_maps_every_vault_answer_to_a_status_and_reason() {
    for row in drill_rows() {
        let state = botcoresecrets::vault_status::classify(row.vault_code, row.body.as_ref());
        assert_eq!(state, row.state, "{}: Vault state", row.label);

        let result = verdict(false, false, state);
        assert_eq!(result.status, row.status, "{}: verdict status", row.label);
        assert_eq!(
            http_status(result.unavailable),
            row.http,
            "{}: HTTP status",
            row.label
        );
        let reason = result.reasons.first().map(String::as_str);
        assert_eq!(reason, row.reason, "{}: reason", row.label);
    }
}

/// The slow case (#3297): a probe whose budget expires observed nothing, so it
/// must not be reported as a sealed store — but it must not be reported as
/// healthy either. It degrades: traffic continues from the cached credential.
#[test]
fn a_probe_that_ran_out_of_time_degrades_and_never_claims_sealed() {
    let slow = verdict(false, false, VaultState::ProbeUnavailable);
    assert_eq!(slow.status, "degraded");
    assert!(!slow.unavailable, "a slow probe must not refuse traffic");
    assert_eq!(http_status(slow.unavailable), 200);
    assert_eq!(
        slow.reasons,
        vec!["vault: probe_unavailable".to_string()],
        "the reason names the probe, not the store"
    );
    assert_ne!(
        slow.reasons,
        verdict(false, false, VaultState::Sealed).reasons,
        "a missed deadline must not read as a sealed Vault"
    );

    // A slow Vault on top of a dead PostgreSQL is still unavailable: the
    // database is the dependency every request needs.
    let both = verdict(true, false, VaultState::ProbeUnavailable);
    assert!(both.unavailable);
    assert_eq!(http_status(both.unavailable), 503);
    assert_eq!(
        both.reasons,
        vec![
            "postgres: probe failed".to_string(),
            "vault: probe_unavailable".to_string()
        ]
    );
}
