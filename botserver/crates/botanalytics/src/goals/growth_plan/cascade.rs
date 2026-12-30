//! Cascades one revenue target into accountable department objectives without
//! double counting (#4295). Real organization units and their leads are the
//! only source of departments and owners; a missing lead is flagged, never
//! invented.

use super::money::{
    format_minor, normalize_currency, parse_money_minor,
};
use super::types::*;
use super::{OrgUnitMemberRecord, OrgUnitRecord};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

pub fn stable_item_id(plan_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(&plan_id, key.as_bytes())
}

#[derive(Debug, Clone, Default)]
pub struct UnitBuildInput {
    pub units: Vec<OrgUnitRecord>,
    pub members: Vec<OrgUnitMemberRecord>,
    pub member_names: HashMap<Uuid, String>,
    pub restricted_unit_ids: Vec<Uuid>,
    pub detail_unit: Option<String>,
}

fn unit_matches_detail(unit: &OrgUnitRecord, detail: &str) -> bool {
    let wanted = detail.trim().to_ascii_lowercase();
    unit.name.to_ascii_lowercase().contains(&wanted)
        || unit.slug.eq_ignore_ascii_case(&wanted)
        || unit.id.to_string() == wanted
}

pub fn build_org_units(input: &UnitBuildInput) -> Vec<OrgUnitSnapshot> {
    let restricted: HashSet<Uuid> = input.restricted_unit_ids.iter().copied().collect();
    let mut leads: HashMap<Uuid, Uuid> = HashMap::new();
    let mut ordered_members: Vec<&OrgUnitMemberRecord> = input.members.iter().collect();
    ordered_members.sort_by(|left, right| {
        left.unit_id
            .cmp(&right.unit_id)
            .then_with(|| left.user_id.cmp(&right.user_id))
            .then_with(|| left.role.cmp(&right.role))
    });
    for member in ordered_members {
        if member.role.eq_ignore_ascii_case("lead") {
            leads.entry(member.unit_id).or_insert(member.user_id);
        }
    }
    let mut units = input.units.clone();
    units.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.id.cmp(&right.id))
    });
    let detail = input
        .detail_unit
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let detail_roots: HashSet<Uuid> = units
        .iter()
        .filter(|unit| detail.map(|value| unit_matches_detail(unit, value)).unwrap_or(true))
        .map(|unit| unit.id)
        .collect();
    units
        .into_iter()
        .map(|unit| {
            let lead = leads.get(&unit.id).copied();
            let is_restricted = restricted.contains(&unit.id);
            let included = match detail {
                None => !is_restricted,
                Some(_) => {
                    // The detail view includes the matched unit, its ancestors
                    // and its teams; everything else is visibly excluded.
                    detail_roots.contains(&unit.id)
                        || unit
                            .parent_id
                            .map(|parent| detail_roots.contains(&parent))
                            .unwrap_or(false)
                        || units_ancestor(&unit, &detail_roots, &input.units)
                }
            } && !is_restricted;
            OrgUnitSnapshot {
                id: unit.id,
                parent_id: unit.parent_id,
                kind: unit.kind,
                name: unit.name,
                slug: unit.slug,
                lead_user_id: lead,
                lead_name: lead.and_then(|id| input.member_names.get(&id).cloned()),
                manager_missing: lead.is_none(),
                included,
                restricted: is_restricted,
            }
        })
        .collect()
}

fn units_ancestor(
    unit: &OrgUnitRecord,
    roots: &HashSet<Uuid>,
    all: &[OrgUnitRecord],
) -> bool {
    let mut current = unit.parent_id;
    let mut visited = HashSet::new();
    while let Some(parent_id) = current {
        if !visited.insert(parent_id) {
            return false;
        }
        if roots.contains(&parent_id) {
            return true;
        }
        current = all
            .iter()
            .find(|candidate| candidate.id == parent_id)
            .and_then(|candidate| candidate.parent_id);
    }
    false
}

fn department_kind(name: &str) -> Option<&'static str> {
    let lowered = name.to_ascii_lowercase();
    if lowered.contains("sales") || lowered.contains("vendas") || lowered.contains("comercial") {
        Some("incremental")
    } else if lowered.contains("customer success")
        || lowered.contains("sucesso")
        || lowered.contains("expansion")
        || lowered.contains("expans")
    {
        Some("expansion")
    } else if lowered.contains("pricing") || lowered.contains("precifica") || lowered.contains("preço")
        || lowered.contains("precos")
    {
        Some("pricing")
    } else if lowered.contains("marketing") {
        Some("marketing")
    } else if lowered.contains("operations") || lowered.contains("opera") || lowered.contains("ops") {
        Some("operations")
    } else if lowered.contains("finance") || lowered.contains("financ") || lowered.contains("controladoria") {
        Some("finance")
    } else {
        None
    }
}

fn split_minor(delta_minor: i64, numerator: i64, denominator: i64) -> i64 {
    if denominator <= 0 {
        return 0;
    }
    let raw = i128::from(delta_minor) * i128::from(numerator);
    let rounded = if raw >= 0 {
        (raw + i128::from(denominator) / 2) / i128::from(denominator)
    } else {
        (raw - i128::from(denominator) / 2) / i128::from(denominator)
    };
    i64::try_from(rounded).unwrap_or(0)
}

/// Builds contribution hypotheses for the real departments in `units`.
/// Commercial departments get incremental-revenue hypotheses; Marketing and
/// Operations are supporting indicators; Finance owns measurement; anything
/// else stays unallocated until a human defines its contribution.
pub fn propose_contributions(
    plan_id: Uuid,
    units: &[OrgUnitSnapshot],
    delta_minor: Option<i64>,
    currency: &str,
) -> Vec<ContributionComponent> {
    let currency = normalize_currency(currency);
    let departments: Vec<&OrgUnitSnapshot> = units
        .iter()
        .filter(|unit| unit.included && unit.kind == "department")
        .collect();
    let mut components = Vec::new();
    let shared_pipeline_key = "initiative:qualified-pipeline".to_string();
    for unit in departments {
        let kind_name = department_kind(&unit.name);
        let key = format!("contribution:{}", unit.id);
        let owner_id = unit.lead_user_id;
        let (kind, scope, rule, numerator, denominator, supporting_label) = match kind_name {
            Some("incremental") => (
                ContributionKind::IncrementalRevenue,
                "new customers",
                "net incremental revenue from accounts not billed in the baseline; excludes expansion and price effect",
                60_i64, 100_i64, "",
            ),
            Some("expansion") => (
                ContributionKind::IncrementalRevenue,
                "expansion of existing accounts",
                "incremental net revenue from existing accounts, excluding price effect and new logos",
                30_i64, 100_i64, "",
            ),
            Some("pricing") => (
                ContributionKind::IncrementalRevenue,
                "price effect on retained volume, excluding expansion",
                "price change applied to retained baseline volume only; no churn or expansion counted",
                10_i64, 100_i64, "",
            ),
            Some("marketing") => (
                ContributionKind::SupportingIndicator,
                "qualified pipeline and conversion supporting Sales",
                "leading indicator only; pipeline does not count as realized revenue",
                0_i64, 100_i64, "qualified pipeline and conversion supporting Sales",
            ),
            Some("operations") => (
                ContributionKind::SupportingIndicator,
                "delivery capacity and lead time",
                "supporting delivery indicator only; capacity is not a revenue booking",
                0_i64, 100_i64, "delivery capacity and lead time",
            ),
            Some("finance") => (
                ContributionKind::MeasurementOwner,
                "reconciliation and returns controls",
                "owns financial reconciliation, refunds/returns and source freshness; not a revenue contributor",
                0_i64, 100_i64, "reconciliation and returns controls",
            ),
            _ => (
                ContributionKind::SupportingIndicator,
                "contribution not yet assigned",
                "unclassified department; a human must define attribution before it can count toward revenue",
                0_i64, 100_i64, "contribution not yet assigned",
            ),
        };
        let amount = if kind == ContributionKind::IncrementalRevenue {
            delta_minor.map(|delta| format_minor(split_minor(delta, numerator, denominator), &currency))
        } else {
            None
        };
        let scope_text = if kind == ContributionKind::IncrementalRevenue {
            scope.to_string()
        } else {
            supporting_label.to_string()
        };
        let shared_initiative_key = if matches!(kind_name, Some("incremental") | Some("marketing")) {
            Some(shared_pipeline_key.clone())
        } else {
            None
        };
        components.push(ContributionComponent {
            item_key: key,
            unit_id: unit.id,
            unit_name: unit.name.clone(),
            scope: scope_text,
            attribution_rule: rule.to_string(),
            owner_id,
            owner_missing: owner_id.is_none(),
            amount,
            currency: currency.clone(),
            kind,
            mutually_exclusive_group: if kind == ContributionKind::IncrementalRevenue {
                Some(format!("incremental:{}", unit.id))
            } else {
                None
            },
            shared_initiative_key,
            contributor_unit_ids: vec![unit.id],
            evidence: None,
            rationale: if kind == ContributionKind::IncrementalRevenue {
                "editable hypothesis derived from the authorized department tree; confirm against evidence"
                    .to_string()
            } else {
                "supporting responsibility; does not count toward the revenue delta".to_string()
            },
            editable: true,
        });
    }
    // Teams inherit a contribution view only via their department, so their
    // work is never counted twice.
    let team_parents: HashMap<Uuid, Uuid> = units
        .iter()
        .filter(|unit| unit.kind == "team")
        .filter_map(|unit| unit.parent_id.map(|parent| (unit.id, parent)))
        .collect();
    let team_prefix = format!("team:{}", plan_id);
    for unit in units
        .iter()
        .filter(|unit| unit.included && unit.kind == "team")
    {
        if let Some(parent) = team_parents.get(&unit.id) {
            if let Some(component) = components.iter_mut().find(|item| item.unit_id == *parent) {
                if !component.contributor_unit_ids.contains(&unit.id) {
                    component.contributor_unit_ids.push(unit.id);
                    component.evidence = component
                        .evidence
                        .clone()
                        .or_else(|| Some(format!("{team_prefix}:{}", unit.id)));
                }
            }
        }
    }
    components
}

fn normalized_label(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn push_unique_duplicate(
    duplicates: &mut Vec<ContributionGap>,
    seen: &mut HashSet<String>,
    reason: &str,
    amount_minor: i64,
    currency: &str,
    unit_ids: Vec<Uuid>,
    keys: Vec<String>,
    question: &str,
) {
    let mut ordered_keys = keys.clone();
    ordered_keys.sort();
    let signature = format!("{reason}:{}", ordered_keys.join("|"));
    if !seen.insert(signature) {
        return;
    }
    duplicates.push(ContributionGap {
        reason: reason.to_string(),
        amount: Some(format_minor(amount_minor, currency)),
        unit_ids,
        item_keys: keys,
        question: Some(question.to_string()),
    });
}

/// Recomputes gaps, duplicates and over-allocation after any edit. Only
/// `IncrementalRevenue` counts; pipeline, bookings, avoided losses and work
/// completed are reported separately. Every monetary component must carry a
/// defined scope, a mutually exclusive attribution rule and an accountable
/// owner; overlapping scopes, groups or units are flagged instead of counted
/// twice.
pub fn reconcile_contributions(
    target_delta: Option<&str>,
    components: &[ContributionComponent],
    currency: &str,
) -> ContributionReconciliation {
    let currency = normalize_currency(currency);
    let target_raw = target_delta.map(str::trim).filter(|value| !value.is_empty());
    let parsed_target = target_raw.and_then(|raw| parse_money_minor(raw, &currency).ok());
    let approved_minor = parsed_target.unwrap_or(0).max(0);
    let mut allocated_minor: i64 = 0;
    let mut supporting_minor: i64 = 0;
    let mut non_revenue_components = Vec::new();
    let mut duplicate_coverage = Vec::new();
    let mut gaps = Vec::new();
    let mut over_allocations = Vec::new();
    let mut seen_duplicates: HashSet<String> = HashSet::new();
    let mut seen_item_keys: HashSet<String> = HashSet::new();
    let mut group_members: BTreeMap<String, (i64, Vec<String>, Vec<Uuid>)> = BTreeMap::new();
    let mut scope_members: BTreeMap<String, (i64, Vec<String>, Vec<Uuid>)> = BTreeMap::new();
    let mut rule_members: BTreeMap<String, (i64, Vec<String>, Vec<Uuid>)> = BTreeMap::new();
    let mut shared_members: BTreeMap<String, (i64, Vec<String>, Vec<Uuid>)> = BTreeMap::new();
    let mut incremental_by_unit: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
    let mut incremental_keys: Vec<String> = Vec::new();
    let mut all_revenue_keys: Vec<String> = Vec::new();

    if let (Some(raw), None) = (target_raw, parsed_target) {
        gaps.push(ContributionGap {
            reason: "invalid_approved_delta".to_string(),
            amount: None,
            unit_ids: Vec::new(),
            item_keys: Vec::new(),
            question: Some(format!(
                "The approved delta '{raw}' is not a valid {currency} amount; confirm the monetary target before allocating it."
            )),
        });
    }

    for component in components {
        let item_key = component.item_key.trim().to_string();
        let component_key = if item_key.is_empty() {
            format!("component:{}", component.unit_id)
        } else {
            item_key
        };
        if !seen_item_keys.insert(component_key.clone()) {
            push_unique_duplicate(
                &mut duplicate_coverage,
                &mut seen_duplicates,
                "duplicate_component_key",
                0,
                &currency,
                vec![component.unit_id],
                vec![component_key.clone()],
                "The same component key appears more than once; merge the duplicate rows.",
            );
        }
        let raw_amount = component
            .amount
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut amount_minor: i64 = 0;
        match raw_amount.map(|raw| parse_money_minor(raw, &currency)) {
            Some(Ok(value)) if value < 0 => {
                gaps.push(ContributionGap {
                    reason: "negative_component_amount".to_string(),
                    amount: None,
                    unit_ids: vec![component.unit_id],
                    item_keys: vec![component_key.clone()],
                    question: Some(
                        "A monetary contribution cannot be negative; represent avoided losses or refunds with the matching contribution kind."
                            .to_string(),
                    ),
                });
            }
            Some(Ok(value)) => amount_minor = value,
            Some(Err(_)) => {
                gaps.push(ContributionGap {
                    reason: "invalid_component_amount".to_string(),
                    amount: None,
                    unit_ids: vec![component.unit_id],
                    item_keys: vec![component_key.clone()],
                    question: Some(format!(
                        "Provide a valid {currency} amount for this contribution before it counts toward revenue."
                    )),
                });
            }
            None => {}
        }
        if component.kind.counts_toward_revenue() {
            allocated_minor = allocated_minor.saturating_add(amount_minor);
            incremental_keys.push(component_key.clone());
            if component.scope.trim().is_empty() {
                gaps.push(ContributionGap {
                    reason: "missing_scope".to_string(),
                    amount: None,
                    unit_ids: vec![component.unit_id],
                    item_keys: vec![component_key.clone()],
                    question: Some(
                        "Define the monetary scope of this contribution before it counts toward revenue."
                            .to_string(),
                    ),
                });
            }
            if component.attribution_rule.trim().is_empty() {
                gaps.push(ContributionGap {
                    reason: "missing_attribution_rule".to_string(),
                    amount: None,
                    unit_ids: vec![component.unit_id],
                    item_keys: vec![component_key.clone()],
                    question: Some(
                        "Define a mutually exclusive attribution rule for this monetary component."
                            .to_string(),
                    ),
                });
            }
            if component.owner_missing || component.owner_id.is_none() {
                gaps.push(ContributionGap {
                    reason: "missing_accountable_owner".to_string(),
                    amount: None,
                    unit_ids: vec![component.unit_id],
                    item_keys: vec![component_key.clone()],
                    question: Some(
                        "Assign an accountable owner to this monetary contribution before approval."
                            .to_string(),
                    ),
                });
            }
            if raw_amount.is_none() {
                gaps.push(ContributionGap {
                    reason: "missing_component_amount".to_string(),
                    amount: None,
                    unit_ids: vec![component.unit_id],
                    item_keys: vec![component_key.clone()],
                    question: Some(
                        "Define the monetary amount for this incremental-revenue component."
                            .to_string(),
                    ),
                });
            }
            let group = normalized_label(
                component.mutually_exclusive_group.as_deref().unwrap_or(""),
            );
            if !group.is_empty() {
                let entry = group_members
                    .entry(group)
                    .or_insert_with(|| (0, Vec::new(), Vec::new()));
                entry.0 = entry.0.saturating_add(amount_minor);
                entry.1.push(component_key.clone());
                if !entry.2.contains(&component.unit_id) {
                    entry.2.push(component.unit_id);
                }
            }
            let scope = normalized_label(&component.scope);
            if !scope.is_empty() {
                let entry = scope_members
                    .entry(scope)
                    .or_insert_with(|| (0, Vec::new(), Vec::new()));
                entry.0 = entry.0.saturating_add(amount_minor);
                entry.1.push(component_key.clone());
                if !entry.2.contains(&component.unit_id) {
                    entry.2.push(component.unit_id);
                }
            }
            let rule = normalized_label(&component.attribution_rule);
            if !rule.is_empty() {
                let entry = rule_members
                    .entry(rule)
                    .or_insert_with(|| (0, Vec::new(), Vec::new()));
                entry.0 = entry.0.saturating_add(amount_minor);
                entry.1.push(component_key.clone());
                if !entry.2.contains(&component.unit_id) {
                    entry.2.push(component.unit_id);
                }
            }
            if let Some(shared_key) = component
                .shared_initiative_key
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let entry = shared_members
                    .entry(shared_key.to_string())
                    .or_insert_with(|| (0, Vec::new(), Vec::new()));
                entry.0 = entry.0.saturating_add(amount_minor);
                entry.1.push(component_key.clone());
                if !entry.2.contains(&component.unit_id) {
                    entry.2.push(component.unit_id);
                }
            }
            let lowered_rule = component.attribution_rule.to_ascii_lowercase();
            if lowered_rule.contains("all revenue")
                || lowered_rule.contains("all incremental")
                || lowered_rule.contains("todas as receitas")
                || lowered_rule.contains("toda a receita")
            {
                all_revenue_keys.push(component_key.clone());
            }
            incremental_by_unit
                .entry(component.unit_id)
                .or_default()
                .push(component_key.clone());
        } else {
            supporting_minor = supporting_minor.saturating_add(amount_minor);
            let shown_amount = component
                .amount
                .clone()
                .unwrap_or_else(|| {
                    if component.kind == ContributionKind::SupportingIndicator {
                        "indicator".to_string()
                    } else {
                        "not_applicable".to_string()
                    }
                });
            non_revenue_components.push(format!(
                "{}:{} ({})",
                component.unit_name,
                shown_amount,
                component.kind.as_str()
            ));
        }
    }

    // A mutually exclusive group is one attribution pool: several rows claiming
    // the same group or the same scope overlap and are flagged.
    for (_, (amount, keys, unit_ids)) in group_members {
        if keys.len() > 1 {
            push_unique_duplicate(
                &mut duplicate_coverage,
                &mut seen_duplicates,
                "duplicate_coverage_same_group",
                amount,
                &currency,
                unit_ids,
                keys,
                "Two or more components claim the same mutually exclusive attribution group; keep one rule or split the scope.",
            );
        }
    }
    for (_, (amount, keys, unit_ids)) in scope_members {
        if keys.len() > 1 {
            push_unique_duplicate(
                &mut duplicate_coverage,
                &mut seen_duplicates,
                "duplicate_scope",
                amount,
                &currency,
                unit_ids,
                keys,
                "Two or more monetary components claim the same scope; define mutually exclusive attribution or record the shared initiative once.",
            );
        }
    }
    for (_, (amount, keys, unit_ids)) in rule_members {
        if keys.len() > 1 {
            push_unique_duplicate(
                &mut duplicate_coverage,
                &mut seen_duplicates,
                "duplicate_attribution_rule",
                amount,
                &currency,
                unit_ids,
                keys,
                "Two or more monetary components repeat the same attribution rule; make each rule mutually exclusive.",
            );
        }
    }
    for (_, (amount, keys, unit_ids)) in shared_members {
        if keys.len() > 1 {
            push_unique_duplicate(
                &mut duplicate_coverage,
                &mut seen_duplicates,
                "duplicate_shared_initiative",
                amount,
                &currency,
                unit_ids,
                keys,
                "A shared initiative may have multiple contributors but its monetary amount is attributed once; keep a single revenue amount for the initiative.",
            );
        }
    }
    for (unit_id, keys) in incremental_by_unit {
        if keys.len() > 1 {
            push_unique_duplicate(
                &mut duplicate_coverage,
                &mut seen_duplicates,
                "duplicate_unit_attribution",
                0,
                &currency,
                vec![unit_id],
                keys,
                "Confirm one incremental attribution rule per department; shared initiatives must record one amount once.",
            );
        }
    }
    if incremental_keys.len() > 1 && !all_revenue_keys.is_empty() {
        let overlapping_amount = components
            .iter()
            .filter(|component| {
                component.kind.counts_toward_revenue()
                    && component
                        .amount
                        .as_deref()
                        .and_then(|raw| parse_money_minor(raw, &currency).ok())
                        .map(|value| value.max(0))
                        .unwrap_or(0)
                        > 0
            })
            .map(|component| {
                component
                    .amount
                    .as_deref()
                    .and_then(|raw| parse_money_minor(raw, &currency).ok())
                    .unwrap_or(0)
                    .max(0)
            })
            .fold(0_i64, i64::saturating_add);
        push_unique_duplicate(
            &mut duplicate_coverage,
            &mut seen_duplicates,
            "duplicate_coverage",
            overlapping_amount,
            &currency,
            Vec::new(),
            all_revenue_keys,
            "A component claims all revenue while other components also claim incremental revenue; define mutually exclusive scopes.",
        );
    }

    let has_gap = approved_minor > 0 && allocated_minor < approved_minor;
    let has_over = approved_minor > 0 && allocated_minor > approved_minor;
    if target_raw.is_none() {
        gaps.push(ContributionGap {
            reason: "missing_approved_delta".into(),
            amount: None,
            unit_ids: Vec::new(),
            item_keys: Vec::new(),
            question: Some("Which verified baseline determines the incremental target?".into()),
        });
    }
    if has_gap {
        let uncovered = approved_minor - allocated_minor;
        gaps.push(ContributionGap {
            reason: "uncovered_delta".to_string(),
            amount: Some(format_minor(uncovered, &currency)),
            unit_ids: Vec::new(),
            item_keys: Vec::new(),
            question: Some(format!(
                "How should the uncovered {} {} be closed between departments?",
                format_minor(uncovered, &currency),
                currency
            )),
        });
    }
    if has_over {
        let over = allocated_minor - approved_minor;
        over_allocations.push(ContributionGap {
            reason: "over_allocated".to_string(),
            amount: Some(format_minor(over, &currency)),
            unit_ids: Vec::new(),
            item_keys: Vec::new(),
            question: Some(
                "The monetary contributions exceed the approved delta; remove or re-scope the overlap."
                    .to_string(),
            ),
        });
    }
    let uncovered_minor = (approved_minor - allocated_minor).max(0);
    let over_minor = (allocated_minor - approved_minor).max(0);

    ContributionReconciliation {
        target_delta: parsed_target.map(|v| format_minor(v, &currency)).unwrap_or_default(),
        approved_delta: parsed_target.map(|v| format_minor(v, &currency)).unwrap_or_default(),
        allocated_incremental: format_minor(allocated_minor, &currency),
        uncovered: format_minor(uncovered_minor, &currency),
        over_allocated: format_minor(over_minor, &currency),
        has_duplicate_coverage: !duplicate_coverage.is_empty(),
        has_gap: has_gap || parsed_target.is_none(),
        has_over_allocation: has_over,
        duplicate_coverage,
        gaps,
        over_allocations,
        supporting_total: format_minor(supporting_minor, &currency),
        non_revenue_components,
        supports_not_revenue: true,
    }
}

pub fn match_existing_objective(
    candidate_title: &str,
    period: &str,
    unit_id: Option<Uuid>,
    existing: &[ExistingObjectiveRef],
) -> Option<Uuid> {
    let wanted = candidate_title.trim().to_ascii_lowercase();
    if wanted.is_empty() {
        return None;
    }
    // A recent partial match must not supersede an exact title. Ambiguous
    // candidates are never silently bound to an existing commitment.
    let mut exact = Vec::new();
    let mut similar = Vec::new();
    for objective in existing {
        if !objective.period.eq_ignore_ascii_case(period) || objective.unit_id != unit_id {
            continue;
        }
        let title = objective.title.trim().to_ascii_lowercase();
        if title == wanted {
            exact.push(objective.id);
        } else if !title.is_empty() && jaccard(&title, &wanted) >= 0.6 {
            similar.push(objective.id);
        }
    }
    match (exact.as_slice(), similar.as_slice()) {
        ([id], _) | ([], [id]) => Some(*id),
        _ => None,
    }
}

fn jaccard(left: &str, right: &str) -> f32 {
    let left: HashSet<&str> = left.split_whitespace().collect();
    let right: HashSet<&str> = right.split_whitespace().collect();
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let shared = left.intersection(&right).count() as f32;
    let union = left.union(&right).count() as f32;
    if union == 0.0 {
        0.0
    } else {
        shared / union
    }
}

fn component_for_unit<'a>(
    contributions: &'a [ContributionComponent],
    unit_id: Uuid,
) -> Option<&'a ContributionComponent> {
    contributions
        .iter()
        .filter(|component| component.unit_id == unit_id)
        .find(|component| component.kind == ContributionKind::IncrementalRevenue)
        .or_else(|| {
            contributions
                .iter()
                .find(|component| component.unit_id == unit_id)
        })
}

fn rationale_with_owner(component: &ContributionComponent) -> String {
    if component.owner_missing || component.owner_id.is_none() {
        format!("{} (accountable owner missing; flag for assignment)", component.rationale)
    } else {
        component.rationale.clone()
    }
}

/// Builds company → department → team objectives and key results from the
/// authorized tree. `bounded` caps generation; a list longer than the cap is
/// refused instead of silently truncated. IDs are deterministic from the draft
/// id and the real unit/objective key, so retries update the same proposal
/// instead of creating duplicates.
pub fn propose_cascade(
    draft_id: Uuid,
    units: &[OrgUnitSnapshot],
    revenue: &RevenueResolution,
    contributions: &[ContributionComponent],
    existing: &[ExistingObjectiveRef],
    period: &str,
) -> Result<Vec<ProposedObjective>, GrowthPlanError> {
    let included: Vec<&OrgUnitSnapshot> = units.iter().filter(|unit| unit.included).collect();
    if included.len() > MAX_CASCADE_UNITS {
        return Err(GrowthPlanError::validation(
            "cascade_unit_bound_exceeded",
            "org_units",
        ));
    }
    let mut seen_unit_ids: HashSet<Uuid> = HashSet::new();
    for unit in &included {
        if !matches!(unit.kind.as_str(), "company" | "department" | "team") {
            return Err(GrowthPlanError::validation(
                "cascade_unit_kind_invalid",
                "org_units",
            ));
        }
        if !seen_unit_ids.insert(unit.id) {
            return Err(GrowthPlanError::validation(
                "cascade_unit_duplicate",
                "org_units",
            ));
        }
    }
    let mut objectives = Vec::new();
    let company = included
        .iter()
        .find(|unit| unit.kind == "company")
        .copied();
    let company_title = format!("Grow {} as approved", revenue.metric_label);
    let company_key = "objective:company".to_string();
    let company_owner = company.and_then(|unit| unit.lead_user_id);
    let company_reused = match_existing_objective(&company_title, period, None, existing);
    let company_krs = vec![ProposedKeyResult {
        item_key: "kr:company:revenue".to_string(),
        title: format!(
            "{} target {} (baseline {})",
            revenue.metric_label,
            revenue
                .absolute_target
                .as_ref()
                .map(|value| value.amount.clone())
                .unwrap_or_else(|| "pending".to_string()),
            revenue
                .baseline
                .as_ref()
                .map(|value| value.amount.clone())
                .unwrap_or_else(|| "pending".to_string())
        ),
        metric_type: "currency".to_string(),
        baseline: revenue.baseline.as_ref().map(|value| value.amount.clone()),
        target: revenue
            .absolute_target
            .as_ref()
            .map(|value| value.amount.clone()),
        unit: Some(revenue.currency.clone()),
        owner_id: company_owner,
        cadence: "monthly".to_string(),
        attribution_rule: Some(
            "company total; department contributions must reconcile without double counting"
                .to_string(),
        ),
        contribution_key: None,
        rationale: revenue.calculation.clone(),
    }];
    objectives.push(ProposedObjective {
        item_key: company_key.clone(),
        id: stable_item_id(draft_id, &company_key),
        level: "company".to_string(),
        unit_id: company.map(|unit| unit.id),
        parent_key: None,
        title: company_title,
        rationale: "one approved company goal cascaded into accountable units".to_string(),
        owner_id: company_owner,
        owner_missing_reason: if company_owner.is_none() {
            Some("company_lead_missing".to_string())
        } else {
            None
        },
        period: period.to_string(),
        cadence: "monthly".to_string(),
        dependencies: Vec::new(),
        key_results: company_krs,
        reused_objective_id: company_reused,
        state: if company_reused.is_some() {
            "reuse".to_string()
        } else {
            "create".to_string()
        },
        visibility: "organization".to_string(),
    });

    let mut department_key_by_unit: HashMap<Uuid, String> = HashMap::new();
    for unit in included
        .iter()
        .filter(|unit| unit.kind == "department")
    {
        let key = format!("objective:unit:{}", unit.id);
        department_key_by_unit.insert(unit.id, key.clone());
        let component = component_for_unit(contributions, unit.id);
        let title = if unit.name.trim().is_empty() {
            "Department objective".to_string()
        } else {
            format!("{} contribution to revenue growth", unit.name)
        };
        let reused = match_existing_objective(&title, period, Some(unit.id), existing);
        let mut key_results = Vec::new();
        if let Some(component) = component {
            if component.kind == ContributionKind::IncrementalRevenue {
                let title = match component.amount.as_deref() {
                    Some(amount) => format!("{}: {}", component.scope, amount),
                    None => component.scope.clone(),
                };
                key_results.push(ProposedKeyResult {
                    item_key: format!("kr:unit:{}:revenue", unit.id),
                    title,
                    metric_type: "currency".to_string(),
                    baseline: Some(format_minor(0, &component.currency)),
                    target: component.amount.clone(),
                    unit: Some(component.currency.clone()),
                    owner_id: unit.lead_user_id,
                    cadence: "weekly".to_string(),
                    attribution_rule: Some(component.attribution_rule.clone()),
                    contribution_key: Some(component.item_key.clone()),
                    rationale: rationale_with_owner(component),
                });
            } else {
                key_results.push(ProposedKeyResult {
                    item_key: format!("kr:unit:{}:support", unit.id),
                    title: component.scope.clone(),
                    metric_type: "number".to_string(),
                    baseline: None,
                    target: None,
                    unit: None,
                    owner_id: unit.lead_user_id,
                    cadence: "weekly".to_string(),
                    attribution_rule: Some(component.attribution_rule.clone()),
                    contribution_key: Some(component.item_key.clone()),
                    rationale: rationale_with_owner(component),
                });
            }
        }
        objectives.push(ProposedObjective {
            item_key: key,
            id: stable_item_id(draft_id, &format!("objective:unit:{}", unit.id)),
            level: "department".to_string(),
            unit_id: Some(unit.id),
            parent_key: Some("objective:company".to_string()),
            title,
            rationale: component
                .map(|item| item.attribution_rule.clone())
                .unwrap_or_else(|| "departmental owner of the cascade".to_string()),
            owner_id: unit.lead_user_id,
            owner_missing_reason: if unit.lead_user_id.is_none() {
                Some("department_manager_missing".to_string())
            } else {
                None
            },
            period: period.to_string(),
            cadence: "weekly".to_string(),
            dependencies: Vec::new(),
            key_results,
            reused_objective_id: reused,
            state: if reused.is_some() {
                "reuse".to_string()
            } else {
                "create".to_string()
            },
            visibility: "team".to_string(),
        });
    }

    for unit in included.iter().filter(|unit| unit.kind == "team") {
        let parent_key = unit
            .parent_id
            .and_then(|parent| department_key_by_unit.get(&parent).cloned())
            .unwrap_or_else(|| "objective:company".to_string());
        let key = format!("objective:unit:{}", unit.id);
        let title = format!("{} team delivery plan", unit.name);
        let reused = match_existing_objective(&title, period, Some(unit.id), existing);
        let inherited_component = unit
            .parent_id
            .and_then(|parent| component_for_unit(contributions, parent));
        objectives.push(ProposedObjective {
            item_key: key.clone(),
            id: stable_item_id(draft_id, &format!("objective:unit:{}", unit.id)),
            level: "team".to_string(),
            unit_id: Some(unit.id),
            parent_key: Some(parent_key.clone()),
            title,
            rationale: "team execution aligned to the parent department objective".to_string(),
            owner_id: unit.lead_user_id,
            owner_missing_reason: if unit.lead_user_id.is_none() {
                Some("team_lead_missing".to_string())
            } else {
                None
            },
            period: period.to_string(),
            cadence: "weekly".to_string(),
            dependencies: vec![parent_key],
            key_results: inherited_component
                .map(|component| {
                    vec![ProposedKeyResult {
                        item_key: format!("kr:team:{}:delivery", unit.id),
                        title: format!(
                            "Deliver {} work supporting {}",
                            unit.name, component.scope
                        ),
                        metric_type: "percentage".to_string(),
                        baseline: Some("0".to_string()),
                        target: Some("100".to_string()),
                        unit: Some("%".to_string()),
                        owner_id: unit.lead_user_id,
                        cadence: "weekly".to_string(),
                        attribution_rule: Some(
                            "execution progress only; never added to the revenue delta"
                                .to_string(),
                        ),
                        contribution_key: Some(component.item_key.clone()),
                        rationale: "team work is linked to the department KR, not double-counted"
                            .to_string(),
                    }]
                })
                .unwrap_or_default(),
            reused_objective_id: reused,
            state: if reused.is_some() {
                "reuse".to_string()
            } else {
                "create".to_string()
            },
            visibility: "team".to_string(),
        });
    }
    Ok(objectives)
}
