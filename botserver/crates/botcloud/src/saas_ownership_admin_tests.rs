use super::*;
use crate::saas_reconciliation::{
    plan_reconciliation, BranchLink, LegacyCommercialRow, ProviderAccountRef, RecordKind,
};

#[test]
fn feature_switch_enable_requires_clear_gate_and_rollback_is_auditable() {
    let enabled = feature_switch_transition(false, true, 1, 1, true, "rehearsal clean")
        .expect("clean enable");
    assert!(enabled.enabled);
    assert_eq!(enabled.revision, 2);
    assert!(!enabled.stopped_new_seller_writes);

    let blocked = feature_switch_transition(false, true, 1, 1, false, "review pending")
        .expect_err("open quarantine blocks enable");
    assert_eq!(blocked.code, CommercialRefusalCode::AmbiguousOwnership);

    let stale = feature_switch_transition(false, true, 1, 2, true, "rehearsal clean")
        .expect_err("stale revision refused");
    assert_eq!(stale.code, CommercialRefusalCode::StaleRevision);

    let missing_reason = feature_switch_transition(false, true, 1, 1, true, "  ")
        .expect_err("reason required");
    assert_eq!(missing_reason.code, CommercialRefusalCode::InvalidInput);

    let rollback = feature_switch_transition(true, false, 2, 2, false, "stop new sales")
        .expect("rollback allowed even with quarantine");
    assert!(!rollback.enabled);
    assert!(rollback.stopped_new_seller_writes);
    assert_eq!(rollback.revision, 3);
}

#[test]
fn redacted_report_omits_source_ids_and_names() {
    let installation = Uuid::from_u128(1);
    let source_id = Uuid::from_u128(0xabc_def);
    let rows = vec![LegacyCommercialRow {
        source_table: "billing_invoices".to_string(),
        source_id,
        kind: RecordKind::Invoice,
        org_id: Some(Uuid::from_u128(100)),
        branch_id: None,
        candidate_branch_ids: vec![],
        legal_issuer_org_id: Some(Uuid::from_u128(100)),
        historic_owner_org_id: Some(Uuid::from_u128(100)),
        amount_minor: 0,
        currency: "usd".to_string(),
    }];
    let branches = vec![BranchLink {
        branch_id: Uuid::from_u128(10),
        org_id: Uuid::from_u128(100),
        active: true,
    }];
    let accounts: Vec<ProviderAccountRef> = Vec::new();
    let report = plan_reconciliation(installation, &rows, &[], &branches, &accounts, None, None);
    let redacted = redacted_report(&report);
    let text = redacted.to_string();
    assert!(!text.contains(&source_id.to_string()), "source id must be redacted");
    assert!(!text.contains("billing_invoices"), "raw source table must be redacted");
    assert!(!text.contains("assignments"));
    assert!(text.contains("quarantined_reasons"));
    assert_eq!(redacted["counts"]["quarantined_rows"].as_u64(), Some(1));
}

#[test]
fn admin_store_persists_switch_and_review_without_deleting_mappings() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/saas_ownership_admin.rs"
    ))
    .unwrap_or_default();
    for token in [
        "UPDATE saas_installations SET multi_seller_enabled",
        "FROM saas_reconciliation_quarantine",
        "UPDATE saas_reconciliation_quarantine SET status",
        "INSERT INTO saas_legacy_owner_mappings",
    ] {
        assert!(source.contains(token), "admin store missing {token}");
    }
    assert!(!source.contains("DELETE FROM saas_legacy_owner_mappings"));
    assert!(!source.contains("DELETE FROM saas_commercial_record_links"));
}
