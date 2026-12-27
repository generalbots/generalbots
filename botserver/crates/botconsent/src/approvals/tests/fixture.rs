//! Offline contract checks for the deterministic approvals fixture (#4723).

use super::super::fixtures::{
    fixture_id, FIXTURE_KEYS, FIXTURE_VERSION, SAMPLE_BRANCH_ID, SAMPLE_TENANT_ID,
};
use super::*;

const SAMPLE_USER: &str = "70000000-0000-0000-0000-000000000010";

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let first = fixture_id(SAMPLE_BRANCH_ID, "draft");
    assert_eq!(first, fixture_id(SAMPLE_BRANCH_ID, "draft"));
    let other_branch = Uuid::from_u128(42);
    assert_ne!(first, fixture_id(other_branch, "draft"));
    for (index, key) in FIXTURE_KEYS.iter().enumerate() {
        let id = fixture_id(SAMPLE_BRANCH_ID, key);
        assert!(!id.is_nil());
        for earlier in FIXTURE_KEYS.iter().take(index) {
            assert_ne!(id, fixture_id(SAMPLE_BRANCH_ID, earlier));
        }
    }
}

#[test]
fn fixture_seeds_every_lifecycle_stage_once() {
    let store = ApprovalStore::new();
    let tenant = SAMPLE_TENANT_ID.to_string();
    let branch = SAMPLE_BRANCH_ID.to_string();
    let first = store.seed_fixture(&tenant, &branch).expect("seed fixture");
    assert_eq!(first.fixture, FIXTURE_VERSION);
    assert_eq!(first.branch_id, SAMPLE_BRANCH_ID);
    assert_eq!(first.inserted, FIXTURE_KEYS.len());
    assert_eq!(first.skipped, 0);

    let second = store.seed_fixture(&tenant, &branch).expect("reseed fixture");
    assert_eq!(second.inserted, 0);
    assert_eq!(second.skipped, FIXTURE_KEYS.len());
    assert_eq!(first.record_ids, second.record_ids);

    let rows = store.list(&tenant).expect("list fixture");
    assert_eq!(rows.len(), FIXTURE_KEYS.len());
    for status in [
        ApprovalStatus::Draft,
        ApprovalStatus::InReview,
        ApprovalStatus::AwaitingSignature,
        ApprovalStatus::Signed,
        ApprovalStatus::Published,
        ApprovalStatus::Invalidated,
    ] {
        assert!(
            rows.iter().any(|row| row.status == status),
            "fixture covers {status:?}"
        );
    }
    for row in &rows {
        assert!(store.verify_trail(&tenant, row.id).expect("verify trail"));
    }
}

#[test]
fn sample_actor_can_review_sign_publish_and_read_series() {
    let store = ApprovalStore::new();
    let tenant = SAMPLE_TENANT_ID.to_string();
    store
        .seed_fixture(&tenant, &SAMPLE_BRANCH_ID.to_string())
        .expect("seed fixture");

    let in_review = fixture_id(SAMPLE_BRANCH_ID, "in-review");
    let decided = store
        .decide(
            &tenant,
            in_review,
            SAMPLE_USER,
            DecisionKind::Approve,
            "",
            "Looks good.",
            None,
        )
        .expect("sample reviewer approves");
    assert_eq!(decided.decisions.len(), 1);
    assert_eq!(decided.status, ApprovalStatus::InReview);

    let awaiting = fixture_id(SAMPLE_BRANCH_ID, "awaiting-signature");
    let signed = store
        .sign(&tenant, awaiting, SAMPLE_USER, "Signed electronically.")
        .expect("sample signer signs");
    assert_eq!(signed.status, ApprovalStatus::Signed);

    let publishable = fixture_id(SAMPLE_BRANCH_ID, "signed");
    let artifact = store.publish(&tenant, publishable).expect("publish");
    assert!(artifact.immutable);
    assert!(artifact.records_entry.starts_with("records://"));
    assert!(store
        .verify_trail(&tenant, publishable)
        .expect("verify published trail"));

    let published = fixture_id(SAMPLE_BRANCH_ID, "published");
    let error = store
        .update_content(&tenant, published, "edited after publish")
        .expect_err("published fixture is immutable");
    assert_eq!(error, "published approval is immutable");
    let revision = store
        .revision(&tenant, published, SAMPLE_USER)
        .expect("sample reviewer reads bound revision");
    assert!(revision.content.contains("Code of conduct charter"));
    assert_eq!(revision.content_hash, revision.version_hash);
}

#[test]
fn fixture_is_tenant_scoped_and_branch_ids_differ() {
    let store = ApprovalStore::new();
    let tenant_a = "tenant-a";
    let tenant_b = "tenant-b";
    let branch_a = Uuid::from_u128(100).to_string();
    let branch_b = Uuid::from_u128(101).to_string();
    let first = store.seed_fixture(tenant_a, &branch_a).expect("seed a");
    let other = store.seed_fixture(tenant_a, &branch_b).expect("seed b");
    assert_eq!(first.inserted, FIXTURE_KEYS.len());
    assert_eq!(other.inserted, FIXTURE_KEYS.len());
    assert_ne!(first.record_ids, other.record_ids);
    assert!(store.list(tenant_b).expect("list b").is_empty());
    assert_eq!(
        store.list(tenant_a).expect("list a").len(),
        FIXTURE_KEYS.len() * 2
    );
}
