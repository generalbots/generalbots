use super::engine::WorkspaceMigrationJob;
use super::inventory::*;
use super::model::*;
use super::planning::preflight;
use chrono::Duration;
use serde_json::json;
use uuid::Uuid;

use super::tests_support::*;

#[test]
fn manifest_digest_and_drift_ignore_generation_time() {
    let scope = source();
    let early = manifest_for(&scope, t0());
    let later = manifest_for(&scope, t0() + Duration::hours(2));
    assert_eq!(early.sha256, later.sha256);
    assert_eq!(detect_drift(&early, &later), Ok(()));

    let mut job = make_job(scope.seller_id);
    approve(&mut job, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    // The job also excludes a regenerable cache. Keep that exclusion intact
    // so generation time is the only difference being tested.
    let mut regenerated = job.manifest.clone();
    regenerated.generated_at = later.generated_at;
    job.revise_manifest(regenerated, owner(), later.generated_at)
        .expect("same content at a later timestamp is not drift");
    assert_eq!(job.phase, MigrationPhase::Approved);
}

#[test]
fn secret_scan_catches_camel_case_and_separators_but_allows_references() {
    assert_eq!(
        scan_for_secret(&json!({"clientSecret": "raw"})),
        Some("clientSecret".to_string())
    );
    assert_eq!(
        scan_for_secret(&json!({"api-key": "raw"})),
        Some("api-key".to_string())
    );
    assert_eq!(
        scan_for_secret(&json!({"nested": {"secretValue": "raw"}})),
        Some("secretValue".to_string())
    );
    assert_eq!(
        scan_for_secret(&json!({"accessToken": "raw"})),
        Some("accessToken".to_string())
    );
    assert_eq!(
        scan_for_secret(&json!({
            "secret_ref": "vault://store/path",
            "credential_refs": ["vault://store/a"],
            "token_id": "tok-123",
            "store_path": "vault://store",
            "owner_name": "ops"
        })),
        None
    );
    assert_eq!(scan_for_secret(&json!({"token": "   "})), None);
}

#[test]
fn manifest_rejects_duplicates_and_stale_or_leaked_seals() {
    let scope = source();
    let dest = destination(scope.seller_id);
    let mut duplicated = inventory(&scope);
    duplicated.push(duplicated[0].clone());
    let err = build_manifest(
        scope.clone(),
        dest.org_id,
        dest.branch_id,
        dest.workspace_id,
        duplicated,
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect_err("duplicate item key");
    assert_eq!(
        err,
        MigrationRefusal::Malformed {
            field: "duplicate item key".to_string()
        }
    );

    let mut leaking = inventory(&scope);
    leaking[0].metadata = json!({"clientSecret": "raw"});
    let err = build_manifest(
        scope.clone(),
        dest.org_id,
        dest.branch_id,
        dest.workspace_id,
        leaking,
        Vec::new(),
        Vec::new(),
        t0(),
    )
    .expect_err("camelCase secret");
    assert_eq!(
        err,
        MigrationRefusal::SecretInBundle {
            key: "clientSecret".to_string()
        }
    );

    let mut tampered = manifest_for(&scope, t0());
    tampered.sha256 = "not-the-seal".to_string();
    assert!(matches!(
        validate_manifest(&tampered),
        Err(MigrationRefusal::SnapshotDrift { .. })
    ));
    assert!(WorkspaceMigrationJob::plan(
        Uuid::from_u128(700),
        scope,
        dest,
        customer(),
        options(),
        Some(window()),
        tampered,
        t0(),
    )
    .is_err());
}

#[test]
fn revise_manifest_rejects_foreign_scope_and_leaks_without_mutating_job() {
    let mut job = make_job(source().seller_id);
    let original_sha = job.manifest.sha256.clone();

    let mut foreign_scope = source();
    foreign_scope.workspace_id = Uuid::from_u128(999);
    let foreign = manifest_for(&foreign_scope, t0());
    let err = job
        .revise_manifest(foreign, owner(), t0())
        .expect_err("foreign workspace manifest");
    assert!(matches!(err, MigrationRefusal::SnapshotDrift { .. }));
    assert_eq!(job.manifest.sha256, original_sha);
    assert_eq!(job.phase, MigrationPhase::Draft);

    let mut leaked = job.manifest.clone();
    leaked.items[0].metadata = json!({"secretValue": "raw"});
    seal_manifest(&mut leaked).expect("reseal");
    let err = job
        .revise_manifest(leaked, owner(), t0())
        .expect_err("leaked manifest");
    assert_eq!(
        err,
        MigrationRefusal::SecretInBundle {
            key: "secretValue".to_string()
        }
    );
    assert_eq!(job.manifest.sha256, original_sha);
    assert_eq!(job.phase, MigrationPhase::Draft);
}

#[test]
fn preflight_rejects_whitespace_region_and_compatibility_or_secret_store() {
    let scope = source();
    let manifest = manifest_for(&scope, t0());
    let mut dest = destination(scope.seller_id);
    dest.region = "   ".to_string();
    assert!(!preflight(&manifest, &customer(), &dest, &options()).ready);

    let mut dest = destination(scope.seller_id);
    dest.required_compatibility = "  ".to_string();
    assert!(!preflight(&manifest, &customer(), &dest, &options()).ready);

    let mut dest = destination(scope.seller_id);
    dest.secret_store_ref = "  ".to_string();
    assert!(!preflight(&manifest, &customer(), &dest, &options()).ready);
}

#[test]
fn approvals_require_exact_roles_actor_and_valid_phases() {
    let mut job = make_job(source().seller_id);
    let revision = job.plan_revision().to_string();
    let err = job
        .approve(
            ApprovalKind::CustomerOwner,
            owner(),
            "not_owner",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("substring role bypass");
    assert_eq!(err, MigrationRefusal::Unauthorized);
    let err = job
        .approve(
            ApprovalKind::CustomerOwner,
            owner(),
            "",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("empty role is never accepted");
    assert_eq!(err, MigrationRefusal::Unauthorized);
    let err = job
        .approve(
            ApprovalKind::CustomerOwner,
            Uuid::from_u128(999),
            "customer_owner",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("only the designated customer owner may approve");
    assert_eq!(err, MigrationRefusal::Unauthorized);

    let err = job
        .approve(
            ApprovalKind::Rollback,
            owner(),
            "customer_owner",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("rollback approval before cutover");
    assert!(matches!(err, MigrationRefusal::InvalidState { .. }));

    let mut transfer = make_job(Uuid::from_u128(77));
    approve(&mut transfer, owner(), "customer_owner", ApprovalKind::CustomerOwner);
    let revision = transfer.plan_revision().to_string();
    let err = transfer
        .approve(
            ApprovalKind::SellerTransfer,
            Uuid::from_u128(88),
            "customer_owner",
            &revision,
            ApprovalDecision::Approved,
            "",
            t0(),
        )
        .expect_err("seller transfer needs a seller/admin role");
    assert_eq!(err, MigrationRefusal::Unauthorized);
}


#[test]
fn typed_bindings_accept_references_but_never_raw_credentials() {
    let review = options();
    assert_eq!(super::planning::options_secret(&review), None);
    let mut value = serde_json::to_value(&review).expect("review");
    value["credential_bindings"][0]["secret"] = json!("raw");
    assert!(serde_json::from_value::<ReviewOptions>(value).is_err());
    assert_eq!(
        scan_for_secret(&json!({"credential_bindings": ["raw"]})),
        Some("credential_bindings".to_string())
    );
}
