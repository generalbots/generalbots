//! Offline tests for the connector-derived supplier boundary registry:
//! derivation from `registered_kinds`, declaration completeness, assurance
//! filing/expiry, drift reporting and the privacy of the public report.

use super::*;
use std::collections::BTreeSet;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("test date is valid")
}

#[test]
fn every_registered_connector_has_exactly_one_declared_boundary() {
    let kinds = registered_kinds();
    assert!(!kinds.is_empty(), "the connector registry cannot be empty");
    for kind in &kinds {
        let matches = DEFINITIONS
            .iter()
            .filter(|boundary| boundary.kind == *kind)
            .count();
        assert_eq!(matches, 1, "connector '{kind}' must declare one boundary");
    }
}

#[test]
fn the_declared_boundaries_do_not_drift_from_the_connector_registry() {
    let declared: BTreeSet<&str> = definitions().iter().map(|boundary| boundary.kind).collect();
    let registered: Vec<&str> = registered_kinds();
    let registered_set: BTreeSet<&str> = registered.iter().copied().collect();
    assert_eq!(declared, registered_set);

    let gaps = gaps_for(&registered);
    assert!(gaps.uncovered_kinds.is_empty(), "{gaps:?}");
    assert!(gaps.orphan_definitions.is_empty(), "{gaps:?}");
}

#[test]
fn a_new_connector_is_uncovered_and_a_removed_connector_is_an_orphan() {
    let gaps = gaps_for(&["chat", "calendar"]);
    assert_eq!(gaps.uncovered_kinds, vec!["calendar".to_string()]);
    assert_eq!(gaps.orphan_definitions, vec!["drive", "mail"]);
}

#[test]
fn every_boundary_declares_the_data_and_assurance_contract() {
    for boundary in definitions() {
        for field in [
            boundary.kind,
            boundary.supplier_class,
            boundary.service,
            boundary.purpose,
            boundary.data_classification,
            boundary.credential_storage,
            boundary.processing_location,
        ] {
            assert!(
                !field.trim().is_empty(),
                "{} has a blank field",
                boundary.kind
            );
        }
        assert_eq!(boundary.direction, BoundaryDirection::Inbound);
        assert_eq!(boundary.direction.as_str(), "inbound");

        assert!(
            !boundary.data_categories.is_empty(),
            "{} declares no data category",
            boundary.kind
        );
        for category in boundary.data_categories {
            assert!(
                !category.trim().is_empty(),
                "{} declares a blank data category",
                boundary.kind
            );
        }

        assert!(
            !boundary.required_assurance.is_empty(),
            "{} declares no required assurance",
            boundary.kind
        );
        for assurance in boundary.required_assurance {
            assert!(
                !assurance.trim().is_empty(),
                "{} declares a blank assurance item",
                boundary.kind
            );
        }

        for control in ISO_SUPPLIER_CONTROLS {
            assert!(
                boundary.iso_controls.contains(&control),
                "{} does not carry {control}",
                boundary.kind
            );
        }
        assert!((30u32..=730).contains(&boundary.review_interval_days));
    }
}

#[test]
fn assurance_defaults_to_not_assessed_without_a_record() {
    let ledger = SupplierAssuranceLedger::new();
    assert!(ledger.is_empty());

    let report = report(&ledger, date(2026, 12, 13));
    assert_eq!(report.registered_kinds.len(), registered_kinds().len());
    assert_eq!(report.suppliers.len(), report.registered_kinds.len());
    assert!(report.uncovered_kinds.is_empty());
    assert!(report.orphan_definitions.is_empty());
    assert_eq!(report.not_assessed, report.suppliers.len());
    assert_eq!(report.pending, 0);
    assert_eq!(report.assured, 0);
    assert_eq!(report.expired, 0);
    assert_eq!(report.renewal_due, 0);

    for supplier in &report.suppliers {
        assert_eq!(supplier.assurance, AssuranceStatus::NotAssessed);
        assert!(!supplier.evidence_recorded);
        assert!(!supplier.renewal_due);
        assert!(supplier.next_review_on.is_none());
    }
}

#[test]
fn recording_assurance_updates_the_status_and_control_coverage() {
    let mut ledger = SupplierAssuranceLedger::new();
    let record = ledger
        .record(
            "chat",
            AssuranceStatus::Assessed,
            "restricted/supplier-assurance/chat",
            "security-reviewer",
            date(2026, 12, 1),
        )
        .expect("a declared connector accepts an assurance record");
    assert_eq!(record.next_review_on, date(2027, 12, 1));
    assert_eq!(ledger.len(), 1);

    let report = report(&ledger, date(2026, 12, 13));
    let supplier = report
        .suppliers
        .iter()
        .find(|supplier| supplier.boundary.kind == "chat")
        .expect("chat is registered");
    assert_eq!(supplier.assurance, AssuranceStatus::Assessed);
    assert!(supplier.assurance.is_assured());
    assert!(supplier.evidence_recorded);
    assert_eq!(supplier.next_review_on, Some(date(2027, 12, 1)));
    assert!(!supplier.renewal_due);
    assert_eq!(report.assured, 1);

    let coverage = report
        .control_coverage
        .iter()
        .find(|coverage| coverage.control == ISO_SUPPLIER_CONTROLS[0])
        .expect("every control has a coverage row");
    assert_eq!(coverage.suppliers, report.suppliers.len());
    assert_eq!(coverage.assured, 1);
    assert!(coverage.coverage_percent > 0.0 && coverage.coverage_percent < 100.0);
}

#[test]
fn assurance_expires_and_becomes_a_renewal_gap_at_its_review_date() {
    let mut ledger = SupplierAssuranceLedger::new();
    ledger
        .record(
            "mail",
            AssuranceStatus::Attested,
            "restricted/supplier-assurance/mail",
            "security-reviewer",
            date(2020, 1, 1),
        )
        .expect("the review is filed");

    assert!(!ledger.is_renewal_due("mail", date(2020, 12, 30)));
    assert_eq!(
        ledger.status_for("mail", date(2020, 12, 30)),
        AssuranceStatus::Attested
    );
    assert!(ledger.is_renewal_due("mail", date(2020, 12, 31)));
    assert_eq!(
        ledger.status_for("mail", date(2020, 12, 31)),
        AssuranceStatus::Expired
    );

    let report = report(&ledger, date(2026, 12, 13));
    assert_eq!(report.expired, 1);
    assert_eq!(report.renewal_due, 1);
    assert_eq!(report.assured, 0);
}

#[test]
fn assurance_cannot_be_filed_for_an_unknown_connector_or_without_evidence() {
    let mut ledger = SupplierAssuranceLedger::new();
    let error = ledger
        .record(
            "calendar",
            AssuranceStatus::Assessed,
            "restricted/evidence",
            "security-reviewer",
            date(2026, 12, 1),
        )
        .expect_err("an unknown connector has no declared boundary");
    assert!(error.contains("No supplier boundary"));

    let error = ledger
        .record(
            "chat",
            AssuranceStatus::NotAssessed,
            "restricted/evidence",
            "security-reviewer",
            date(2026, 12, 1),
        )
        .expect_err("the default status cannot be recorded as evidence");
    assert!(error.contains("not_assessed"));

    let error = ledger
        .record(
            "chat",
            AssuranceStatus::Assessed,
            "   ",
            "security-reviewer",
            date(2026, 12, 1),
        )
        .expect_err("a blank evidence reference is rejected");
    assert!(error.contains("evidence"));

    let error = ledger
        .record(
            "chat",
            AssuranceStatus::Assessed,
            "restricted/evidence",
            " ",
            date(2026, 12, 1),
        )
        .expect_err("a blank reviewer role is rejected");
    assert!(error.contains("reviewer"));
}

#[test]
fn filing_assurance_again_replaces_the_previous_record() {
    let mut ledger = SupplierAssuranceLedger::new();
    ledger
        .record(
            "drive",
            AssuranceStatus::Pending,
            "restricted/evidence/first",
            "security-reviewer",
            date(2026, 1, 1),
        )
        .expect("first review is filed");
    let replacement = ledger
        .record(
            "drive",
            AssuranceStatus::Assessed,
            "restricted/evidence/second",
            "security-reviewer",
            date(2026, 6, 1),
        )
        .expect("the replacement is filed");

    assert_eq!(ledger.len(), 1);
    assert_eq!(
        ledger
            .get("drive")
            .map(|record| record.evidence_ref.as_str()),
        Some("restricted/evidence/second")
    );
    assert_eq!(replacement.status, AssuranceStatus::Assessed);
    let report = report(&ledger, date(2026, 12, 13));
    assert_eq!(report.assured, 1);
    assert_eq!(report.pending, 0);
}

#[test]
fn the_public_report_never_carries_credential_material() {
    let mut ledger = SupplierAssuranceLedger::new();
    ledger
        .record(
            "chat",
            AssuranceStatus::Assessed,
            "restricted/supplier-assurance/chat",
            "security-reviewer",
            date(2026, 12, 1),
        )
        .expect("review is filed");

    let rendered =
        serde_json::to_string(&report(&ledger, date(2026, 12, 13))).expect("report serializes");
    for banned in ["token", "password", "api_key", "bearer", "secret"] {
        assert!(
            !rendered.to_lowercase().contains(banned),
            "the public report leaked {banned}"
        );
    }
    assert!(rendered.contains("restricted/supplier-assurance/chat"));
}
