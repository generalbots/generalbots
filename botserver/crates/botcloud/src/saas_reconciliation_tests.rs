use super::*;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn row(
    kind: RecordKind,
    id: u128,
    org: u128,
    branch: u128,
    amount_minor: i64,
    currency: &str,
) -> LegacyCommercialRow {
    LegacyCommercialRow {
        source_table: format!("legacy_{}", kind.as_str()),
        source_id: uuid(id),
        kind,
        org_id: Some(uuid(org)),
        branch_id: Some(uuid(branch)),
        candidate_branch_ids: vec![uuid(branch)],
        legal_issuer_org_id: Some(uuid(org)),
        historic_owner_org_id: Some(uuid(org)),
        amount_minor,
        currency: currency.to_string(),
    }
}

fn mapping(
    installation: Uuid,
    source: &LegacyCommercialRow,
    provider: u128,
    account: u128,
) -> LegacyOwnerMapping {
    LegacyOwnerMapping {
        installation_id: installation,
        source_table: source.source_table.clone(),
        source_id: source.source_id,
        approved_provider_id: uuid(provider),
        approved_customer_account_id: uuid(account),
        approved_by: uuid(999),
        reason: "reviewed legacy contract".to_string(),
        confidence: MappingConfidence::Verified,
        status: "approved".to_string(),
    }
}

fn fixture() -> (
    Uuid,
    Vec<BranchLink>,
    Vec<ProviderAccountRef>,
    Vec<LegacyCommercialRow>,
) {
    let installation = uuid(1);
    let branches = vec![
        BranchLink { branch_id: uuid(10), org_id: uuid(100), active: true },
        BranchLink { branch_id: uuid(20), org_id: uuid(200), active: true },
    ];
    let accounts = vec![
        ProviderAccountRef {
            installation_id: installation,
            provider_id: uuid(500),
            customer_account_id: uuid(5000),
            customer_org_id: uuid(100),
            customer_branch_id: uuid(10),
            active: true,
        },
        ProviderAccountRef {
            installation_id: installation,
            provider_id: uuid(600),
            customer_account_id: uuid(6000),
            customer_org_id: uuid(200),
            customer_branch_id: uuid(20),
            active: true,
        },
    ];
    let rows = vec![
        row(RecordKind::Subscription, 1000, 100, 10, 5000, "usd"),
        row(RecordKind::Invoice, 1001, 100, 10, 0, "usd"),
        row(RecordKind::Invoice, 1002, 200, 20, 2500, "eur"),
        row(RecordKind::Quote, 1003, 200, 20, 1000, "eur"),
    ];
    (installation, branches, accounts, rows)
}

#[test]
fn legacy_rows_assign_to_the_branch_account_and_totals_by_currency() {
    let (installation, branches, accounts, rows) = fixture();
    let mappings = vec![mapping(installation, &rows[0], 500, 5000)];
    let report = plan_reconciliation(
        installation,
        &rows,
        &mappings,
        &branches,
        &accounts,
        None,
        None,
    );
    assert!(report.dry_run);
    assert_eq!(report.counts.total_rows, 4);
    assert_eq!(report.counts.assigned_rows, 4);
    assert_eq!(report.counts.quarantined_rows, 0);
    assert_eq!(report.counts.verified_rows, 1);
    assert_eq!(report.counts.probable_rows, 3);
    assert_eq!(report.assigned_totals_by_currency["USD"].count, 2);
    assert_eq!(report.assigned_totals_by_currency["USD"].amount_minor, 5000);
    assert_eq!(report.assigned_totals_by_currency["EUR"].amount_minor, 3500);
    assert!(can_enable_multi_seller(&report).is_ok());
    let first = &report.assignments[0];
    assert_eq!(first.provider_id, uuid(500));
    assert_eq!(first.customer_account_id, uuid(5000));
    assert_eq!(first.legal_issuer_org_id, Some(uuid(100)));
}

#[test]
fn ambiguous_contact_missing_branch_and_conflicting_mapping_stay_quarantined() {
    let (installation, branches, accounts, rows) = fixture();
    let mut ambiguous = row(RecordKind::Invoice, 2001, 100, 10, 1000, "usd");
    ambiguous.candidate_branch_ids = vec![uuid(10), uuid(20)];
    let missing = LegacyCommercialRow {
        branch_id: None,
        ..row(RecordKind::Invoice, 2002, 100, 10, 2000, "usd")
    };
    let conflicting = row(RecordKind::Invoice, 2003, 200, 20, 3000, "usd");
    // Explicit mapping points at account 5000, which belongs to branch 10.
    let bad_mapping = mapping(installation, &conflicting, 500, 5000);
    let all_rows = vec![ambiguous.clone(), missing.clone(), conflicting.clone()];
    let report = plan_reconciliation(
        installation,
        &all_rows,
        &[bad_mapping],
        &branches,
        &accounts,
        None,
        None,
    );
    let reasons: BTreeMap<Uuid, QuarantineReason> = report
        .quarantine
        .iter()
        .map(|q| (q.source_id, q.reason))
        .collect();
    assert_eq!(reasons.get(&ambiguous.source_id), Some(&QuarantineReason::AmbiguousContact));
    assert_eq!(reasons.get(&missing.source_id), Some(&QuarantineReason::MissingBranch));
    assert_eq!(reasons.get(&conflicting.source_id), Some(&QuarantineReason::ConflictingMapping));
    assert_eq!(report.counts.quarantined_rows, 3);
    assert!(can_enable_multi_seller(&report).is_err());
}

#[test]
fn unapproved_or_ambiguous_mapping_never_assigns() {
    let (installation, branches, accounts, rows) = fixture();
    let mut unapproved = mapping(installation, &rows[0], 500, 5000);
    unapproved.approved_by = Uuid::nil();
    let mut ambiguous_confidence = mapping(installation, &rows[1], 500, 5000);
    ambiguous_confidence.confidence = MappingConfidence::Ambiguous;
    let report = plan_reconciliation(
        installation,
        &[rows[0].clone(), rows[1].clone()],
        &[unapproved, ambiguous_confidence],
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(report.counts.assigned_rows, 0);
    assert_eq!(report.counts.quarantined_rows, 2);
    assert!(report
        .quarantine
        .iter()
        .any(|q| q.reason == QuarantineReason::UnapprovedMapping));
    assert!(report
        .quarantine
        .iter()
        .any(|q| q.reason == QuarantineReason::AmbiguousMappingConfidence));
}

#[test]
fn zero_value_legacy_invoices_are_counted_and_preserved() {
    let (installation, branches, accounts, _) = fixture();
    let zero_old = row(RecordKind::Invoice, 3001, 100, 10, 0, "usd");
    let report = plan_reconciliation(
        installation,
        &[zero_old],
        &[],
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(report.counts.assigned_rows, 1);
    assert_eq!(report.assigned_totals_by_currency["USD"].count, 1);
    assert_eq!(report.assigned_totals_by_currency["USD"].amount_minor, 0);
    assert_eq!(report.assignments[0].amount_minor, 0);
}

#[test]
fn running_reconciliation_twice_is_idempotent() {
    let (installation, branches, accounts, rows) = fixture();
    let mappings = vec![mapping(installation, &rows[0], 500, 5000)];
    let first = plan_reconciliation(
        installation,
        &rows,
        &mappings,
        &branches,
        &accounts,
        None,
        None,
    );
    let second = plan_reconciliation(
        installation,
        &rows,
        &mappings,
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(first, second);
    let keys_first: Vec<(String, Uuid)> = first
        .assignments
        .iter()
        .map(|a| (a.source_table.clone(), a.source_id))
        .collect();
    let keys_second: Vec<(String, Uuid)> = second
        .assignments
        .iter()
        .map(|a| (a.source_table.clone(), a.source_id))
        .collect();
    assert_eq!(keys_first, keys_second);
}

#[test]
fn interrupted_batches_resume_from_checkpoint_to_the_same_report() {
    let (installation, branches, accounts, rows) = fixture();
    let mappings = vec![mapping(installation, &rows[0], 500, 5000)];
    let full = plan_reconciliation(
        installation,
        &rows,
        &mappings,
        &branches,
        &accounts,
        None,
        None,
    );
    let batch1 = next_reconciliation_batch(installation, rows.clone(), None, 2);
    assert_eq!(batch1.rows.len(), 2);
    assert!(!batch1.done);
    let cursor = batch1.next_cursor.clone().expect("cursor");
    let batch2 = next_reconciliation_batch(installation, rows.clone(), Some(&cursor), 2);
    assert_eq!(batch2.rows.len(), 2);
    assert!(batch2.done);
    let combined_rows: Vec<LegacyCommercialRow> = batch1
        .rows
        .iter()
        .chain(batch2.rows.iter())
        .cloned()
        .collect();
    let resumed = plan_reconciliation(
        installation,
        &combined_rows,
        &mappings,
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(full.assignments, resumed.assignments);
    assert_eq!(full.quarantine, resumed.quarantine);
    assert_eq!(full.counts, resumed.counts);

    // First page report exposes the checkpoint instead of pretending to be done.
    let page = plan_reconciliation(
        installation,
        &rows,
        &mappings,
        &branches,
        &accounts,
        None,
        Some(2),
    );
    assert!(!page.done);
    assert_eq!(page.next_cursor.as_ref().map(|c| c.last_source_id), Some(combined_rows[1].source_id));
}

#[test]
fn inactive_account_is_quarantined_not_assigned() {
    let (installation, mut branches, mut accounts, rows) = fixture();
    branches[0].active = true;
    accounts[0].active = false;
    let report = plan_reconciliation(
        installation,
        &rows[..1],
        &[],
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(report.counts.assigned_rows, 0);
    assert_eq!(report.quarantine[0].reason, QuarantineReason::OrphanBranch);
}

#[test]
fn mapping_from_another_installation_is_conflicting_not_ignored() {
    let (installation, branches, accounts, rows) = fixture();
    let foreign = mapping(uuid(999), &rows[0], 500, 5000);
    let report = plan_reconciliation(
        installation,
        &rows[..1],
        &[foreign],
        &branches,
        &accounts,
        None,
        None,
    );
    assert_eq!(report.counts.assigned_rows, 0);
    assert_eq!(report.quarantine[0].reason, QuarantineReason::ConflictingMapping);
}

#[test]
fn exact_page_size_reports_done_without_extra_cursor() {
    let (installation, branches, accounts, rows) = fixture();
    let report = plan_reconciliation(
        installation,
        &rows,
        &[],
        &branches,
        &accounts,
        None,
        Some(rows.len()),
    );
    assert!(report.done);
    assert!(report.next_cursor.is_none());
    let batch = next_reconciliation_batch(installation, rows.clone(), None, rows.len());
    assert!(batch.done);
    assert!(batch.next_cursor.is_none());
    assert_eq!(batch.rows.len(), rows.len());
}
