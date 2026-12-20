use super::super::model::*;
use super::super::tests_support::*;
use chrono::Duration;
use uuid::Uuid;

#[test]
fn verification_mismatch_blocks_cutover_then_window_and_single_switch_are_enforced() {
    let mut job = make_job(source().seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let digest = job.manifest.sha256.clone();
    job.rehearse_restore(&digest, owner(), t0()).expect("rehearsal");
    let mut bad = checks(&job);
    bad.content_hashes.remove("drive:doc/1");
    bad.permissions_verified = false;
    bad.synthetic_bot_ok = false;
    let err = job.verify_final(bad, owner(), t0()).expect_err("verification");
    match err {
        MigrationRefusal::VerificationFailed { reasons } => {
            assert!(reasons.iter().any(|reason| reason.contains("drive:doc/1")));
            assert!(reasons.iter().any(|reason| reason.contains("permission")));
            assert!(reasons.iter().any(|reason| reason.contains("synthetic")));
        }
        other => panic!("unexpected refusal: {other:?}"),
    }
    assert_eq!(job.phase, MigrationPhase::Rehearsed);
    job.verify_final(checks(&job), owner(), t0()).expect("verify");
    job.freeze_source(owner(), t0()).expect("freeze");
    let late = t0() + Duration::hours(5);
    let err = job
        .switch_cutover(owner(), None, late)
        .expect_err("outside window");
    assert!(matches!(err, MigrationRefusal::WindowNotOpen { .. }));
    let revision = job.plan_revision().to_string();
    job.switch_cutover(owner(), Some(&revision), t0())
        .expect("switch");
    assert_eq!(job.active_writer, ActiveWriter::Destination);
    assert_eq!(job.phase, MigrationPhase::CutoverLive);
    assert!(job.retention.retained && job.retention.protected);
    assert!(job.retention.retain_until.expect("until") > t0());
    let second = job
        .switch_cutover(owner(), None, t0())
        .expect_err("single switch only");
    assert_eq!(second, MigrationRefusal::AlreadySwitched);
    assert!(!job.billing.source_active && job.billing.destination_active);
    assert_eq!(job.assert_billing_aligned(), Ok(()));
    assert_eq!(job.audit_export(t0()).events.len(), job.audit.len());
}

#[test]
fn routing_rollback_is_blocked_after_destination_writes() {
    let mut job = live_job();
    assert!(job.verify_routing_rollback(false, t0()).is_err());
    job.record_destination_write(
        DestinationWrite {
            object_key: "drive:new/1".to_string(),
            digest: "h-new".to_string(),
            bytes: 10,
            wrote_at: t0(),
            actor: "customer".to_string(),
        },
        owner(),
        t0(),
    )
    .expect("write detected");
    let err = job
        .rollback_before_writes(owner(), true, t0())
        .expect_err("writes block routing rollback");
    assert_eq!(err, MigrationRefusal::DestinationWritesDetected { count: 1 });
    assert_eq!(job.phase, MigrationPhase::CutoverLive);
}

#[test]
fn routing_rollback_before_writes_restores_source_and_billing() {
    let mut job = live_job();
    let assessment = job
        .rollback_before_writes(owner(), true, t0())
        .expect("routing rollback");
    assert!(assessment.routing_only);
    assert_eq!(job.phase, MigrationPhase::RolledBack);
    assert_eq!(job.active_writer, ActiveWriter::Source);
    assert!(job.billing.source_active && !job.billing.destination_active);
    assert!(job.retention.retained);
    let repeated = job
        .rollback_before_writes(owner(), true, t0())
        .expect("idempotent routing rollback");
    assert!(repeated.routing_only);
}

#[test]
fn two_sided_rollback_blocks_incomplete_ledgers_and_undisposed_conflicts() {
    let mut job = written_job();
    let revision = job.cutover_revision.clone().expect("cutover revision");
    job.approve(
        ApprovalKind::Rollback,
        owner(),
        "customer_owner",
        &revision,
        ApprovalDecision::Approved,
        "approved after review",
        t0(),
    )
    .expect("rollback approval");
    let incomplete = comparison(&job, false, Some(ConflictDisposition::KeepDestination));
    let err = job
        .rollback_after_writes(incomplete, owner(), t0())
        .expect_err("incomplete ledger blocks");
    assert_eq!(
        err,
        MigrationRefusal::LedgerIncomplete {
            side: "source".to_string(),
            owner: "source-operator".to_string()
        }
    );
    let stale = {
        let mut value = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
        value.observed_at = t0() - Duration::minutes(10);
        value
    };
    let err = job
        .rollback_after_writes(stale, owner(), t0())
        .expect_err("stale comparison blocks");
    assert!(matches!(err, MigrationRefusal::ComparisonStale { .. }));
    let undisposed = comparison(&job, true, None);
    let err = job
        .rollback_after_writes(undisposed, owner(), t0())
        .expect_err("conflict disposition required");
    assert_eq!(
        err,
        MigrationRefusal::ConflictUndisposed {
            keys: vec!["drive:destination-only".to_string()]
        }
    );
    let wrong_revision = {
        let mut value = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
        value.cutover_revision = "old".to_string();
        value
    };
    let err = job
        .rollback_after_writes(wrong_revision, owner(), t0())
        .expect_err("revision mismatch");
    assert!(matches!(err, MigrationRefusal::ComparisonRevisionMismatch { .. }));
    assert_eq!(job.phase, MigrationPhase::CutoverLive);
}

#[test]
fn data_rollback_preserves_destination_objects_and_requires_rollback_approval() {
    let mut job = written_job();
    let comparison = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
    let err = job
        .rollback_after_writes(comparison.clone(), owner(), t0())
        .expect_err("approval missing");
    assert_eq!(
        err,
        MigrationRefusal::ApprovalRequired {
            kind: ApprovalKind::Rollback
        }
    );
    let revision = job.cutover_revision.clone().expect("cutover revision");
    job.approve(
        ApprovalKind::Rollback,
        owner(),
        "customer_owner",
        &revision,
        ApprovalDecision::Approved,
        "keep destination-only object",
        t0(),
    )
    .expect("rollback approval");
    let assessment = job
        .rollback_after_writes(comparison, owner(), t0())
        .expect("data rollback");
    assert!(!assessment.routing_only);
    assert_eq!(
        assessment.preserved_destination_objects,
        vec!["drive:destination-only".to_string()]
    );
    assert_eq!(job.phase, MigrationPhase::RolledBack);
    assert_eq!(job.active_writer, ActiveWriter::Source);
    assert!(job.billing.source_active && !job.billing.destination_active);
    assert_eq!(job.destination_writes.len(), 1, "destination write ledger retained");
    assert!(job.retention.retained);
}

#[test]
fn acceptance_requires_customer_owner_and_decommission_waits_for_retention() {
    let mut job = live_job();
    let err = job
        .accept_cutover(Uuid::from_u128(999), "customer_owner", true, t0())
        .expect_err("wrong actor");
    assert_eq!(err, MigrationRefusal::Unauthorized);
    let err = job
        .accept_cutover(owner(), "customer_owner", false, t0())
        .expect_err("access not verified");
    assert!(matches!(err, MigrationRefusal::VerificationFailed { .. }));
    job.accept_cutover(owner(), "customer_owner", true, t0())
        .expect("acceptance");
    assert_eq!(job.phase, MigrationPhase::Accepted);

    let cutover_revision = job.cutover_revision.clone().expect("revision");
    job.approve(
        ApprovalKind::Decommission,
        owner(),
        "customer_owner",
        &cutover_revision,
        ApprovalDecision::Approved,
        "remove after retention",
        t0(),
    )
    .expect("decommission approval");
    let err = job
        .decommission_source(owner(), "customer_owner", true, t0())
        .expect_err("retention active");
    assert!(matches!(err, MigrationRefusal::RetentionActive { .. }));
    let after = t0() + Duration::days(31);
    job.decommission_source(owner(), "customer_owner", true, after)
        .expect("decommission after retention");
    assert_eq!(job.phase, MigrationPhase::Decommissioned);
    assert!(!job.retention.retained);
    assert!(!job.retention.protected);
}

#[test]
fn unapproved_decommission_and_missing_destination_writes_are_refused() {
    let mut job = live_job();
    job.accept_cutover(owner(), "customer_owner", true, t0())
        .expect("acceptance");
    let err = job
        .decommission_source(owner(), "customer_owner", true, t0())
        .expect_err("approval missing");
    assert_eq!(
        err,
        MigrationRefusal::ApprovalRequired {
            kind: ApprovalKind::Decommission
        }
    );
    let err = job
        .decommission_source(owner(), "customer_owner", false, t0())
        .expect_err("unauthorized");
    assert_eq!(err, MigrationRefusal::DecommissionNotAuthorized);
    let empty = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
    let err = job
        .rollback_after_writes(empty, owner(), t0())
        .expect_err("routing rollback should be used before writes");
    assert!(matches!(err, MigrationRefusal::InvalidState { .. }));
}
