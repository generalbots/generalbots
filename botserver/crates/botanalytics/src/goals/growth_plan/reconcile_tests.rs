//! #4300 synthetic snapshots. No database, network, or wall-clock dependency.
use super::*;
use serde_json::json;

#[test]
fn completed_tasks_and_replayed_credit_do_not_inflate_revenue() -> Result<(), Box<dyn std::error::Error>> {
    let now = "2026-12-31T12:00:00Z".parse::<DateTime<Utc>>()?;
    let mut request: ReconcileRequest = serde_json::from_value(json!({
        "baseline":"10000000", "target":"13000000", "actual":"11500000",
        "tasks_total":10, "tasks_completed":10, "stale_after_hours":24,
        "source_as_of":"2026-12-20T12:00:00Z"
    }))?;
    let initial = build_reconcile_report(&request, None, now)?;
    assert_eq!(initial.growth_rate_percent, "15");
    assert_eq!(initial.incremental_reached_percent, "50");
    assert!(!initial.source_fresh);
    assert!(initial.stale_warning.is_some());
    assert_eq!(initial.last_verified_at, request.source_as_of);

    let credit = json!({"id":"private-cn", "kind":"credit_note", "amount":"100000"});
    request.events = serde_json::from_value(json!([credit, credit]))?;
    let corrected = build_reconcile_report(&request, None, now)?;
    assert_eq!(corrected.actual_revenue, "11400000.00");
    assert_eq!(corrected.growth_rate_percent, "14");
    assert_eq!(corrected.incremental_reached_percent, "46.67");
    assert_eq!(corrected.remaining_gap, "1600000.00");
    assert_eq!(corrected.component_reconciliation.duplicate_events_count, 1);

    request.actor_role = Some("restricted_manager".into());
    let restricted = build_reconcile_report(&request, None, now)?;
    assert_eq!(restricted.actual_revenue, "restricted");
    assert!(!serde_json::to_string(&restricted)?.contains("private-cn"));
    request.actual = None;
    assert!(build_reconcile_report(&request, None, now).is_err());
    Ok(())
}

#[test]
fn quarter_uses_elapsed_comparator_and_separate_annual_ambition() -> Result<(), Box<dyn std::error::Error>> {
    let now = "2026-04-01T12:00:00Z".parse::<DateTime<Utc>>()?;
    let mut request: ReconcileRequest = serde_json::from_value(json!({
        "baseline":"10000000", "target":"13000000", "actual":"2300000",
        "partial_period":true, "elapsed_fraction":"0.25",
        "phased_plan":[{"label":"H1","elapsed_fraction":"0.5","expected_target":"6000000"}]
    }))?;
    assert!(build_reconcile_report(&request, None, now).is_err());
    request.previous_actual = Some("2000000".into());
    let report = build_reconcile_report(&request, None, now)?;
    assert_eq!(report.growth_rate_percent, "15");
    assert_eq!(report.incremental_reached_percent, "10");
    assert_eq!(report.forecast.as_deref(), Some("9200000.00"));
    assert!(report.phase_expected.is_none());
    request.seasonal_quarter = Some(true);
    assert!(build_reconcile_report(&request, None, now)?.forecast.is_none());
    Ok(())
}

#[test]
fn decision_preserves_snapshot_after_reload() -> Result<(), Box<dyn std::error::Error>> {
    let now = "2026-04-01T12:00:00Z".parse::<DateTime<Utc>>()?;
    let row = json!({"component_key":"sales","amount":"50","kind":"incremental_revenue",
        "evidence_ids":[],"mutually_exclusive":true});
    let request: ReconcileRequest = serde_json::from_value(json!({
        "baseline":"100", "target":"130", "actual":"115", "actual_components":[row,row],
        "forecast":{"forecast_amount":"120","assumptions":["seasonal mix"]},
        "corrective_proposals":[{
            "id":"move","title":"Move capacity","action":"Reassign campaign hours",
            "projected_benefit":"5","cost":"1","deadline_risk":"low","new_workload_hours":2,
            "assumptions":[],"requires_approval":true,"automatically_sends_reminders":false,
            "automatically_rewrites_targets":false,"status":"proposed"
        }]
    }))?;
    let report = build_reconcile_report(&request, None, now)?;
    assert_eq!(report.component_reconciliation.unattributed_difference, "115.00");
    let mut decision = ProposalDecision {
        id: "move".into(), status: "accepted".into(), report_generated_at: now,
    };
    let saved = decide_proposal(Some(&report), &decision)?;
    let loaded: ReconcileReport = serde_json::from_value(serde_json::to_value(saved)?)?;
    assert_eq!(loaded.accepted_changes.len(), 1);
    assert_eq!(loaded.forecast.as_deref(), Some("120"));
    assert_eq!(loaded.actual_revenue, "115.00");
    decision.report_generated_at = now - chrono::Duration::days(1);
    assert!(decide_proposal(Some(&loaded), &decision).is_err());
    Ok(())
}

#[test]
fn localized_phase_targets_require_valid_money() -> Result<(), Box<dyn std::error::Error>> {
    let now = "2026-12-31T12:00:00Z".parse::<DateTime<Utc>>()?;
    let mut request: ReconcileRequest = serde_json::from_value(json!({
        "currency":"BRL", "baseline":"10.000.000,00", "target":"13,000,000.00",
        "actual":"11.500.000,00",
        "phased_plan":[{"label":"Annual","elapsed_fraction":"1","expected_target":"11.500.000,00"}]
    }))?;
    let report = build_reconcile_report(&request, None, now)?;
    assert_eq!(report.progress_vs_phased_plan.as_deref(), Some("100"));
    assert_eq!(report.growth_rate_percent, "15");
    assert_eq!(report.incremental_reached_percent, "50");
    assert_eq!(report.remaining_gap, "1500000.00");
    for bad in ["1,2,3", "30%", "invalid"] {
        request.phased_plan[0].expected_target = bad.into();
        assert!(build_reconcile_report(&request, None, now).is_err());
    }
    Ok(())
}

#[test]
fn revenue_question_rejects_invalid_amounts_even_with_a_valid_comparator() -> Result<(), Box<dyn std::error::Error>> {
    use super::super::reconcile_read::read_only_revenue_answer;
    let now = "2026-12-31T12:00:00Z".parse::<DateTime<Utc>>()?;
    for (base, actual) in [("30%", "10"), ("10", "1,2,3")] {
        let query: RevenueQuery = serde_json::from_value(json!({
            "baseline_amount":base, "actual_amount":actual, "currency":"BRL"
        }))?;
        assert!(read_only_revenue_answer(&query, now).is_err());
    }
    let missing = read_only_revenue_answer(&serde_json::from_value(json!({}))?, now)?;
    assert_eq!(missing.unresolved.len(), 1);
    assert_eq!(missing.wrote_records, 0);
    Ok(())
}
