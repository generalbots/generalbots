//! Synthetic #4295 tests, independent of a database or model provider.
use super::cascade::{match_existing_objective, reconcile_contributions};
use super::compose::{compose_draft, ComposeInput};
use super::handlers::prepare_draft_view;
use super::types::*;
use super::{OrgUnitMemberRecord, OrgUnitRecord};
use chrono::Utc;
use uuid::Uuid;

fn sample(count: usize, prior: Option<&RevenueResolution>) -> Result<GrowthPlanDraft, GrowthPlanError> {
    sample_with_request(count, prior, None)
}

pub(super) fn sample_with_request(
    count: usize,
    prior: Option<&RevenueResolution>,
    custom: Option<GrowthPlanDraftRequest>,
) -> Result<GrowthPlanDraft, GrowthPlanError> {
    let now = Utc::now();
    let org_id = Uuid::from_u128(100);
    let branch_id = Uuid::from_u128(101);
    let mut units = Vec::new();
    let mut members = Vec::new();
    let names = ["Company", "Sales", "Customer Success", "Pricing", "Marketing", "Operations",
        "Finance", "Alpha", "Alpha"];
    for i in 0..count {
        let id = Uuid::from_u128(i as u128 + 1);
        units.push(OrgUnitRecord {
            id, org_id, branch_id,
            name: names.get(i).copied().unwrap_or("Other").to_string(),
            slug: format!("unit-{i}"),
            kind: match i { 0 => "company", 7 | 8 => "team", _ => "department" }.to_string(),
            parent_id: match i {
                0 => None,
                7 => Some(Uuid::from_u128(2)),
                8 => Some(Uuid::from_u128(3)),
                _ => Some(Uuid::from_u128(1)),
            },
            created_at: now, updated_at: now,
        });
        if i != 5 {
            members.push(OrgUnitMemberRecord {
                id, org_id, branch_id, unit_id: id,
                user_id: Uuid::from_u128(200 + i as u128),
                role: "lead".to_string(), created_at: now, updated_at: now,
            });
        }
    }
    let request = GrowthPlanDraftRequest {
        intent: "Increase net invoiced revenue by 30% by department".to_string(),
        currency: Some("BRL".to_string()),
        period: Some("annual-2026".to_string()),
        revenue: prior.is_none().then(|| RevenueInput {
            metric: Some("net_invoiced_revenue".into()),
            comparison_period: Some("annual-2025".into()),
            ..Default::default()
        }),
        baseline: prior.is_none().then(|| RevenueBaselineInput {
            amount: Some("10000000".to_string()),
            currency: Some("BRL".to_string()),
            source_kind: Some("manual".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let use_existing = custom.is_none();
    let request = custom.unwrap_or(request);
    compose_draft(ComposeInput {
        draft_id: Uuid::from_u128(102), org_id, branch_id, revision: 1,
        created_by: Uuid::from_u128(200), request: &request, prior_revenue: prior,
        units, members, member_names: Default::default(),
        existing_objectives: if use_existing { vec![ExistingObjectiveRef {
            id: Uuid::from_u128(500), title: "Sales contribution to revenue growth".to_string(),
            period: "annual-2026".to_string(), unit_id: Some(Uuid::from_u128(2)), parent_id: None,
        }] } else { Vec::new() },
        restricted_unit_ids: Vec::new(), actor_role: "admin", restricted_finance: false, now,
    })
}

#[test]
fn bounded_retry_reuses_only_the_matching_unit_and_preserves_the_baseline() -> Result<(), GrowthPlanError> {
    let draft = sample(9, None)?;
    let retry = sample(9, Some(&draft.revenue))?;
    assert_eq!(retry.objectives.len(), 9);
    assert_eq!(retry.contributions.len(), 6);
    assert_eq!(retry.contribution_reconciliation.approved_delta, "3000000.00");
    assert!(retry.org_units.iter().any(|u| u.name == "Operations" && u.manager_missing));
    let ids = |d: &GrowthPlanDraft| d.objectives.iter().map(|o| o.id).collect::<Vec<_>>();
    assert_eq!(ids(&draft), ids(&retry));
    assert_eq!(ids(&retry).into_iter().collect::<std::collections::HashSet<_>>().len(), 9);
    assert!(retry.objectives.iter().any(|o| o.reused_objective_id == Some(Uuid::from_u128(500))));
    assert!(sample(MAX_CASCADE_UNITS + 1, None).is_err());
    Ok(())
}

#[test]
fn exact_reuse_wins_and_ambiguous_matches_are_not_bound() {
    let candidate = ExistingObjectiveRef {
        id: Uuid::from_u128(1), title: "Sales contribution to revenue growth".into(),
        period: "2026".into(), unit_id: None, parent_id: None,
    };
    let mut other = candidate.clone();
    other.id = Uuid::from_u128(2);
    other.title.push_str(" forecast");
    let resolve = |rows: &[ExistingObjectiveRef]| match_existing_objective(&candidate.title, "2026", None, rows);
    assert_eq!(resolve(&[other.clone(), candidate.clone()]), Some(candidate.id));
    other.title.clone_from(&candidate.title);
    assert_eq!(resolve(&[other, candidate.clone()]), None);
}

#[test]
fn viewer_cannot_inherit_author_rights_or_embedded_amounts() -> Result<(), GrowthPlanError> {
    let mut draft = sample(9, None)?;
    let viewer = Uuid::from_u128(600);
    prepare_draft_view(&mut draft, "manager", viewer);
    assert!(!draft.review.can_edit);
    prepare_draft_view(&mut draft, "restricted_viewer", viewer);
    assert!(draft.review.restricted_finance && !draft.review.can_edit);
    assert!(draft.review.diff.iter().all(|row| !row.title.contains("10000000")));
    assert!(draft.contribution_reconciliation.non_revenue_components.is_empty());
    assert!(draft.objectives.iter().flat_map(|o| &o.key_results)
        .all(|kr| !kr.title.contains("13000000") && !kr.rationale.contains("10000000")));
    Ok(())
}

#[test]
fn supporting_pipeline_does_not_change_the_sales_gap() -> Result<(), GrowthPlanError> {
    let mut rows = sample(9, None)?.contributions;
    for row in &mut rows {
        match row.unit_name.as_str() {
            "Sales" => row.amount = Some("1500000".into()),
            "Marketing" => row.amount = Some("1000000".into()),
            _ => {}
        }
    }
    let rec = reconcile_contributions(Some("3000000"), &rows, "BRL");
    assert_eq!(rec.allocated_incremental, "2700000.00");
    assert_eq!(rec.uncovered, "300000.00");
    assert!(rec.gaps.iter().any(|gap| gap.reason == "uncovered_delta"));
    Ok(())
}

#[test]
fn manual_report_is_private_in_both_draft_and_review() -> Result<(), GrowthPlanError> {
    let mut draft = sample(2, None)?;
    draft.revenue.authoritative_source = "manual:private-report".into();
    draft.revenue.source_revision = Some("private-revision".into());
    draft.revenue.source_ref = Some("private-ref".into());
    draft.intent.original_intent = "private-prompt".into();
    prepare_draft_view(&mut draft, "restricted_viewer", Uuid::from_u128(600));
    assert!(!draft.review.can_edit_revenue);
    assert!(!draft.intent.original_intent.contains("private"));
    for revenue in [&draft.revenue, &draft.review.revenue] {
        assert!(revenue.source_ref.is_none() && revenue.source_revision.is_none());
        assert!(!revenue.authoritative_source.contains("private"));
    }
    Ok(())
}

#[test]
fn inconsistent_windows_and_duplicate_aggregates_require_review() {
    let input = RevenueInput {
        baseline: Some(RevenueBaselineInput {
            amount: Some("10000000".into()),
            currency: Some("BRL".into()),
            source_kind: Some("manual".into()),
            manual_provenance: Some("synthetic ledger".into()),
            verified: Some(true),
            duplicate_import_rows: Some(2),
            ..Default::default()
        }),
        ..Default::default()
    };
    let result = super::money::resolve_revenue(
        &input, None, None, Some("annual-2025"), Some("BRL"), Some("30,0%"),
        Some("q1-2026"), false, Utc::now(),
    );
    assert!(result.provisional && result.absolute_target.is_none());
    for reason in ["incomparable_windows", "duplicate_import_rows"] {
        assert!(result.unresolved.iter().any(|item| item.reason == reason));
    }
}

#[test]
fn revenue_requires_a_comparable_measure_and_confirmed_window() {
    let now = Utc::now();
    let base = RevenueBaselineInput {
        amount: Some("10.000.000,00".into()),
        currency: Some("BRL".into()),
        metric: Some("net_invoiced_revenue".into()),
        source_kind: Some("manual".into()),
        verified: Some(true),
        manual_provenance: Some("Synthetic report".into()),
        source_revision: Some("r1".into()),
        as_of: Some(now),
        ..Default::default()
    };
    let run = |base: &RevenueBaselineInput, period: Option<&str>, metric: &str| {
        super::money::resolve_revenue(
            &RevenueInput::default(), Some(base), Some(metric), period, Some("BRL"),
            Some("30,0%"), Some("annual-2026"), false, now,
        )
    };
    let annual = Some("annual-2025");
    let metric = "net_invoiced_revenue";
    let r = run(&base, annual, metric);
    assert!(!r.provisional);
    assert_eq!(r.requested_relative_change.as_deref(), Some("30"));
    assert_eq!(r.absolute_target.map(|v| v.minor_units), Some(1_300_000_000));
    assert_eq!(r.incremental_delta.map(|v| v.minor_units), Some(300_000_000));
    for invalid in [
        run(&base, None, metric),
        run(&base, Some("unknown"), metric),
        run(&base, Some("q1-2025"), metric),
        run(&base, annual, "collected_cash"),
        run(&base, annual, "pipeline"),
    ] {
        assert!(invalid.provisional && invalid.absolute_target.is_none());
        assert!(invalid.incremental_delta.is_none());
        assert!(invalid.unresolved.iter().any(|item| item.material));
    }
    let incomplete = RevenueBaselineInput { period_complete: Some(false), ..base };
    assert!(run(&incomplete, annual, metric).provisional);
}

#[test]
fn duplicate_conflicts_and_invalid_ledgers_never_fall_back_to_the_aggregate()
    -> Result<(), Box<dyn std::error::Error>>
{
    let mut input: RevenueInput = serde_json::from_value(serde_json::json!({
        "baseline_amount": "999",
        "events": [
            {"id":"invoice","kind":"invoice","amount":"100"},
            {"id":"invoice","kind":"invoice","amount":"100.00"},
            {"id":"refund","kind":"refund","amount":"10"},
            {"id":"adjust","kind":"adjustment","amount":"-5"}
        ]
    }))?;
    let totals = super::money::reconcile_revenue_events(&input.events, "BRL")?;
    assert_eq!(totals.total_minor, 8500);
    assert_eq!(totals.duplicate_ids_ignored.len(), 1);
    input.events[1].amount = "110".into();
    assert!(super::money::reconcile_revenue_events(&input.events, "BRL").is_err());
    let r = super::money::resolve_revenue(
        &input, None, None, Some("annual-2025"), Some("BRL"), Some("30"),
        Some("annual-2026"), false, Utc::now(),
    );
    assert!(r.provisional && r.baseline.is_none() && r.absolute_target.is_none());
    Ok(())
}

#[test]
fn generic_revenue_requests_need_a_measure() {
    for intent in ["Increase revenue by 30%", "Aumentar o faturamento em 30,0%"] {
        let request = GrowthPlanDraftRequest { intent: intent.into(), ..Default::default() };
        let parsed = super::intent::interpret_request(&request, None);
        assert_eq!(parsed.relative_change_percent.as_deref(), Some("30"));
        for reason in ["comparison_period_ambiguous", "metric_ambiguous"] {
            assert!(parsed.unresolved_inputs.iter().any(|item| item.reason == reason));
        }
    }
}

#[test]
fn selected_shared_pipeline_keeps_its_indicator_without_double_credit() -> Result<(), GrowthPlanError> {
    let mut draft = sample(9, None)?;
    for component in &mut draft.contributions {
        if component.unit_name == "Marketing" {
            component.amount = Some("400000".into());
        }
    }
    let mut keys: Vec<_> = draft.initiatives.iter().map(|i| i.item_key.clone()).collect();
    super::publish::apply_subset_selection(&mut draft, &keys);
    assert_eq!(draft.contribution_reconciliation.supporting_total, "400000.00");
    assert_eq!(draft.contribution_reconciliation.allocated_incremental, "3000000.00");
    keys.retain(|key| key != "initiative:qualified-pipeline");
    super::publish::apply_subset_selection(&mut draft, &keys);
    assert_eq!(draft.contribution_reconciliation.supporting_total, "0.00");
    assert_eq!(draft.contribution_reconciliation.uncovered, "1800000.00");
    Ok(())
}

#[test]
fn leading_one_unit_does_not_grant_company_wide_preview_writes() -> Result<(), GrowthPlanError> {
    let draft = sample(7, None)?;
    let sales_lead = Uuid::from_u128(201);
    assert!(super::handlers::may_edit_draft(&draft, sales_lead, "manager"));
    let denied = super::handlers::require_plan_scope(
        &draft, sales_lead, "manager", "editor_without_department_scope",
    );
    assert_eq!(denied.expect_err("outside Sales").status, axum::http::StatusCode::FORBIDDEN);
    super::handlers::require_plan_scope(&draft, draft.created_by, "admin", "missing_scope")
}

#[test]
fn removed_key_result_is_private_in_historical_approval_rows() -> Result<(), GrowthPlanError> {
    let mut draft = sample(2, None)?;
    let historical = ReviewDiffRow {
        app: "goals".into(),
        item_key: "old-key-result".into(),
        action: "remove".into(),
        title: "sensitive-baseline".into(),
        detail: "sensitive-target".into(),
        linked_id: None,
        drill_down: "goals:key_result:old-key-result".into(),
        included: true,
    };
    draft.review.diff.push(historical.clone());
    draft.review.reused_work.push(historical.clone());
    draft.review.diff_by_app.entry("goals".into()).or_default().push(historical);
    let approval = super::review::bind_approval_scoped(
        draft.draft_id, draft.revision, draft.created_by, "admin", None, draft.revision,
        &draft.review.plan_hash, &draft.review.diff, None, None, None,
    )?;
    draft.approval = Some(approval.clone());
    draft.review.approval = Some(approval);
    prepare_draft_view(&mut draft, "restricted_viewer", Uuid::from_u128(600));
    let rendered = serde_json::to_string(&draft).expect("serialized draft");
    assert!(!rendered.contains("sensitive-"));
    Ok(())
}
