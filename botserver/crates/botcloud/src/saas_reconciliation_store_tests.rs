use super::*;
use crate::saas_reconciliation::{
    can_enable_multi_seller_counts, next_reconciliation_batch, plan_reconciliation,
};

#[test]
fn upsert_link_sql_preserves_legal_issuer_and_historic_owner() {
    assert!(UPSERT_RECORD_LINK_SQL.contains("ON CONFLICT (record_type, record_id)"));
    assert!(UPSERT_RECORD_LINK_SQL
        .contains("legal_issuer_org_id = COALESCE(saas_commercial_record_links.legal_issuer_org_id, EXCLUDED.legal_issuer_org_id)"));
    assert!(UPSERT_RECORD_LINK_SQL
        .contains("historic_owner_org_id = COALESCE(saas_commercial_record_links.historic_owner_org_id, EXCLUDED.historic_owner_org_id)"));
    assert!(UPSERT_QUARANTINE_SQL.contains("ON CONFLICT (run_id, source_table, source_id)"));
    assert!(UPSERT_QUARANTINE_SQL.contains("status = 'open'"));
}

#[test]
fn sales_gate_blocks_when_anything_is_quarantined_or_unassigned() {
    assert!(can_enable_multi_seller_counts(4, 4, 0).is_ok());
    let err = can_enable_multi_seller_counts(4, 3, 1).expect_err("quarantine blocks sales");
    assert_eq!(err.code, CommercialRefusalCode::AmbiguousOwnership);
    let err = can_enable_multi_seller_counts(0, 0, 0);
    assert!(err.is_ok());
    let err = can_enable_multi_seller_counts(4, 2, 0).expect_err("missing assignment blocks sales");
    assert_eq!(err.code, CommercialRefusalCode::UnresolvedRelationship);
}

#[test]
fn runner_has_persisted_checkpoint_and_quarantine_writers() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/saas_reconciliation_store.rs"
    ))
    .unwrap_or_default();
    for token in [
        "INSERT INTO saas_reconciliation_runs",
        "UPDATE saas_reconciliation_runs SET status",
        "saas_legacy_owner_mappings",
        "INSERT INTO saas_commercial_record_links",
        "saas_reconciliation_quarantine",
    ] {
        assert!(source.contains(token), "store source missing {token}");
    }
}

#[test]
fn legacy_rows_are_scoped_before_planning_and_contacts_can_supply_a_branch() {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/saas_reconciliation_store.rs"
    ))
    .unwrap_or_default();
    for token in [
        "WITH scoped_orgs AS",
        "FROM saas_providers WHERE installation_id = $1",
        "FROM saas_customer_accounts WHERE installation_id = $1",
        "FROM saas_customer_service_bindings WHERE installation_id = $1",
        "WHERE org_id IN (SELECT org_id FROM scoped_orgs)",
        "branch_id IN (SELECT branch_id FROM scoped_branches)",
        "candidate_branch_ids.len() == 1",
    ] {
        assert!(source.contains(token), "reconciliation store missing {token}");
    }
    assert!(!source.contains("let _ = installation_id"));
}

#[test]
fn rehearsal_reconciles_twice_and_resumes_an_interrupted_batch() {
    let installation = Uuid::from_u128(1);
    let branch = Uuid::from_u128(10);
    let org = Uuid::from_u128(100);
    let provider = Uuid::from_u128(500);
    let account = Uuid::from_u128(5000);
    let branches = vec![BranchLink {
        branch_id: branch,
        org_id: org,
        active: true,
    }];
    let accounts = vec![ProviderAccountRef {
        installation_id: installation,
        provider_id: provider,
        customer_account_id: account,
        customer_org_id: org,
        customer_branch_id: branch,
        active: true,
    }];
    let make = |id: u128, kind: RecordKind, amount: i64, branch_id: Option<Uuid>, candidates: Vec<Uuid>| {
        LegacyCommercialRow {
            source_table: format!("legacy_{}", kind.as_str()),
            source_id: Uuid::from_u128(id),
            kind,
            org_id: Some(org),
            branch_id,
            candidate_branch_ids: candidates,
            legal_issuer_org_id: Some(org),
            historic_owner_org_id: Some(org),
            amount_minor: amount,
            currency: "USD".to_string(),
        }
    };
    let rows = vec![
        make(1, RecordKind::Invoice, 0, Some(branch), vec![branch]),
        make(2, RecordKind::Invoice, 2500, None, vec![]),
        make(3, RecordKind::Quote, 1000, Some(branch), vec![branch, Uuid::from_u128(11)]),
        make(4, RecordKind::Subscription, 5000, Some(branch), vec![branch]),
    ];
    let first = plan_reconciliation(installation, &rows, &[], &branches, &accounts, None, None);
    let second = plan_reconciliation(installation, &rows, &[], &branches, &accounts, None, None);
    assert_eq!(first, second, "running reconciliation twice is idempotent");
    assert_eq!(first.counts.assigned_rows, 2);
    assert_eq!(first.counts.quarantined_rows, 2);
    assert_eq!(first.assigned_totals_by_currency["USD"].count, 2);
    assert_eq!(first.assigned_totals_by_currency["USD"].amount_minor, 5000);
    assert!(first
        .quarantine
        .iter()
        .any(|q| q.reason == crate::saas_reconciliation::QuarantineReason::MissingBranch));
    assert!(first
        .quarantine
        .iter()
        .any(|q| q.reason == crate::saas_reconciliation::QuarantineReason::AmbiguousContact));
    assert_eq!(
        can_enable_multi_seller_counts(first.counts.total_rows, first.assignments.len(), first.quarantine.len())
            .expect_err("quarantine keeps new sales disabled")
            .code,
        CommercialRefusalCode::AmbiguousOwnership
    );

    let batch1 = next_reconciliation_batch(installation, rows.clone(), None, 2);
    assert_eq!(batch1.rows.len(), 2);
    let cursor = batch1.next_cursor.clone().expect("checkpoint cursor");
    let batch2 = next_reconciliation_batch(installation, rows, Some(&cursor), 2);
    let resumed_rows: Vec<LegacyCommercialRow> = batch1
        .rows
        .iter()
        .chain(batch2.rows.iter())
        .cloned()
        .collect();
    let resumed = plan_reconciliation(
        installation,
        &resumed_rows,
        &[],
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(resumed.assignments, first.assignments);
    assert_eq!(resumed.quarantine, first.quarantine);
    assert_eq!(resumed.counts, first.counts);
}
