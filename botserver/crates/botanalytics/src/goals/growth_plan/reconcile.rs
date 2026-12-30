//! Reconciles actual revenue with the growth plan and proposes corrective work
//! by department (#4300). Actuals, forecasts and proposals stay distinct; task
//! completion never credits revenue.

use super::money::{
    format_minor, format_percent, growth_rate_percent, normalize_currency, parse_money_minor,
    percent_reached, reconcile_revenue_events, round_decimal_places, source_freshness, EventTotals,
    MoneyRuleError,
};
use super::reconcile_components::{amount_string, component_reconciliation};
use super::reconcile_rules::{
    hypothesis_label, is_financial_detail, normalize_proposals, optional_minor, required_minor,
    select_phase_expected,
};
use super::types::*;
use bigdecimal::{BigDecimal, ToPrimitive};
use chrono::{DateTime, Utc};
use std::str::FromStr;
use uuid::Uuid;

/// Applies credit notes/refunds to the supplied actual when no full invoice
/// ledger is present, or totals the ledger when invoices are present. Repeated
/// event ids are counted exactly once.
pub fn corrected_actual(
    actual_minor: Option<i64>,
    events: &[RevenueEvent],
    currency: &str,
) -> Result<(i64, EventTotals), MoneyRuleError> {
    let totals = reconcile_revenue_events(events, currency)?;
    let has_invoice = events
        .iter()
        .any(|event| event.kind == RevenueEventKind::Invoice);
    let corrected = if has_invoice {
        totals.total_minor
    } else {
        actual_minor
            .ok_or_else(|| MoneyRuleError::InvalidAmount("missing actual".into()))?
            .checked_add(totals.total_minor)
            .ok_or_else(|| MoneyRuleError::InvalidAmount("actual overflow".into()))?
    };
    Ok((corrected, totals))
}

pub fn build_reconcile_report(
    request: &ReconcileRequest,
    draft_id: Option<Uuid>,
    now: DateTime<Utc>,
) -> Result<ReconcileReport, GrowthPlanError> {
    let currency = normalize_currency(request.currency.as_deref().unwrap_or("BRL"));
    let restricted = request.restricted_finance.unwrap_or(false)
        || request
            .actor_role
            .as_deref()
            .map(|role| {
                matches!(
                    role.trim().to_ascii_lowercase().as_str(),
                    "viewer" | "restricted_manager"
                        | "restricted_viewer"
                        | "read_only_observer"
                        | "observer"
                )
            })
            .unwrap_or(false);
    let baseline_minor = optional_minor(request.baseline.as_deref(), &currency, "baseline")?;
    let actual_supplied = optional_minor(request.actual.as_deref(), &currency, "actual")?;
    if actual_supplied.is_none()
        && !request.events.iter().any(|event| event.kind == RevenueEventKind::Invoice)
    {
        return Err(GrowthPlanError::validation("missing_revenue_value", "actual"));
    }
    let (actual_minor, event_totals) =
        corrected_actual(actual_supplied, &request.events, &currency)
            .map_err(|error| GrowthPlanError::validation(&error.to_string(), "events"))?;
    let target_minor = required_minor(request.target.as_deref(), &currency, "target")?;
    let partial = request.partial_period.unwrap_or(false);
    let base_minor = if partial {
        let comparable = request
            .prior_year_comparable_amount
            .as_deref()
            .or(request.baseline_comparable.as_deref())
            .or(request.previous_actual.as_deref());
        optional_minor(comparable, &currency, "prior_year_comparable_amount")?.ok_or_else(|| {
            GrowthPlanError::validation(
                "missing_comparable_prior_year_window",
                "prior_year_comparable_amount",
            )
        })?
    } else {
        match baseline_minor {
            Some(value) => value,
            None => optional_minor(
                request.baseline_comparable.as_deref().or(request.previous_actual.as_deref()),
                &currency,
                "baseline_comparable",
            )?
            .ok_or_else(|| GrowthPlanError::validation("missing_baseline", "baseline"))?,
        }
    };
    if base_minor <= 0 || baseline_minor.is_some_and(|value| value <= 0) {
        return Err(GrowthPlanError::validation("absolute_target_required", "baseline"));
    }
    let growth = growth_rate_percent(base_minor, actual_minor);
    // The elapsed prior-year window is only the comparator for measured growth.
    let annual_base = if partial {
        baseline_minor.ok_or_else(|| GrowthPlanError::validation("missing_baseline", "baseline"))?
    } else {
        base_minor
    };
    let ambition = target_minor.saturating_sub(annual_base).max(0);
    let reached = actual_minor.saturating_sub(base_minor);
    let reached_percent = percent_reached(ambition, reached);
    let remaining = target_minor.saturating_sub(actual_minor).max(0);

    let phase_expected_raw = select_phase_expected(
        &request.phased_plan,
        request.elapsed_fraction.as_deref().or(if partial { None } else { Some("1") }),
    );
    let progress_vs_phased = phase_expected_raw
        .as_deref()
        .and_then(|raw| parse_money_minor(raw, &currency).ok())
        .map(|expected| {
            if expected <= 0 {
                "0".to_string()
            } else {
                format_percent(&round_decimal_places(
                    &(BigDecimal::from(actual_minor) * BigDecimal::from(100)
                        / BigDecimal::from(expected)),
                    2,
                ))
            }
        });
    let phase_expected = phase_expected_raw.map(|raw| {
        if restricted {
            "restricted".to_string()
        } else {
            raw
        }
    });

    let (fresh, stale_warning, last_verified_at) =
        source_freshness(request.source_as_of, now, request.stale_after_hours);
    let mut forecast_assumptions = request
        .forecast
        .as_ref()
        .map(|forecast| forecast.assumptions.clone())
        .unwrap_or_default();
    if request.forecast.is_some() && forecast_assumptions.is_empty() {
        forecast_assumptions.push(
            "forecast assumptions were not supplied; treat the forecast as an estimate, not received revenue"
                .to_string(),
        );
    }
    if partial {
        forecast_assumptions.push(
            "partial period compared against the same elapsed prior-year window".to_string(),
        );
    }
    let seasonal_note = request
        .seasonality_assumption
        .clone()
        .or_else(|| {
            request
                .forecast
                .as_ref()
                .and_then(|forecast| forecast.seasonal_note.clone())
        })
        .unwrap_or_else(|| {
            "seasonal quarter: do not annualize one quarter without a seasonal assumption"
                .to_string()
        });
    let seasonal = request.seasonal_quarter.unwrap_or(false)
        || request.seasonality_assumption.as_deref().is_some_and(|note| !note.trim().is_empty())
        || request
            .forecast
            .as_ref()
            .map(|forecast| forecast.seasonal)
            .unwrap_or(false);
    if seasonal && !forecast_assumptions.contains(&seasonal_note) {
        forecast_assumptions.push(seasonal_note);
    }
    let elapsed_fraction = request
        .elapsed_fraction
        .as_deref()
        .and_then(|raw| BigDecimal::from_str(&raw.replace(',', ".")).ok())
        .filter(|fraction| *fraction > BigDecimal::from(0) && *fraction <= BigDecimal::from(1));
    let mut forecast_amount = request
        .forecast
        .as_ref()
        .map(|forecast| forecast.forecast_amount.trim().to_string())
        .filter(|amount| !amount.is_empty());
    if forecast_amount.is_none() && partial {
        if seasonal {
            forecast_assumptions.push(
                "seasonal forecast unavailable: provide a seasonally adjusted forecast".to_string(),
            );
        } else if let Some(fraction) = elapsed_fraction.as_ref() {
            let projected = BigDecimal::from(actual_minor) / fraction;
            // The quotient is already in minor units.
            let rounded = round_decimal_places(&projected, 0).to_i64().ok_or_else(|| {
                GrowthPlanError::validation("invalid_money", "forecast")
            })?;
            forecast_amount = Some(format_minor(rounded, &currency));
            forecast_assumptions.push(format!(
                "annualized from partial period using elapsed fraction {}; estimate, not received revenue",
                request.elapsed_fraction.clone().unwrap_or_default()
            ));
        } else {
            forecast_assumptions.push(
                "annual forecast unavailable: provide elapsed_fraction, a forecast amount or the seasonal assumption"
                    .to_string(),
            );
        }
    }
    if forecast_amount.is_some() {
        forecast_assumptions.push(
            "forecast is a projection, not received revenue; actual revenue is reported separately"
                .to_string(),
        );
    }
    if restricted {
        forecast_assumptions.clear();
    }
    let forecast = forecast_amount.map(|raw| {
        if restricted {
            "restricted".to_string()
        } else {
            raw
        }
    });

    let components = component_reconciliation(
        request,
        actual_minor,
        &currency,
        &event_totals,
        restricted,
    );
    let mut blockers: Vec<BlockerHypothesis> = request
        .blockers
        .iter()
        .cloned()
        .map(|mut blocker| {
            blocker.is_hypothesis = true;
            blocker.label = hypothesis_label(&blocker.label);
            blocker
        })
        .collect();
    let corrective_proposals = normalize_proposals(&request.corrective_proposals, now, restricted);
    let accepted_changes = corrective_proposals
        .iter()
        .filter(|proposal| matches!(proposal.status.as_str(), "accepted" | "approved"))
        .cloned()
        .collect();

    let scenario_requested = request
        .scenario
        .as_deref()
        .map(|scenario| {
            let lowered = scenario.to_ascii_lowercase();
            lowered.contains("without_new_hires")
                || lowered.contains("no_new_hires")
                || lowered.contains("sem novas")
        })
        .unwrap_or(false);
    let scenario_comparison = if scenario_requested {
        let published = optional_minor(
            request.published_target.as_deref(),
            &currency,
            "published_target",
        )?
        .unwrap_or(target_minor);
        let revised = optional_minor(
            request.revised_target.as_deref(),
            &currency,
            "revised_target",
        )?
        .unwrap_or(target_minor);
        let revised_delta = revised.saturating_sub(annual_base).max(0);
        let gap = published.saturating_sub(revised).max(0);
        let mut unresolved_gaps = Vec::new();
        if gap > 0 {
            unresolved_gaps.push(ContributionGap {
                reason: "scenario_preserves_approved_commitments".to_string(),
                amount: Some(amount_string(gap, &currency, restricted)),
                unit_ids: Vec::new(),
                item_keys: Vec::new(),
                question: Some(
                    "Closing this gap without new hires requires reprioritizing existing capacity or scope; approve a change before the next review."
                        .to_string(),
                ),
            });
        }
        Some(ScenarioComparison {
            scenario: "without_new_hires".to_string(),
            published_target: amount_string(published, &currency, restricted),
            revised_target: amount_string(revised, &currency, restricted),
            published_delta: amount_string(
                published.saturating_sub(annual_base).max(0),
                &currency,
                restricted,
            ),
            revised_delta: amount_string(revised_delta, &currency, restricted),
            gap: amount_string(gap, &currency, restricted),
            preserved_commitment_ids: request.preserved_commitment_ids.clone(),
            preserved_actuals: amount_string(actual_minor, &currency, restricted),
            preserved_ongoing_work_keys: request.preserved_ongoing_work_keys.clone(),
            infeasible: gap > 0 || revised < published,
            unresolved_gaps,
            linked_review_key: format!(
                "review:next:{}",
                request.period.clone().unwrap_or_else(|| "current".to_string())
            ),
        })
    } else {
        None
    };

    let mut drill_downs = request.drill_downs.clone();
    for blocker in &blockers {
        if drill_downs.iter().any(|row| row.item_key == blocker.id) {
            continue;
        }
        let owner = blocker
            .owner_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "unassigned".to_string());
        let evidence = if blocker.evidence.is_empty() {
            "no evidence attached".to_string()
        } else {
            blocker.evidence.join(", ")
        };
        drill_downs.push(ReviewDiffRow {
            app: if blocker.task_id.is_some() {
                "tasks".to_string()
            } else {
                "goals".to_string()
            },
            item_key: blocker.id.clone(),
            action: "blocked_hypothesis".to_string(),
            title: blocker.description.clone(),
            detail: format!("hypothesis; owner {owner}; evidence {evidence}"),
            linked_id: blocker.task_id.or(blocker.project_id).or(blocker.owner_id),
            drill_down: blocker
                .task_id
                .map(|id| format!("tasks:{id}"))
                .or_else(|| blocker.project_id.map(|id| format!("project:{id}")))
                .unwrap_or_else(|| "goals:reconcile".to_string()),
            included: true,
        });
    }
    if restricted {
        for row in drill_downs.iter_mut() {
            if is_financial_detail(&row.detail) || is_financial_detail(&row.title) {
                row.detail = "financial_detail_restricted".to_string();
                row.title = "restricted".to_string();
            }
        }
        for blocker in blockers.iter_mut() {
            if is_financial_detail(&blocker.description) {
                blocker.description = "financial_detail_restricted".to_string();
            }
            blocker.evidence = blocker
                .evidence
                .iter()
                .map(|item| {
                    if is_financial_detail(item) {
                        "restricted".to_string()
                    } else {
                        item.clone()
                    }
                })
                .collect();
        }
    }

    let actual_text = amount_string(actual_minor, &currency, restricted);
    let base_text = amount_string(base_minor, &currency, restricted);
    let target_text = amount_string(target_minor, &currency, restricted);
    Ok(ReconcileReport {
        draft_id: draft_id.or(request.draft_id),
        period: request.period.clone().unwrap_or_else(|| "current".to_string()),
        currency: currency.clone(),
        actual_revenue: actual_text,
        comparable_prior_period: base_text,
        growth_rate_percent: format_percent(&growth),
        annual_target: target_text,
        incremental_ambition: amount_string(ambition, &currency, restricted),
        incremental_reached: amount_string(reached, &currency, restricted),
        incremental_reached_percent: format_percent(&reached_percent),
        remaining_gap: amount_string(remaining, &currency, restricted),
        progress_vs_phased_plan: progress_vs_phased,
        phase_expected,
        source_fresh: fresh,
        stale_warning,
        last_verified_at,
        forecast,
        forecast_assumptions,
        partial_period: partial,
        elapsed_window_comparison: partial,
        component_reconciliation: components,
        blockers,
        corrective_proposals,
        accepted_changes,
        scenario_comparison,
        actuals_distinct_from_forecast: true,
        tasks_completed_do_not_credit_revenue: true,
        restricted_finance_hidden: restricted,
        drill_downs,
        generated_at: now,
    })
}

/// A decision changes only the saved proposal, never the measurement snapshot.
pub(super) fn decide_proposal(
    saved: Option<&ReconcileReport>,
    decision: &ProposalDecision,
) -> Result<ReconcileReport, GrowthPlanError> {
    let mut report = saved
        .filter(|report| report.generated_at == decision.report_generated_at)
        .cloned()
        .ok_or_else(|| GrowthPlanError::validation("stale_report", "proposal_decision"))?;
    let proposal = report.corrective_proposals.iter_mut()
        .find(|proposal| proposal.id == decision.id)
        .ok_or_else(|| GrowthPlanError::validation("unknown_proposal", "proposal_decision"))?;
    if !matches!(decision.status.as_str(), "accepted" | "rejected")
        || (proposal.status != "proposed" && proposal.status != decision.status)
    {
        return Err(GrowthPlanError::validation("invalid_decision", "proposal_decision"));
    }
    proposal.status.clone_from(&decision.status);
    report.accepted_changes = report.corrective_proposals.iter()
        .filter(|proposal| matches!(proposal.status.as_str(), "accepted" | "approved"))
        .cloned()
        .collect();
    Ok(report)
}

#[cfg(test)]
#[path = "reconcile_tests.rs"]
mod tests;
