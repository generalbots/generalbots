//! Connects a growth-plan draft to the #4300 reconciliation report: derives
//! components, indicators, blockers, proposals and drill-downs from the draft,
//! and persists the latest report without rewriting targets or sending work.

use super::reconcile_draft_work::{
    add_draft_drill_downs, draft_blockers, draft_proposals, is_restricted_role,
};
use super::types::*;
use chrono::Utc;

pub(super) fn enrich_request_from_draft(
    request: &mut ReconcileRequest,
    draft: &GrowthPlanDraft,
    role: Option<&str>,
    now: chrono::DateTime<Utc>,
) {
    if request.draft_id.is_none() {
        request.draft_id = Some(draft.draft_id);
    }
    if request.period.is_none() {
        request.period = Some(draft.period.clone());
    }
    if request.currency.is_none() {
        request.currency = Some(draft.currency.clone());
    }
    if request.baseline.is_none() {
        request.baseline = draft
            .revenue
            .baseline
            .as_ref()
            .map(|value| value.amount.clone())
            .filter(|amount| amount != "restricted");
    }
    if request.target.is_none() {
        request.target = draft
            .revenue
            .absolute_target
            .as_ref()
            .map(|value| value.amount.clone())
            .filter(|amount| amount != "restricted");
    }
    if request.actor_role.is_none() {
        request.actor_role = role.map(str::to_string);
    }
    let restricted = role.map(is_restricted_role).unwrap_or(false)
        || request
            .actor_role
            .as_deref()
            .map(is_restricted_role)
            .unwrap_or(false)
        || draft.revenue.finance_detail_restricted;
    if restricted {
        request.restricted_finance = Some(true);
    } else if request.restricted_finance.is_none() {
        request.restricted_finance = Some(draft.revenue.finance_detail_restricted);
    }
    if request.partial_period.is_none() {
        request.partial_period = Some(draft.revenue.partial_period);
    }
    if request.source_as_of.is_none() {
        request.source_as_of = draft.revenue.as_of.or(draft.revenue.last_verified_at);
    }
    if request.seasonal_quarter.is_none() {
        let period = draft.period.to_ascii_lowercase();
        request.seasonal_quarter = Some(
            ["q1", "q2", "q3", "q4", "quarter", "trimestre"]
                .iter()
                .any(|marker| period.contains(marker)),
        );
    }
    if request.seasonality_assumption.is_none() {
        request.seasonality_assumption = draft.revenue.seasonality_assumption.clone();
    }
    if request.scenario.is_none() {
        request.scenario = draft.intent.scenario.clone();
    }
    if request.actual_components.is_empty() {
        request.actual_components = draft
            .contributions
            .iter()
            .filter(|component| component.kind.counts_toward_revenue())
            .map(|component| ComponentActual {
                component_key: component.item_key.clone(),
                unit_id: Some(component.unit_id),
                unit_name: Some(component.unit_name.clone()),
                amount: component
                    .amount
                    .clone()
                    .unwrap_or_else(|| "0.00".to_string()),
                kind: component.kind,
                evidence_ids: component.evidence.clone().into_iter().collect(),
                mutually_exclusive: true,
            })
            .collect();
    }
    if request.supporting_indicators.is_empty() {
        request.supporting_indicators = draft
            .contributions
            .iter()
            .filter(|component| !component.kind.counts_toward_revenue())
            .map(|component| SupportingIndicator {
                key: component.item_key.clone(),
                label: component.unit_name.clone(),
                value: component
                    .amount
                    .clone()
                    .unwrap_or_else(|| "indicator".to_string()),
                source: component.evidence.clone(),
                counts_toward_revenue: false,
            })
            .collect();
    }
    if request.blockers.is_empty() {
        request.blockers = draft_blockers(draft);
    }
    if request.corrective_proposals.is_empty() {
        request.corrective_proposals = draft_proposals(draft, now);
    }
    let scenario = request
        .scenario
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    if scenario.contains("without_new_hires")
        || scenario.contains("no_new_hires")
        || scenario.contains("sem novas")
    {
        if request.published_target.is_none() {
            request.published_target = draft
                .revenue
                .absolute_target
                .as_ref()
                .map(|value| value.amount.clone())
                .filter(|amount| amount != "restricted");
        }
        if request.preserved_commitment_ids.is_empty() {
            request.preserved_commitment_ids =
                draft.objectives.iter().map(|objective| objective.id).collect();
        }
        if request.preserved_ongoing_work_keys.is_empty() {
            request.preserved_ongoing_work_keys = draft
                .work_items
                .iter()
                .map(|item| item.item_key.clone())
                .collect();
        }
    }
    add_draft_drill_downs(request, draft);
}

pub(super) fn apply_report_to_draft(draft: &mut GrowthPlanDraft, report: &ReconcileReport) {
    draft.reconcile = Some(report.clone());
    draft.updated_at = Utc::now();
}
