use super::inventory::{build_manifest, verify_destination_items};
use super::model::*;
use chrono::Duration;
use std::collections::BTreeMap;

#[path = "tests_support.rs"]
mod support;
use support::*;

#[test]
fn completed_checkpoint_cannot_be_failed_and_empty_digests_are_refused() {
    let mut job = make_job(source().seller_id);
    let digest = job.manifest.sha256.clone();
    let err = job
        .complete_step(
            MigrationStep::Backup,
            &digest,
            "result",
            1,
            None,
            t0(),
        )
        .expect_err("step not started");
    assert!(matches!(err, MigrationRefusal::InvalidState { .. }));
    job.start_step(MigrationStep::Backup, &digest, t0()).expect("start");
    let err = job
        .complete_step(MigrationStep::Backup, &digest, " ", 1, None, t0())
        .expect_err("empty result digest");
    assert!(matches!(err, MigrationRefusal::Malformed { .. }));
    job.complete_step(MigrationStep::Backup, &digest, "result", 1, None, t0())
        .expect("complete");
    let err = job
        .fail_step(MigrationStep::Backup, &digest, "late failure", t0())
        .expect_err("completed step cannot regress");
    assert!(matches!(err, MigrationRefusal::InvalidState { .. }));
    let checkpoint = job
        .checkpoints
        .get(MigrationStep::Backup.as_str())
        .expect("checkpoint");
    assert_eq!(checkpoint.status, StepStatus::Completed);
    assert_eq!(checkpoint.result_digest.as_deref(), Some("result"));
}

#[test]
fn failed_reverification_downgrades_ready_for_cutover() {
    let mut job = verified_job();
    assert_eq!(job.phase, MigrationPhase::ReadyForCutover);
    let mut bad = checks(&job);
    bad.dns_ready = false;
    let err = job
        .verify_final(bad, owner(), t0())
        .expect_err("verification failure");
    assert!(matches!(err, MigrationRefusal::VerificationFailed { .. }));
    assert_eq!(job.phase, MigrationPhase::Rehearsed);
    assert!(job.verification.is_none());
    let err = job
        .freeze_source(owner(), t0())
        .expect_err("cannot freeze after failed verification");
    assert!(matches!(err, MigrationRefusal::InvalidState { .. }));
}

#[test]
fn cutover_rejects_tampered_verification_and_writes_after_decommission() {
    let mut job = verified_job();
    job.freeze_source(owner(), t0()).expect("freeze");
    job.verification
        .as_mut()
        .expect("verification")
        .manifest_sha256 = "tampered".to_string();
    let err = job
        .switch_cutover(owner(), None, t0())
        .expect_err("verification manifest mismatch");
    assert!(matches!(err, MigrationRefusal::VerificationFailed { .. }));
    assert_eq!(job.phase, MigrationPhase::ReadyForCutover);
    assert_eq!(job.active_writer, ActiveWriter::SourceFrozen);

    let mut job = live_job();
    job.accept_cutover(owner(), "customer_owner", true, t0())
        .expect("accept");
    let revision = job.cutover_revision.clone().expect("cutover revision");
    job.approve(
        ApprovalKind::Decommission,
        owner(),
        "customer_owner",
        &revision,
        ApprovalDecision::Approved,
        "",
        t0(),
    )
    .expect("decommission approval");
    job.decommission_source(owner(), "customer_owner", true, t0() + Duration::days(31))
        .expect("decommission");
    let err = job
        .record_destination_write(
            DestinationWrite {
                object_key: "drive:late".to_string(),
                digest: "h-late".to_string(),
                bytes: 1,
                wrote_at: t0() + Duration::days(31),
                actor: "owner".to_string(),
            },
            owner(),
            t0() + Duration::days(31),
        )
        .expect_err("decommissioned job cannot receive writes");
    assert_eq!(err, MigrationRefusal::NotSwitched);
}

#[test]
fn pause_blocks_mutation_actions_and_acceptance() {
    let mut job = verified_job();
    job.pause(owner(), t0()).expect("pause");
    let err = job
        .set_window(
            MigrationWindow {
                starts_at: t0() - Duration::hours(1),
                ends_at: t0() + Duration::hours(3),
                timezone: "America/Sao_Paulo".to_string(),
                operational_owner: "migration-ops".to_string(),
            },
            owner(),
            t0(),
        )
        .expect_err("paused window change");
    assert_eq!(err, MigrationRefusal::Paused);
    let err = job
        .revise_manifest(manifest_for(&source(), t0()), owner(), t0())
        .expect_err("paused revise");
    assert_eq!(err, MigrationRefusal::Paused);
    job.resume(owner(), t0()).expect("resume");

    let mut live = live_job();
    live.pause(owner(), t0()).expect("pause live");
    let err = live
        .accept_cutover(owner(), "customer_owner", true, t0())
        .expect_err("paused acceptance");
    assert_eq!(err, MigrationRefusal::Paused);
    let err = live
        .rollback_before_writes(owner(), true, t0())
        .expect_err("paused rollback");
    assert_eq!(err, MigrationRefusal::Paused);
}

#[test]
fn rollback_validation_checks_ledger_shape_actual_conflicts_and_pause() {
    let mut job = written_job();
    let mut bad = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
    bad.source.expected_records = 999;
    let err = job
        .rollback_after_writes(bad, owner(), t0())
        .expect_err("expected_records mismatch");
    assert!(matches!(
        err,
        MigrationRefusal::LedgerIncomplete { side, .. } if side == "source"
    ));
    let mut bad = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
    bad.destination.side = "source".to_string();
    let err = job
        .rollback_after_writes(bad, owner(), t0())
        .expect_err("wrong ledger side");
    assert!(matches!(
        err,
        MigrationRefusal::LedgerIncomplete { side, .. } if side == "destination"
    ));
    let mut missing = comparison(&job, true, Some(ConflictDisposition::KeepDestination));
    missing.conflicts.clear();
    let err = job
        .rollback_after_writes(missing, owner(), t0())
        .expect_err("actual diff must be listed");
    assert_eq!(
        err,
        MigrationRefusal::ConflictUndisposed {
            keys: vec!["drive:destination-only".to_string()]
        }
    );

    let empty = live_job();
    let err = empty
        .assess_data_rollback(
            &comparison(&written_job(), true, Some(ConflictDisposition::KeepDestination)),
            t0(),
        )
        .expect_err("no writes requires routing rollback");
    assert!(matches!(err, MigrationRefusal::InvalidState { .. }));

    let revision = job.cutover_revision.clone().expect("cutover revision");
    job.approve(
        ApprovalKind::Rollback,
        owner(),
        "customer_owner",
        &revision,
        ApprovalDecision::Approved,
        "",
        t0(),
    )
    .expect("rollback approval");
    job.pause(owner(), t0()).expect("pause");
    let err = job
        .rollback_after_writes(
            comparison(&job, true, Some(ConflictDisposition::KeepDestination)),
            owner(),
            t0(),
        )
        .expect_err("paused rollback");
    assert_eq!(err, MigrationRefusal::Paused);
    assert_eq!(job.phase, MigrationPhase::CutoverLive);
}

#[test]
fn acceptance_and_decommission_use_exact_roles() {
    let mut job = live_job();
    let err = job
        .accept_cutover(owner(), "not_owner", true, t0())
        .expect_err("substring owner role");
    assert_eq!(err, MigrationRefusal::Unauthorized);
    job.accept_cutover(owner(), "customer_owner", true, t0())
        .expect("accept");
    let revision = job.cutover_revision.clone().expect("cutover revision");
    job.approve(
        ApprovalKind::Decommission,
        owner(),
        "customer_owner",
        &revision,
        ApprovalDecision::Approved,
        "",
        t0(),
    )
    .expect("decommission approval");
    let after = t0() + Duration::days(31);
    let err = job
        .decommission_source(owner(), "not_admin", true, after)
        .expect_err("substring admin role");
    assert_eq!(err, MigrationRefusal::DecommissionNotAuthorized);
    let err = job
        .decommission_source(owner(), "customer_owner", false, after)
        .expect_err("explicit authorization required");
    assert_eq!(err, MigrationRefusal::DecommissionNotAuthorized);
    job.decommission_source(owner(), "customer_owner", true, after)
        .expect("decommission");
    assert_eq!(job.phase, MigrationPhase::Decommissioned);
}

#[test]
fn manifest_revision_invalidates_stale_backup_checkpoints_and_snapshots() {
    let mut job = rehearsed_job();
    let empty = BTreeMap::new();
    job.apply_copy_step(MigrationStep::CopySnapshot, &empty, owner(), t0())
        .expect("copy snapshot");
    assert!(!job.checkpoints.is_empty());
    assert!(!job.snapshots.is_empty());

    let mut changed_items = inventory(&source());
    changed_items[5].digest = "h-drive-2".to_string();
    let dest = destination(source().seller_id);
    let changed = build_manifest(
        source(),
        dest.org_id,
        dest.branch_id,
        dest.workspace_id,
        changed_items,
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect("changed manifest");
    let err = job
        .revise_manifest(changed, owner(), t0())
        .expect_err("plan changed");
    assert!(matches!(err, MigrationRefusal::PlanChanged { .. }));
    assert_eq!(job.phase, MigrationPhase::Draft);
    assert!(job.backup.is_none());
    assert!(job.checkpoints.is_empty());
    assert!(job.snapshots.is_empty());
    assert_eq!(job.active_writer, ActiveWriter::Source);

    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    job.set_backup(backup(&job), owner(), t0()).expect("new backup");
    let digest = job.manifest.sha256.clone();
    job.rehearse_restore(&digest, owner(), t0())
        .expect("new rehearsal");
}

#[test]
fn destination_verification_reports_extra_objects() {
    let scope = source();
    let manifest = manifest_for(&scope, t0());
    let mut hashes: BTreeMap<String, String> = manifest
        .items
        .iter()
        .map(|item| (item.key.clone(), item.digest.clone()))
        .collect();
    hashes.insert("drive:unexpected".to_string(), "h-extra".to_string());
    let err = verify_destination_items(&manifest, &hashes).expect_err("extra object");
    match err {
        MigrationRefusal::VerificationFailed { reasons } => {
            assert!(reasons.iter().any(|reason| reason.contains("drive:unexpected")));
        }
        other => panic!("unexpected refusal: {other:?}"),
    }
}
