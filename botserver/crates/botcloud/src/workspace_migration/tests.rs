use super::engine::WorkspaceMigrationJob;
use super::inventory::*;
use super::model::*;
use super::planning::preflight;
use chrono::Duration;
use serde_json::json;
use std::collections::BTreeMap;
use uuid::Uuid;

#[path = "tests_support.rs"]
mod support;
use support::*;

#[path = "tests_lifecycle.rs"]
mod lifecycle;

#[test]
fn dry_run_inventory_is_deterministic_and_shows_unsupported_before_approval() {
    let scope = source();
    let unsupported = vec![UnsupportedData {
        category: InventoryCategory::Integrations,
        key: "integration:legacy-sms".to_string(),
        reason: "provider has no private-cloud adapter".to_string(),
        owner: "customer_owner".to_string(),
    }];
    let manifest = build_manifest(
        scope.clone(),
        destination(source().seller_id).org_id,
        destination(source().seller_id).branch_id,
        destination(source().seller_id).workspace_id,
        inventory(&scope),
        Vec::new(),
        unsupported.clone(),
        t0(),
    )
    .expect("manifest");
    assert_eq!(manifest.schema_version, MANIFEST_SCHEMA_VERSION);
    assert_eq!(manifest.items.len(), 12);
    assert_eq!(manifest.counts.get("drive_objects"), Some(&1));
    assert_eq!(manifest.total_bytes, 2185);
    assert_eq!(manifest.sha256.len(), 64);
    assert_eq!(manifest.sha256, manifest_digest(&manifest));

    let mut job = WorkspaceMigrationJob::plan(
        Uuid::from_u128(101),
        scope,
        destination(source().seller_id),
        customer(),
        options(),
        Some(window()),
        manifest,
        t0(),
    )
    .expect("plan with unsupported data is reviewable");
    assert!(!job.review.preflight.ready);
    assert_eq!(job.review.unsupported_dependencies, unsupported);
    assert_eq!(job.review.recovery_objective.rto_secs, 1800);
    assert_eq!(job.review.operational_owner, "migration-ops");
    assert_eq!(job.review.retention_days, 30);
    assert_eq!(job.review.estimated_downtime_secs, 900);
    let revision = job.plan_revision().to_string();
    let err = job
        .approve(
            ApprovalKind::CustomerOwner,
            owner(),
            "customer_owner",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("unsupported item blocks approval");
    assert_eq!(err, MigrationRefusal::UnsupportedData { count: 1 });

    let allowed = WorkspaceMigrationJob::plan_from_inventory(
        Uuid::from_u128(102),
        source(),
        destination(source().seller_id),
        customer(),
        options(),
        Some(window()),
        inventory(&source()),
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect("plan");
    assert!(allowed.review.preflight.ready);
    assert!(allowed.review.accounting_stays_at_issuer);
    assert_eq!(allowed.review.historical_seller_id, source().seller_id);
}

#[test]
fn neighboring_tenant_items_and_secret_values_are_refused() {
    let scope = source();
    let dest = destination(scope.seller_id);
    let mut foreign = inventory(&scope);
    foreign[0].owner_org_id = Uuid::from_u128(999);
    let err = build_manifest(
        scope.clone(),
        dest.org_id,
        dest.branch_id,
        dest.workspace_id,
        foreign,
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect_err("neighbor refused");
    assert_eq!(
        err,
        MigrationRefusal::NeighborIncluded {
            item: "branch:main".to_string()
        }
    );

    let mut leaking = inventory(&scope);
    leaking[9].metadata = json!({"token": "raw-secret-value"});
    let err = build_manifest(
        scope,
        dest.org_id,
        dest.branch_id,
        dest.workspace_id,
        leaking,
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect_err("secret refused");
    assert_eq!(
        err,
        MigrationRefusal::SecretInBundle {
            key: "token".to_string()
        }
    );
}

#[test]
fn preflight_verifies_capacity_region_compatibility_and_ownership() {
    let scope = source();
    let manifest = build_manifest(
        scope.clone(),
        destination(scope.seller_id).org_id,
        destination(scope.seller_id).branch_id,
        destination(scope.seller_id).workspace_id,
        inventory(&scope),
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect("manifest");
    let mut dest = destination(scope.seller_id);
    dest.capacity_bytes = Some(10);
    let report = preflight(&manifest, &customer(), &dest, &options());
    assert!(!report.ready);
    assert!(report.checks.iter().any(|check| check.id == "capacity" && !check.is_ready()));

    let mut dest = destination(scope.seller_id);
    dest.region = "us-east".to_string();
    assert!(!preflight(&manifest, &customer(), &dest, &options()).ready);

    let mut dest = destination(scope.seller_id);
    dest.compatibility_version = "2025.01".to_string();
    assert!(!preflight(&manifest, &customer(), &dest, &options()).ready);

    let mut dest = destination(scope.seller_id);
    dest.ownership_verified = false;
    assert!(!preflight(&manifest, &customer(), &dest, &options()).ready);

    let mut bad_customer = customer();
    bad_customer.authorized = false;
    let err = WorkspaceMigrationJob::plan(
        Uuid::from_u128(103),
        scope,
        destination(source().seller_id),
        bad_customer,
        options(),
        Some(window()),
        manifest,
        t0(),
    )
    .expect_err("unauthorized");
    assert_eq!(err, MigrationRefusal::Unauthorized);
}

#[test]
fn seller_transfer_requires_separate_approval_and_stale_plan_changes_are_rejected() {
    let mut job = make_job(Uuid::from_u128(77));
    assert!(job.review.seller_transfer_required);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    assert_eq!(job.phase, MigrationPhase::Draft);
    let revision = job.plan_revision().to_string();
    let same_actor = job
        .approve(
            ApprovalKind::SellerTransfer,
            owner(),
            "seller",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("seller approval needs separate approver");
    assert!(matches!(same_actor, MigrationRefusal::InvalidState { .. }));
    approve(&mut job, Uuid::from_u128(88), "seller_admin", ApprovalKind::SellerTransfer);
    assert_eq!(job.phase, MigrationPhase::Approved);

    let mut changed_inventory = inventory(&source());
    changed_inventory[5].digest = "h-drive-2".to_string();
    let changed = build_manifest(
        source(),
        destination(Uuid::from_u128(77)).org_id,
        destination(Uuid::from_u128(77)).branch_id,
        destination(Uuid::from_u128(77)).workspace_id,
        changed_inventory,
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect("changed manifest");
    let previous_revision = job.plan_revision().to_string();
    let err = job.revise_manifest(changed, owner(), t0()).expect_err("drift");
    assert_eq!(
        err,
        MigrationRefusal::PlanChanged {
            previous: previous_revision,
            current: job.plan_revision().to_string()
        }
    );
    assert_eq!(job.phase, MigrationPhase::Draft);
    let digest = job.manifest.sha256.clone();
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let err = job
        .rehearse_restore(&digest, owner(), t0())
        .expect_err("old approval is stale after manifest change");
    assert!(matches!(err, MigrationRefusal::StaleApproval { .. }));
    assert_eq!(job.active_writer, ActiveWriter::Source);
}

#[test]
fn failed_rehearsal_keeps_source_live_and_retry_restores_job() {
    let mut job = make_job(source().seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let digest = job.manifest.sha256.clone();
    let err = job
        .rehearse_restore("wrong-digest", owner(), t0())
        .expect_err("restore mismatch");
    assert_eq!(
        err,
        MigrationRefusal::SnapshotDrift {
            expected: digest.clone(),
            actual: "wrong-digest".to_string()
        }
    );
    assert_eq!(job.phase, MigrationPhase::RehearsalFailed);
    assert_eq!(job.active_writer, ActiveWriter::Source);
    assert!(job.billing.source_active && !job.billing.destination_active);
    assert!(job.cutover_revision.is_none());
    job.rehearse_restore(&digest, owner(), t0()).expect("retry succeeds");
    assert_eq!(job.phase, MigrationPhase::Rehearsed);
    let checkpoint = job
        .checkpoints
        .get(MigrationStep::RestoreRehearsal.as_str())
        .expect("checkpoint");
    assert_eq!(checkpoint.status, StepStatus::Completed);
    assert!(checkpoint.attempts >= 2);
}

#[test]
fn copy_steps_are_idempotent_and_pause_resume_does_not_duplicate_work() {
    let mut job = make_job(source().seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let digest = job.manifest.sha256.clone();
    job.rehearse_restore(&digest, owner(), t0()).expect("rehearsal");
    let empty = BTreeMap::new();
    let first = job
        .apply_copy_step(MigrationStep::CopySnapshot, &empty, owner(), t0())
        .expect("copy");
    assert_eq!(first.items_to_copy.len(), 12);

    job.pause(owner(), t0()).expect("pause");
    let paused = job
        .apply_copy_step(MigrationStep::CopyDelta, &empty, owner(), t0())
        .expect_err("paused refuses work");
    assert_eq!(paused, MigrationRefusal::Paused);
    job.resume(owner(), t0()).expect("resume");

    let after: BTreeMap<String, String> = job
        .manifest
        .items
        .iter()
        .map(|item| (item.key.clone(), item.digest.clone()))
        .collect();
    let delta = copy_delta(&job.manifest, &after);
    assert!(delta.items_to_copy.is_empty());
    assert_eq!(delta.already_present, 12);
    let repeated = job
        .apply_copy_step(MigrationStep::CopySnapshot, &after, owner(), t0())
        .expect("repeat is a no-op");
    assert!(repeated.items_to_copy.is_empty());
    assert_eq!(
        job.checkpoints
            .get(MigrationStep::CopySnapshot.as_str())
            .expect("checkpoint")
            .attempts,
        1
    );
    let changed = job
        .start_step(MigrationStep::CopySnapshot, "other-input", t0())
        .expect_err("input change refused");
    assert_eq!(
        changed,
        MigrationRefusal::StepInputChanged {
            step: MigrationStep::CopySnapshot
        }
    );
}

#[test]
fn window_change_invalidates_previous_approval_and_billing_overlap_is_explicit() {
    let mut job = make_job(source().seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    assert_eq!(job.phase, MigrationPhase::Approved);
    let old_revision = job.plan_revision().to_string();
    let mut moved = window();
    moved.starts_at = t0() + Duration::hours(1);
    moved.ends_at = t0() + Duration::hours(3);
    job.set_window(moved, owner(), t0()).expect("window");
    assert_ne!(job.plan_revision(), old_revision);
    assert_eq!(job.phase, MigrationPhase::Draft);
    let digest = job.manifest.sha256.clone();
    job.set_backup(backup(&job), owner(), t0()).expect("backup");
    let err = job
        .rehearse_restore(&digest, owner(), t0())
        .expect_err("old approval stale");
    assert!(matches!(err, MigrationRefusal::StaleApproval { .. }));

    job.billing.source_active = true;
    job.billing.destination_active = true;
    job.billing.overlap_agreement = None;
    assert_eq!(
        job.assert_billing_aligned(),
        Err(MigrationRefusal::DoubleBillingWithoutAgreement)
    );
    job.approve_billing_overlap(Uuid::from_u128(444)).expect("overlap");
    assert_eq!(job.assert_billing_aligned(), Ok(()));
}
