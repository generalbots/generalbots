//! Actual-revenue component reconciliation (#4300). Only revenue-bearing
//! components count toward the finance total; pipeline, conversion, retention
//! and other supporting indicators stay separate.

use super::money::{format_minor, parse_money_minor, EventTotals};
use super::types::*;
use std::collections::BTreeMap;

pub(super) fn amount_string(minor: i64, currency: &str, restricted: bool) -> String {
    if restricted {
        "restricted".to_string()
    } else {
        format_minor(minor, currency)
    }
}

pub(super) fn component_reconciliation(
    request: &ReconcileRequest,
    corrected_actual_minor: i64,
    currency: &str,
    events: &EventTotals,
    restricted: bool,
) -> ComponentReconciliation {
    let mut components = request.actual_components.clone();
    let mut identities: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut component_total: i64 = 0;
    let mut supporting = request.supporting_indicators.clone();
    let mut supporting_keys: std::collections::BTreeSet<String> = supporting
        .iter()
        .map(|indicator| indicator.key.clone())
        .collect();
    for indicator in supporting.iter_mut() {
        indicator.counts_toward_revenue = false;
        if restricted {
            indicator.value = "restricted".to_string();
            indicator.source = None;
        }
    }
    for (index, component) in components.iter_mut().enumerate() {
        identities
            .entry(component.component_key.trim().to_string())
            .or_default()
            .push(index);
        let parsed = parse_money_minor(&component.amount, currency).ok();
        if component.kind.counts_toward_revenue() {
            if let Some(minor) = parsed {
                component_total = component_total.saturating_add(minor);
            }
        } else if supporting_keys.insert(component.component_key.clone()) {
            supporting.push(SupportingIndicator {
                key: component.component_key.clone(),
                label: component
                    .unit_name
                    .clone()
                    .unwrap_or_else(|| component.component_key.clone()),
                value: if restricted {
                    "restricted".to_string()
                } else {
                    component.amount.clone()
                },
                source: component.evidence_ids.first().cloned(),
                counts_toward_revenue: false,
            });
        }
        if restricted {
            component.amount = "restricted".to_string();
            component.evidence_ids.clear();
        }
    }
    let mut mutually_exclusive = true;
    for indices in identities.values() {
        if indices.len() > 1 {
            mutually_exclusive = false;
            for index in indices {
                if let Some(component) = components.get_mut(*index) {
                    component.mutually_exclusive = false;
                }
            }
        }
    }
    let unattributed = corrected_actual_minor.saturating_sub(component_total);
    let mut event_explanations = Vec::new();
    if !events.duplicate_ids_ignored.is_empty() {
        event_explanations.push(format!(
            "{} duplicate source event id(s) ignored by idempotency key: {}",
            events.duplicate_ids_ignored.len(),
            events.duplicate_ids_ignored.join(", ")
        ));
    }
    if events.refunds_minor != 0 {
        event_explanations.push(if restricted {
            "refunds and credit notes applied to actual revenue; amount restricted".to_string()
        } else {
            format!(
                "refunds and credit notes of {} {} applied to actual revenue",
                format_minor(events.refunds_minor, currency),
                currency
            )
        });
    }
    if events.reversals_minor != 0 {
        event_explanations.push(if restricted {
            "reversals applied to actual revenue; amount restricted".to_string()
        } else {
            format!(
                "reversals of {} {} applied to actual revenue",
                format_minor(events.reversals_minor, currency),
                currency
            )
        });
    }
    let unattributed_explanation = if unattributed == 0 {
        None
    } else if restricted {
        Some("attribution difference hidden; financial detail restricted".to_string())
    } else {
        Some(format!(
            "Finance total and component attribution differ by {} {}; requires reconciliation, never silently forced to zero",
            format_minor(unattributed, currency),
            currency
        ))
    };
    ComponentReconciliation {
        components,
        component_total: amount_string(component_total, currency, restricted),
        finance_total: amount_string(corrected_actual_minor, currency, restricted),
        unattributed_difference: amount_string(unattributed, currency, restricted),
        unattributed_explanation,
        refunds: amount_string(events.refunds_minor, currency, restricted),
        reversals: amount_string(events.reversals_minor, currency, restricted),
        duplicate_events_ignored: events.duplicate_ids_ignored.clone(),
        duplicate_events_count: events.duplicate_ids_ignored.len(),
        event_explanations,
        supporting_indicators: supporting,
        mutually_exclusive,
    }
}
