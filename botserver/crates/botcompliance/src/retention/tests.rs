//! Regression tests for the retention and disposal contract.

use super::*;
use chrono::{DateTime, Utc};

fn at(value: &str) -> DateTime<Utc> {
    value.parse().expect("test timestamp")
}

fn now() -> DateTime<Utc> {
    at("2026-12-13T12:00:00Z")
}

#[derive(Default)]
struct RecordingSink {
    calls: Vec<Surface>,
    fail_on: Option<Surface>,
}

impl DisposalSink for RecordingSink {
    fn purge(&mut self, surface: Surface, _record: &TrackedRecord) -> Result<(), String> {
        if self.fail_on == Some(surface) {
            return Err("store unavailable".to_string());
        }
        self.calls.push(surface);
        Ok(())
    }
}

fn old_mail() -> TrackedRecord {
    let mut record = TrackedRecord::primary(
        "record-1",
        InformationClass::Mail,
        at("2024-01-01T00:00:00Z"),
    );
    record.last_activity_at = Some(at("2024-06-01T00:00:00Z"));
    record
}

#[test]
fn the_inventory_covers_every_class_and_is_consistent() {
    assert_eq!(inventory().len(), InformationClass::ALL.len());
    assert!(
        validate_inventory().is_empty(),
        "{:?}",
        validate_inventory()
    );
    for class in InformationClass::ALL {
        assert!(
            inventory().iter().any(|asset| asset.class == class),
            "missing inventory for {}",
            class.as_str()
        );
    }
}

#[test]
fn every_class_names_an_owner_trigger_method_and_exception_rule() {
    for asset in inventory() {
        assert!(!asset.owner_role.trim().is_empty());
        assert!(!asset.purpose.trim().is_empty());
        assert!(asset.retention_days > 0);
        assert!(!asset.exceptions.is_empty());
        assert!(asset.surfaces.contains(&Surface::Primary));
    }
}

#[test]
fn copies_and_derived_rows_are_bounded_by_the_primary_window() {
    for asset in inventory() {
        assert!(
            asset.copies.retain_days <= asset.retention_days,
            "{} copy rule exceeds primary retention",
            asset.class.as_str()
        );
        assert!(
            asset.derived.retain_days <= asset.retention_days,
            "{} derived rule exceeds primary retention",
            asset.class.as_str()
        );
        if asset.derived.must_not_outlive_primary {
            assert!(asset.derived.retain_days <= asset.retention_days);
        }
    }
}

#[test]
fn a_record_inside_retention_is_not_disposed() {
    let enforcer = RetentionEnforcer::new();
    let record =
        TrackedRecord::primary("recent", InformationClass::Mail, at("2026-12-01T00:00:00Z"));
    let error = enforcer.plan_disposal(&record, now()).unwrap_err();
    assert!(matches!(error, RetentionError::WithinRetention { .. }));
}

#[test]
fn an_open_case_without_its_trigger_cannot_be_disposed() {
    let enforcer = RetentionEnforcer::new();
    let record = TrackedRecord::primary(
        "open-hr-case",
        InformationClass::Hr,
        at("2010-01-01T00:00:00Z"),
    );
    let error = enforcer.plan_disposal(&record, now()).unwrap_err();
    assert!(matches!(error, RetentionError::TriggerMissing { .. }));
}

#[test]
fn legal_hold_blocks_evidence_then_release_restarts_disposal() {
    let mut enforcer = RetentionEnforcer::new();
    let record = old_mail();
    let hold = enforcer
        .place_hold(
            InformationClass::Mail,
            Some(record.id.clone()),
            "legal-owner-ref",
            "case-ref-17",
            now(),
        )
        .expect("hold is valid");

    let error = enforcer.plan_disposal(&record, now()).unwrap_err();
    assert!(matches!(error, RetentionError::LegalHold { .. }));

    let mut sink = RecordingSink::default();
    assert!(enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .is_err());
    assert!(sink.calls.is_empty(), "a held record must not be touched");

    let release = enforcer.release_hold(&hold, now()).expect("hold releases");
    assert_eq!(release.workflow, super::types::HoldWorkflow::Restarted);

    let plan = enforcer
        .plan_disposal(&record, now())
        .expect("retention is measured from the original trigger");
    assert!(plan.surfaces.contains(&Surface::Primary));
    assert!(enforcer
        .execute(&record, now(), &mut sink, DisposalReason::LegalHoldReleased)
        .is_ok());
    assert!(enforcer.is_disposed(InformationClass::Mail, &record.id));
}

#[test]
fn disposal_reaches_every_visible_surface_and_keeps_backups_deferred() {
    let mut enforcer = RetentionEnforcer::new();
    let record = old_mail();
    let mut sink = RecordingSink::default();

    let receipt = enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .expect("record is past retention");

    assert_eq!(receipt.class, InformationClass::Mail);
    assert_eq!(receipt.surfaces_disposed, sink.calls.len());
    for surface in [
        Surface::Primary,
        Surface::ExportedCopy,
        Surface::Derived,
        Surface::SearchIndex,
        Surface::NotificationQueue,
        Surface::RetrievalIndex,
    ] {
        assert!(sink.calls.contains(&surface), "{surface:?} was not purged");
    }
    assert!(
        !sink.calls.contains(&Surface::BackupCopy),
        "encrypted backups follow their own expiry"
    );
    assert_eq!(enforcer.disposal_log().len(), 1);
}

#[test]
fn deletion_log_contains_no_record_identity_or_content() {
    let mut enforcer = RetentionEnforcer::new();
    let record = old_mail();
    let mut sink = RecordingSink::default();
    enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .unwrap();

    let raw = serde_json::to_string(enforcer.disposal_log()).expect("log serializes");
    assert!(!raw.contains(&record.id));
    assert!(!raw.contains("record-1"));
    assert!(raw.contains("surface_count"));
    assert!(raw.contains("mail"));
}

#[test]
fn a_failed_surface_raises_a_reviewed_exception_and_retry_finishes() {
    let mut enforcer = RetentionEnforcer::new();
    let record = old_mail();
    let mut sink = RecordingSink {
        calls: Vec::new(),
        fail_on: Some(Surface::SearchIndex),
    };

    let error = enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .unwrap_err();
    let exception_id = match error {
        RetentionError::SurfaceFailed { exception_id, .. } => exception_id,
        other => panic!("unexpected error: {other}"),
    };
    assert!(!enforcer.is_disposed(InformationClass::Mail, &record.id));
    assert_eq!(enforcer.exceptions().len(), 1);
    assert!(enforcer.exceptions()[0].review.is_none());

    enforcer
        .review_exception(&exception_id, "reviewer-ref", ReviewDecision::Retry, now())
        .expect("exception is reviewable");
    assert!(matches!(
        enforcer.review_exception(&exception_id, "reviewer-ref", ReviewDecision::Retry, now()),
        Err(RetentionError::ExceptionAlreadyReviewed(_))
    ));

    sink.fail_on = None;
    let receipt = enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .expect("retry completes the remaining surfaces");
    assert_eq!(
        receipt.surfaces_disposed,
        enforcer.inventory()[0].surfaces.len() - 1
    );
    assert!(enforcer.is_disposed(InformationClass::Mail, &record.id));
}

#[test]
fn a_restored_backup_cannot_reintroduce_disposed_records() {
    let mut enforcer = RetentionEnforcer::new();
    let record = old_mail();
    let mut sink = RecordingSink::default();
    enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .unwrap();

    let unrelated = TrackedRecord::primary(
        "still-live",
        InformationClass::Xrm,
        at("2026-12-01T00:00:00Z"),
    );
    let outcome = enforcer.filter_restored(vec![
        record.clone(),
        TrackedRecord::derived(
            "derived-1",
            InformationClass::Mail,
            record.id.clone(),
            at("2024-06-01T00:00:00Z"),
        ),
        unrelated.clone(),
    ]);

    assert_eq!(outcome.suppressed_disposed, 2);
    assert_eq!(outcome.restored, vec![unrelated]);
}

#[test]
fn disposal_is_retry_safe_and_never_double_counts() {
    let mut enforcer = RetentionEnforcer::new();
    let record = old_mail();
    let mut sink = RecordingSink::default();
    enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .unwrap();
    let calls = sink.calls.len();

    let error = enforcer
        .execute(&record, now(), &mut sink, DisposalReason::RetentionExpired)
        .unwrap_err();
    assert!(matches!(error, RetentionError::AlreadyDisposed { .. }));
    assert_eq!(sink.calls.len(), calls);
    assert_eq!(enforcer.disposal_log().len(), 1);
}

#[test]
fn invalid_holds_are_rejected() {
    let mut enforcer = RetentionEnforcer::new();
    assert!(enforcer
        .place_hold(InformationClass::Mail, None, "", "case-ref", now())
        .is_err());
    assert!(enforcer
        .place_hold(InformationClass::Mail, None, "owner-ref", "  ", now())
        .is_err());
    assert!(matches!(
        enforcer.release_hold("missing", now()),
        Err(RetentionError::UnknownHold(_))
    ));
}
