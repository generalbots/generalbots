//! Validation, phase selection and proposal normalization rules for #4300.

use super::money::parse_money_minor;
use super::types::*;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use std::str::FromStr;

pub(super) fn required_minor(
    raw: Option<&str>,
    currency: &str,
    field: &str,
) -> Result<i64, GrowthPlanError> {
    let value = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| GrowthPlanError::validation("missing_revenue_value", field))?;
    parse_money_minor(value, currency)
        .map_err(|_| GrowthPlanError::validation("invalid_money", field))
}

pub(super) fn optional_minor(
    raw: Option<&str>,
    currency: &str,
    field: &str,
) -> Result<Option<i64>, GrowthPlanError> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    parse_money_minor(value, currency)
        .map(Some)
        .map_err(|_| GrowthPlanError::validation("invalid_money", field))
}

pub(super) fn select_phase_expected(
    phases: &[PhasePoint],
    elapsed_fraction: Option<&str>,
) -> Option<String> {
    if phases.is_empty() {
        return None;
    }
    if let Some(target) =
        elapsed_fraction.and_then(|raw| BigDecimal::from_str(&raw.replace(',', ".")).ok())
    {
        let mut best: Option<(usize, BigDecimal)> = None;
        for (index, point) in phases.iter().enumerate() {
            let Some(fraction) = point
                .elapsed_fraction
                .as_deref()
                .and_then(|raw| BigDecimal::from_str(&raw.replace(',', ".")).ok())
            else {
                continue;
            };
            if fraction <= target
                && best
                    .as_ref()
                    .map(|(_, current)| fraction > *current)
                    .unwrap_or(true)
            {
                best = Some((index, fraction));
            }
        }
        if let Some((index, _)) = best {
            if let Some(point) = phases.get(index) {
                let expected = point.expected_target.trim();
                if !expected.is_empty() {
                    return Some(expected.to_string());
                }
            }
        }
    }
    // Never substitute a later milestone when the first dated phase is still ahead.
    if phases.iter().any(|point| point.elapsed_fraction.is_some()) {
        return None;
    }
    phases.iter().rev().find_map(|point| {
        let expected = point.expected_target.trim();
        if expected.is_empty() {
            None
        } else {
            Some(expected.to_string())
        }
    })
}

pub(super) fn hypothesis_label(current: &str) -> String {
    let trimmed = current.trim();
    if trimmed.is_empty() {
        "hypothesis".to_string()
    } else if trimmed.to_ascii_lowercase().contains("hypothesis") {
        trimmed.to_string()
    } else {
        format!("hypothesis: {trimmed}")
    }
}

pub(super) fn is_financial_detail(value: &str) -> bool {
    let lowered = value.to_ascii_lowercase();
    [
        "invoice",
        "finance",
        "refund",
        "reversal",
        "credit note",
        "ledger",
        "balance",
        "target ",
        "brl",
        "usd",
        "eur",
        "r$",
        "amount",
        "revenue",
    ]
    .iter()
    .any(|word| lowered.contains(word))
}

pub(super) fn normalize_proposals(
    proposals: &[CorrectiveProposal],
    now: DateTime<Utc>,
    restricted: bool,
) -> Vec<CorrectiveProposal> {
    let today = now.date_naive();
    proposals
        .iter()
        .cloned()
        .map(|mut proposal| {
            proposal.requires_approval = true;
            proposal.automatically_sends_reminders = false;
            proposal.automatically_rewrites_targets = false;
            let status = proposal.status.trim().to_ascii_lowercase();
            proposal.status = if status.is_empty() {
                "proposed".to_string()
            } else {
                status
            };
            if proposal.start_date.is_none() {
                proposal.start_date = Some(today);
                proposal.assumptions.push(
                    "start date defaulted to reconciliation date; confirm before approval".to_string(),
                );
            }
            if proposal.deadline.is_none() {
                proposal.deadline = Some(today + chrono::Duration::days(7));
                proposal.assumptions.push(
                    "deadline defaulted to seven days after reconciliation; confirm before approval"
                        .to_string(),
                );
            }
            if let Some(key) = proposal
                .reuses_existing_action_key
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                proposal.assumptions.push(format!(
                    "reuses existing action {key}; no duplicate action is created"
                ));
            }
            if restricted {
                proposal.projected_benefit = "restricted".to_string();
                proposal.cost = "restricted".to_string();
            }
            proposal
        })
        .collect()
}
