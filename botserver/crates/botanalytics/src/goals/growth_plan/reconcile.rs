//! Reconciles actual revenue with the growth plan and proposes corrective work
//! by department (#4300). Actuals, forecasts and proposals stay distinct; task
//! completion never credits revenue.

use super::money::{
    format_minor, format_percent, growth_rate_percent, money_value, normalize_currency,
    parse_money_minor, percent_reached, reconcile_revenue_events, round_decimal_places,
    source_freshness, EventTotals, MoneyRuleError,
};
use super::types::*;
use bigdecimal::BigDecimal;
use std::str::FromStr;

fn required_minor(raw: Option<&str>, currency: &str, field: &str) -> Result<i64, GrowthPlanError> {
    let value = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| GrowthPlanError::validation("missing_revenue_value", field))?;
    parse_money_minor(value, currency)
        .map_err(|_| GrowthPlanError::validation("invalid_money", field))
}

fn amount_string(minor: i64, currency: &str, restricted: bool) -> String {
    if restricted {
        "restricted".to_string()
    } else {
        format_minor(minor, currency)
    }
}

fn component_reconciliation(
    request: &ReconcileRequest,
    corrected_actual_minor: i64,
    currency: &str,
    events: &EventTotals,
    restricted: bool,
) -> ComponentReconciliation {
    let mut components = request.actual_components.clone();
    let mut seen = std::collections::HashSet::new();
    let mut mutually_exclusive = true;
    let mut component_total: i64 = 0;
    for component in components.iter_mut() {
        let key = format!("{}:{}", component.component_key, component.unit_id.map(|id| id.to_string()).unwrap_or_default());
        if !seen.insert(key.clone()) {
            mutually_exclusive = false;
            component.mutually_exclusive = false;
        }
        if let Ok(minor) = parse_money_minor(&component.amount, currency) {
            component_total = component_total.saturating_add(minor);
        }
        if restricted {
            component.amount = "restricted".to_string();
            component.evidence_ids.clear();
        }
    }
    let unattributed = corrected_actual_minor.saturating_sub(component_total);
    let mut supporting = request.supporting_indicators.clone();
    if restricted {
        for indicator in supporting.iter_mut() {
            indicator.value = "restricted".to_string();
            indicator.source = None;
        }
    }
    ComponentReconciliation {
        components,
        component_total: amount_string(component_total, currency, restricted),
        finance_total: amount_string(corrected_actual_minor, currency, restricted),
        unattributed_difference: amount_string(unattributed, currency, restricted),
        unattributed_explanation: if unattributed == 0 {
            None
        } else {
            Some(format!(
                "Finance total and component attribution differ by {} {}; requires reconciliation, never silently forced to zero",
                format_minor(unattributed, currency),
                currency
            ))
        },
        refunds: amount_string(events.refunds_minor, currency, restricted),
        reversals: amount_string(events.reversals_minor, currency, restricted),
        duplicate_events_ignored: events.duplicate_ids_ignored.clone(),
        duplicate_events_count: events.duplicate_ids_ignored.len(),
        supporting_indicators: supporting,
        mutually_exclusive,
    }
}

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
    } else if let Some(actual) = actual_minor {
        actual.saturating_add(totals.total_minor)
    } else {
        totals.total_minor
    };
    Ok((corrected, totals))
}

pub fn build_reconcile_report(
    request: &ReconcileRequest,
    draft_id: Option<Uuid>,
    now: chrono::DateTime<Utc>,
) -> Result<ReconcileReport, GrowthPlanError> {
    let currency = normalize_currency(request.currency.as_deref().unwrap_or("BRL"));
    let restricted = request.restricted_finance.unwrap_or(false)
        || request
            .actor_role
            .as_deref()
            .map(|role| matches!(role, "restricted_manager" | "restricted_viewer"))
            .unwrap_or(false)
        || request
            .actor_role
            .as_deref()
            .map(|role| matches!(role, "read_only_observer" | "observer"))
            .unwrap_or(false);
    let baseline_minor = parse_money_minor(
        request.baseline.as_deref().unwrap_or(""),
        &currency,
    );
    let actual_supplied = request
        .actual
        .as_deref()
        .and_then(|raw| parse_money_minor(raw, &currency).ok());
    let (actual_minor, event_totals) = match corrected_actual(actual_supplied, &request.events, &currency) {
        Ok(value) => value,
        Err(error) => {
            return Err(GrowthPlanError::validation(
                &error.to_string(),
                "events",
            ))
        }
    };
    let actual_minor = actual_supplied
        .map(|_| actual_minor)
        .unwrap_or(actual_minor);
    let target_minor = required_minor(request.target.as_deref(), &currency, "target")?;
    let partial = request.partial_period.unwrap_or(false);
    let comparable_base_minor = if partial {
        request
            .prior_year_comparable_amount
            .as_deref()
            .and_then(|raw| parse_money_minor(raw, &currency).ok())
            .or_else(|| baseline_minor.clone().ok())
    } else {
        baseline_minor
            .clone()
            .or_else(|| {
                request
                    .baseline_comparable
                    .as_deref()
                    .and_then(|raw| parse_money_minor(raw, &currency).ok())
            })
    };
    let base_minor = comparable_base_minor
        .or_else(|| request.baseline_comparable.as_deref().and_then(|raw| parse_money_minor(raw, &currency).ok()))
        .ok_or_else(|| GrowthPlanError::validation("missing_baseline", "baseline"))?;
    let growth = growth_rate_percent(base_minor, actual_minor);
    let ambition = target_minor.saturating_sub(base_minor).max(0);
    let reached = actual_minor.saturating_sub(base_minor);
    let reached_percent = percent_reached(ambition, reached);
    let remaining = target_minor.saturating_sub(actual_minor).max(0);

    let phase_expected = request
        .phased_plan
        .last()
        .map(|point| point.expected_target.clone());
    let progress_vs_phased = phase_expected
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

    let (fresh, stale_warning, last_verified_at) =
        source_freshness(request.source_as_of, now, request.stale_after_hours);
    let mut forecast_assumptions = request
        .forecast
        .as_ref()
        .map(|forecast| forecast.assumptions.clone())
        .unwrap_or_default();
    if partial {
        forecast_assumptions.push(
            "partial period compared against the same elapsed prior-year window".to_string(),
        );
        if request.prior_year_comparable_amount.is_none() {
            forecast_assumptions.push(
                "comparable prior-year elapsed window was not supplied; baseline may be full-period"
                    .to_string(),
            );
        }
    }
    if request.seasonal_quarter.unwrap_or(false) {
        forecast_assumptions.push(
            request
                .seasonality_assumption
                .clone()
                .unwrap_or_else(|| {
                    "seasonal quarter: do not annualize one quarter without a seasonal assumption"
                        .to_string()
                }),
        );
    }
    let forecast_amount = request
        .forecast
        .as_ref()
        .map(|forecast| forecast.forecast_amount.clone())
        .or_else(|| {
            if partial {
                request
                    .elapsed_fraction
                    .as_deref()
                    .and_then(|raw| BigDecimal::from_str(&raw.replace(',', ".")).ok())
                    .filter(|fraction| *fraction > BigDecimal::from(0))
                    .map(|fraction| {
                        let projected = BigDecimal::from(actual_minor) / fraction;
                        format_minor(
                            super::money::round_bigdecimal_minor(&projected, &currency)
                                .unwrap_or(actual_minor),
                            &currency,
                        )
                    })
            } else {
                None
            }
        });

    let components = component_reconciliation(
        request,
        actual_minor,
        &currency,
        &event_totals,
        restricted,
    );

    let blockers: Vec<BlockerHypothesis> = request
        .blockers
        .iter()
        .cloned()
        .map(|mut blocker| {
            blocker.is_hypothesis = true;
            blocker.label = if blocker.label.trim().is_empty() {
                "hypothesis".to_string()
            } else {
                blocker.label.clone()
            };
            blocker
        })
        .collect();
    let corrective_proposals: Vec<CorrectiveProposal> = request
        .corrective_proposals
        .iter()
        .cloned()
        .map(|mut proposal| {
            proposal.requires_approval = true;
            proposal.automatically_sends_reminders = false;
            proposal.automatically_rewrites_targets = false;
            if proposal.status.trim().is_empty() {
                proposal.status = "proposed".to_string();
            }
            proposal
        })
        .collect();

    let scenario_comparison = if request
        .scenario
        .as_deref()
        .map(|scenario| scenario.contains("without_new_hires") || scenario.contains("sem novas"))
        .unwrap_or(false)
    {
        let published = request
            .published_target
            .as_deref()
            .and_then(|raw| parse_money_minor(raw, &currency).ok())
            .unwrap_or(target_minor);
        let revised = request
            .revised_target
            .as_deref()
            .and_then(|raw| parse_money_minor(raw, &currency).ok())
            .unwrap_or(target_minor);
        let revised_delta = revised.saturating_sub(base_minor).max(0);
        let gap = target_minor.saturating_sub(revised).max(0);
        let mut unresolved_gaps = Vec::new();
        if gap > 0 {
            unresolved_gaps.push(ContributionGap {
                reason: "scenario_preserves_approved_commitments".to_string(),
                amount: Some(format_minor(gap, &currency)),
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
            published_delta: amount_string(published.saturating_sub(base_minor).max(0), &currency, restricted),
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
    if restricted {
        for row in drill_downs.iter_mut() {
            if row.detail.to_ascii_lowercase().contains("invoice")
                || row.detail.to_ascii_lowercase().contains("finance")
            {
                row.detail = "financial_detail_restricted".to_string();
            }
        }
    }

    let actual_text = amount_string(actual_minor, &currency, restricted);
    let base_text = amount_string(base_minor, &currency, restricted);
    let target_text = amount_string(target_minor, &currency, restricted);
    Ok(ReconcileReport {
        draft_id,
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
        forecast: forecast_amount,
        forecast_assumptions,
        partial_period: partial,
        elapsed_window_comparison: partial && request.prior_year_comparable_amount.is_some(),
        component_reconciliation: components,
        blockers,
        corrective_proposals,
        scenario_comparison,
        actuals_distinct_from_forecast: true,
        tasks_completed_do_not_credit_revenue: true,
        restricted_finance_hidden: restricted,
        drill_downs,
        generated_at: now,
    })
}

/// Helpers used by the read-only revenue question route.
pub fn read_only_revenue_answer(
    query: &RevenueQuery,
    _now: chrono::DateTime<Utc>,
) -> RevenueReadResponse {
    let currency = normalize_currency(query.currency.as_deref().unwrap_or("BRL"));
    let metric = super::money::canonical_metric(query.metric.as_deref());
    let baseline = query
        .baseline_amount
        .as_deref()
        .and_then(|raw| parse_money_minor(raw, &currency).ok())
        .map(|minor| money_value(minor, &currency));
    let actual = query
        .actual_amount
        .as_deref()
        .and_then(|raw| parse_money_minor(raw, &currency).ok())
        .map(|minor| money_value(minor, &currency));
    let mut unresolved = Vec::new();
    if baseline.is_none() && actual.is_none() {
        unresolved.push(UnresolvedInput {
            field: "revenue".to_string(),
            reason: "no_authorized_revenue_source".to_string(),
            material: true,
            question: "Connect a revenue source or confirm the period and metric; no value was invented."
                .to_string(),
            provisional_allowed: true,
        });
    }
    RevenueReadResponse {
        read_only: true,
        wrote_records: 0,
        question: query
            .question
            .clone()
            .unwrap_or_else(|| "quanto faturamos?".to_string()),
        metric,
        period: query.period.clone(),
        currency: Some(currency),
        baseline,
        actual,
        unresolved,
        deep_link: "app://goals?tab=growth-plan&mode=read-only".to_string(),
    }
}
