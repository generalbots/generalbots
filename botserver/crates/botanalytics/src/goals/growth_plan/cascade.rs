//! Cascades one revenue target into accountable department objectives without
//! double counting (#4295). Real organization units and their leads are the
//! only source of departments and owners; a missing lead is flagged, never
//! invented.

use super::money::{
    format_minor, normalize_currency, parse_money_minor,
};
use super::types::*;
use std::collections::{BTreeMap, HashMap, HashSet};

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
    for member in &input.members {
        if member.role == "lead" {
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
    let has_classified = departments
        .iter()
        .any(|unit| matches!(department_kind(&unit.name), Some("incremental") | Some("expansion") | Some("pricing")));
    let _ = has_classified;
    let mut components = Vec::new();
    let mut incremental_index = 0_usize;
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
        let divisor = denominator;
        let amount_minor = if kind == ContributionKind::IncrementalRevenue {
            let value = split_minor(delta_minor.unwrap_or(0), numerator, divisor);
            incremental_index += 1;
            Some(format_minor(value, &currency))
        } else {
            None
        };
        let _ = incremental_index;
        let scope_text = if kind == ContributionKind::IncrementalRevenue {
            scope.to_string()
        } else {
            supporting_label.to_string()
        };
        let amount = if kind == ContributionKind::IncrementalRevenue && delta_minor.is_none() {
            None
        } else {
            amount_minor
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
            shared_initiative_key: None,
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

/// Recomputes gaps, duplicates and over-allocation after any edit. Only
/// `IncrementalRevenue` counts; pipeline, bookings, avoided losses and work
/// completed are reported separately.
pub fn reconcile_contributions(
    target_delta: Option<&str>,
    components: &[ContributionComponent],
    currency: &str,
) -> ContributionReconciliation {
    let currency = normalize_currency(currency);
    let approved_minor = target_delta
        .and_then(|raw| parse_money_minor(raw, &currency).ok())
        .unwrap_or(0)
        .max(0);
    let mut allocated_minor: i64 = 0;
    let mut supporting_minor: i64 = 0;
    let mut non_revenue_components = Vec::new();
    let mut duplicate_coverage = Vec::new();
    let mut gaps = Vec::new();
    let mut over_allocations = Vec::new();
    let mut group_amounts: BTreeMap<String, (i64, Vec<String>, Vec<Uuid>)> = BTreeMap::new();
    let mut grouped_members: Vec<String> = Vec::new();

    for component in components {
        let amount_minor = component
            .amount
            .as_deref()
            .and_then(|raw| parse_money_minor(raw, &currency).ok())
            .unwrap_or(0)
            .max(0);
        if component.kind.counts_toward_revenue() {
            allocated_minor = allocated_minor.saturating_add(amount_minor);
            if let Some(group) = component
                .mutually_exclusive_group
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let entry = group_amounts
                    .entry(group.to_string())
                    .or_insert_with(|| (0, Vec::new(), Vec::new()));
                entry.0 += amount_minor;
                entry.1.push(component.item_key.clone());
                if !entry.2.contains(&component.unit_id) {
                    entry.2.push(component.unit_id);
                }
                grouped_members.push(component.item_key.clone());
            }
        } else if component.kind == ContributionKind::SupportingIndicator {
            supporting_minor = supporting_minor.saturating_add(amount_minor);
            non_revenue_components.push(format!(
                "{}:{} ({})",
                component.unit_name,
                component
                    .amount
                    .clone()
                    .unwrap_or_else(|| "indicator".to_string()),
                component.kind.as_str()
            ));
        } else {
            supporting_minor = supporting_minor.saturating_add(amount_minor);
            non_revenue_components.push(format!(
                "{}:{} ({})",
                component.unit_name,
                component
                    .amount
                    .clone()
                    .unwrap_or_else(|| "not_applicable".to_string()),
                component.kind.as_str()
            ));
        }
    }

    // A shared attribution group may legitimately contain several contributors,
    // but if two rows claim the same mutually exclusive scope with overlapping
    // attribution the group is flagged as duplicate coverage.
    for (group, (amount, keys, unit_ids)) in group_amounts {
        let duplicate_rule = components
            .iter()
            .filter(|item| item.item_key == keys[0])
            .any(|item| item.attribution_rule.to_ascii_lowercase().contains("excluding"));
        if keys.len() > 1 && !duplicate_rule {
            duplicate_coverage.push(ContributionGap {
                reason: "duplicate_coverage".to_string(),
                amount: Some(format_minor(amount, &currency)),
                unit_ids,
                item_keys: keys.clone(),
                question: Some(
                    "Two or more components claim the same mutually exclusive attribution rule."
                        .to_string(),
                ),
            });
        } else if keys.len() > 1 && group.starts_with("incremental:") {
            duplicate_coverage.push(ContributionGap {
                reason: "duplicate_coverage_same_group".to_string(),
                amount: Some(format_minor(amount, &currency)),
                unit_ids,
                item_keys: keys,
                question: Some(
                    "Define a single mutually exclusive attribution rule for this group."
                        .to_string(),
                ),
            });
        }
    }

    // Duplicate item keys or duplicate unit claims on incremental revenue.
    let mut incremental_by_unit: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
    for component in components
        .iter()
        .filter(|item| item.kind.counts_toward_revenue())
    {
        incremental_by_unit
            .entry(component.unit_id)
            .or_default()
            .push(component.item_key.clone());
    }
    for (unit_id, keys) in incremental_by_unit {
        if keys.len() > 1 && !components.iter().any(|item| item.shared_initiative_key.is_some()) {
            duplicate_coverage.push(ContributionGap {
                reason: "duplicate_unit_attribution".to_string(),
                amount: None,
                unit_ids: vec![unit_id],
                item_keys: keys,
                question: Some("Confirm one attribution rule per department.".to_string()),
            });
        }
    }
    if duplicate_coverage.is_empty() && components.iter().any(|item| {
        item.kind == ContributionKind::IncrementalRevenue
            && item.attribution_rule.to_ascii_lowercase().contains("all revenue")
    }) && components
        .iter()
        .filter(|item| item.kind == ContributionKind::IncrementalRevenue)
        .count()
        > 1
    {
        duplicate_coverage.push(ContributionGap {
            reason: "duplicate_coverage".to_string(),
            amount: None,
            unit_ids: Vec::new(),
            item_keys: grouped_members,
            question: Some("Several components overlap the same scope.".to_string()),
        });
    }

    let has_gap = approved_minor > 0 && allocated_minor < approved_minor;
    let has_over = approved_minor > 0 && allocated_minor > approved_minor;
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
        target_delta: format_minor(approved_minor, &currency),
        approved_delta: format_minor(approved_minor, &currency),
        allocated_incremental: format_minor(allocated_minor, &currency),
        uncovered: format_minor(uncovered_minor, &currency),
        over_allocated: format_minor(over_minor, &currency),
        has_duplicate_coverage: !duplicate_coverage.is_empty(),
        has_gap,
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
    existing.iter().find_map(|objective| {
        let title = objective.title.trim().to_ascii_lowercase();
        let same_period = objective.period.eq_ignore_ascii_case(period);
        let same_unit = objective.unit_id == unit_id;
        let similar = title == wanted
            || title.contains(&wanted)
            || wanted.contains(&title)
            || jaccard(&title, &wanted) >= 0.6;
        if same_period && same_unit && similar {
            Some(objective.id)
        } else {
            None
        }
    })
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

/// Builds company → department → team objectives and key results from the
/// authorized tree. `bounded` caps generation; a list longer than the cap is
/// refused instead of silently truncated.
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
    let mut objectives = Vec::new();
    let company = included
        .iter()
        .find(|unit| unit.kind == "company")
        .copied();
    let company_title = "Grow net invoiced revenue as approved".to_string();
    let company_key = "objective:company".to_string();
    let company_owner = company.and_then(|unit| unit.lead_user_id);
    let company_reused = match_existing_objective(&company_title, period, None, existing);
    let contribution_by_unit: HashMap<Uuid, &ContributionComponent> = contributions
        .iter()
        .map(|component| (component.unit_id, component))
        .collect();
    let company_krs = if revenue.absolute_target.is_some() {
        vec![ProposedKeyResult {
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
            target: revenue.absolute_target.as_ref().map(|value| value.amount.clone()),
            unit: Some(revenue.currency.clone()),
            owner_id: company_owner.or(Some(Uuid::nil())),
            cadence: "monthly".to_string(),
            attribution_rule: Some("company total; department contributions must reconcile without double counting".to_string()),
            contribution_key: None,
            rationale: revenue.calculation.clone(),
        }]
    } else {
        Vec::new()
    };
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
        state: if company_reused.is_some() { "reuse".to_string() } else { "create".to_string() },
        visibility: "organization".to_string(),
    });

    let mut department_key_by_unit: HashMap<Uuid, String> = HashMap::new();
    for unit in included
        .iter()
        .filter(|unit| unit.kind == "department")
    {
        let key = format!("objective:unit:{}", unit.id);
        department_key_by_unit.insert(unit.id, key.clone());
        let component = contribution_by_unit.get(&unit.id).copied();
        let title = if unit.name.trim().is_empty() {
            "Department objective".to_string()
        } else {
            format!("{} contribution to revenue growth", unit.name)
        };
        let reused = match_existing_objective(&title, period, Some(unit.id), existing);
        let mut key_results = Vec::new();
        if let Some(component) = component {
            if let Some(amount) = component.amount.as_ref() {
                key_results.push(ProposedKeyResult {
                    item_key: format!("kr:unit:{}:revenue", unit.id),
                    title: format!("{}: {}", component.scope, amount),
                    metric_type: "currency".to_string(),
                    baseline: Some("0.00".to_string()),
                    target: Some(amount.clone()),
                    unit: Some(component.currency.clone()),
                    owner_id: unit.lead_user_id,
                    cadence: "weekly".to_string(),
                    attribution_rule: Some(component.attribution_rule.clone()),
                    contribution_key: Some(component.item_key.clone()),
                    rationale: component.rationale.clone(),
                });
            } else if component.kind != ContributionKind::IncrementalRevenue {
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
                    rationale: component.rationale.clone(),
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
            state: if reused.is_some() { "reuse".to_string() } else { "create".to_string() },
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
            .and_then(|parent| contribution_by_unit.get(&parent).copied());
        objectives.push(ProposedObjective {
            item_key: key.clone(),
            id: stable_item_id(draft_id, &format!("objective:unit:{}", unit.id)),
            level: "team".to_string(),
            unit_id: Some(unit.id),
            parent_key: Some(parent_key),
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
            dependencies: Vec::new(),
            key_results: inherited_component
                .map(|component| {
                    vec![ProposedKeyResult {
                        item_key: format!("kr:team:{}:delivery", unit.id),
                        title: format!("Deliver {} work supporting {}", unit.name, component.scope),
                        metric_type: "percentage".to_string(),
                        baseline: Some("0".to_string()),
                        target: Some("100".to_string()),
                        unit: Some("%".to_string()),
                        owner_id: unit.lead_user_id,
                        cadence: "weekly".to_string(),
                        attribution_rule: Some("execution progress only; never added to the revenue delta".to_string()),
                        contribution_key: Some(component.item_key.clone()),
                        rationale: "team work is linked to the department KR, not double-counted".to_string(),
                    }]
                })
                .unwrap_or_default(),
            reused_objective_id: reused,
            state: if reused.is_some() { "reuse".to_string() } else { "create".to_string() },
            visibility: "team".to_string(),
        });
    }
    Ok(objectives)
}
