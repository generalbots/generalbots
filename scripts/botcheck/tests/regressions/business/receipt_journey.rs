//! Offline Rust botcheck regression for the #4390 reference journey.
//!
//! Exercises the pure receipt-journey rules and a committed sanitized fixture
//! covering consent, failed import, retry, reconnect, rollback, reporting and
//! the explicit unposted ERP projection.

#[path = "../../../../../botserver/crates/botbilling/src/receipt_journey.rs"]
mod billing_receipt_journey;

#[test]
fn credit_trace_links_prefer_source_connection_and_reject_sensitive_references() {
    use billing_receipt_journey::*;

    let source = resolve_credit_trace_links(
        Some("conn-source"),
        Some("run-001"),
        Some("conn-latest"),
    );
    assert_eq!(source.consent_connection_id.as_deref(), Some("conn-source"));
    assert_eq!(source.import_run_id.as_deref(), Some("run-001"));

    let legacy = resolve_credit_trace_links(None, None, Some("conn-latest"));
    assert_eq!(
        legacy.consent_connection_id.as_deref(),
        Some("conn-latest")
    );
    assert_eq!(legacy.import_run_id, None);

    let rejected = resolve_credit_trace_links(
        Some("account 1234567890"),
        Some("token=abc123"),
        None,
    );
    assert_eq!(rejected.consent_connection_id, None);
    assert_eq!(rejected.import_run_id, None);
    assert_eq!(sanitize_trace_reference(Some("1234567890"), 120), None);
    assert_eq!(
        sanitize_trace_reference(Some("run-001"), 120).as_deref(),
        Some("run-001")
    );
}

#[test]
fn reference_journey_trace_covers_failed_import_reconnect_retry_rollback_and_unposted_erp() {
    use billing_receipt_journey::*;
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("scripts/botcheck/tests/fixtures/receipt_journey_fixture/reference_journey.json");
    let raw = fs::read_to_string(&path).expect("reference journey fixture is readable");
    let fixture: serde_json::Value = serde_json::from_str(&raw).expect("valid journey JSON");
    let events = fixture["events"].as_array().expect("journey events array");
    let forbidden: Vec<&str> = fixture["raw_inputs"]["forbidden_fragments"]
        .as_array()
        .expect("forbidden fragments array")
        .iter()
        .filter_map(|value| value.as_str())
        .collect();
    let mut stages: BTreeSet<&'static str> = BTreeSet::new();
    let mut saw_receipt = false;
    let mut saw_reporting = false;
    let mut saw_unposted_erp = false;
    let mut saw_rollback = false;

    for event in events {
        let event_type = event["event_type"].as_str().expect("event type");
        let stage = classify_journey_stage(event_type)
            .unwrap_or_else(|| panic!("unknown journey event {event_type}"));
        assert_eq!(event["stage"].as_str(), Some(stage), "fixture stage matches classifier");
        stages.insert(stage);
        let reason = sanitize_trace_reason(event["reason"].as_str()).unwrap_or_default();
        for fragment in &forbidden {
            assert!(
                !reason.contains(fragment),
                "sanitized reason leaked {fragment:?}: {reason}"
            );
        }
        match event_type {
            "receipt.confirmed" => {
                let links = resolve_credit_trace_links(
                    event["connection_id"].as_str(),
                    event["import_run_id"].as_str(),
                    Some("conn-latest-active"),
                );
                assert_eq!(
                    links.consent_connection_id.as_deref(),
                    Some("conn-bank-a")
                );
                assert_eq!(links.import_run_id.as_deref(), Some("run-001"));
                assert_eq!(event["payment_id"].as_str(), Some("payment-600"));
                assert_eq!(event["erp_projection"].as_str(), Some("unposted_unmapped"));
                saw_receipt = true;
            }
            "reporting.snapshot" => {
                assert_eq!(event["received"].as_str(), Some("600.00"));
                assert_eq!(event["applied"].as_str(), Some("600.00"));
                assert_eq!(event["outstanding"].as_str(), Some("400.00"));
                assert_eq!(event["reversed"].as_str(), Some("0.00"));
                assert_eq!(event["bank_deposit_excluded"].as_bool(), Some(true));
                saw_reporting = true;
            }
            "erp.receipt_projection" => {
                assert_eq!(
                    event["projection_state"].as_str(),
                    Some("unposted_unmapped")
                );
                assert_eq!(event["outcome"].as_str(), Some("unposted"));
                saw_unposted_erp = true;
            }
            "migration.rollback" => {
                assert_eq!(event["preserved_payment_id"].as_str(), Some("payment-600"));
                assert_eq!(event["outcome"].as_str(), Some("ok"));
                saw_rollback = true;
            }
            _ => {}
        }
    }

    let stage_list: Vec<&str> = stages.iter().copied().collect();
    assert!(
        journey_covers_reference_stages(&stage_list),
        "journey must cover consent through reporting with failure, reconnect, retry and rollback: {stage_list:?}"
    );
    for stage in [
        "consent",
        "import_failed",
        "reconnect",
        "retry",
        "rollback",
        "receipt",
        "reporting",
        "erp",
    ] {
        assert!(stages.contains(stage), "missing journey stage {stage}");
    }
    assert!(saw_receipt && saw_reporting && saw_unposted_erp && saw_rollback);

    let raw_reason = fixture["raw_inputs"]["reason"].as_str().expect("raw reason");
    assert_eq!(
        sanitize_trace_reason(Some(raw_reason)).as_deref(),
        fixture["raw_inputs"]["expected_reason"].as_str()
    );
    assert_eq!(
        sanitize_trace_reason(Some("Reviewer confirmed account 1234567890")),
        Some("Reviewer confirmed account ••••90".to_string())
    );
}
