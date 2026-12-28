//! Assembles one editable growth-plan draft from the authorized organization
//! tree, the revenue resolution and the request context (#4294-#4299).

use super::assign::{apply_assignment_preview, assign_work};
use super::cascade::{
    build_org_units, propose_cascade, propose_contributions, reconcile_contributions, stable_item_id,
    UnitBuildInput,
};
use super::initiatives::{decompose_work_items, propose_initiatives, InitiativeContext};
use super::intent::interpret_request;
use super::money::resolve_revenue;
use super::review::{build_notifications, build_review, consent_record, ReviewSources};
use super::types::*;
use super::*;
use chrono::{DateTime, NaiveDate};

pub fn parse_period_window(period: Option<&str>) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let Some(raw) = period.map(str::trim).filter(|value| !value.is_empty()) else {
        return (None, None);
    };
    let lowered = raw.to_ascii_lowercase();
    let year = lowered
        .split(|character: char| !character.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|part| part.parse::<i32>().ok());
    let Some(year) = year else {
        return (None, None);
    };
    if lowered.starts_with("annual") || lowered.starts_with('y') || lowered == format!("{year}") {
        return (
            NaiveDate::from_ymd_opt(year, 1, 1),
            NaiveDate::from_ymd_opt(year, 12, 31),
        );
    }
    if lowered.starts_with("h1") {
        return (
            NaiveDate::from_ymd_opt(year, 1, 1),
            NaiveDate::from_ymd_opt(year, 6, 30),
        );
    }
    if lowered.starts_with("h2") {
        return (
            NaiveDate::from_ymd_opt(year, 7, 1),
            NaiveDate::from_ymd_opt(year, 12, 31),
        );
    }
    for quarter in 1..=4 {
        if lowered.contains(&format!("q{quarter}")) {
            let start_month = (quarter - 1) * 3 + 1;
            let end_month = start_month + 2;
            let end_day = match end_month {
                3 | 12 => 31,
                6 => 30,
                _ => 30,
            };
            return (
                NaiveDate::from_ymd_opt(year, start_month, 1),
                NaiveDate::from_ymd_opt(year, end_month, end_day),
            );
        }
    }
    (None, None)
}

pub struct ComposeInput<'a> {
    pub draft_id: Uuid,
    pub revision: u32,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub created_by: Uuid,
    pub request: &'a GrowthPlanDraftRequest,
    pub prior_revenue: Option<&'a RevenueResolution>,
    pub units: Vec<OrgUnitRecord>,
    pub members: Vec<OrgUnitMemberRecord>,
    pub member_names: std::collections::HashMap<Uuid, String>,
    pub existing_objectives: Vec<ExistingObjectiveRef>,
    pub restricted_unit_ids: Vec<Uuid>,
    pub actor_role: &'a str,
    pub restricted_finance: bool,
    pub now: DateTime<Utc>,
}

pub fn deep_link_for(
    draft_id: Uuid,
    revision: u32,
    period: &str,
    branch_id: Uuid,
    detail_unit: Option<&str>,
) -> String {
    let mut link = format!(
        "app://goals?tab=growth-plan&plan_id={draft_id}&revision={revision}&period={}&branch_id={branch_id}",
        url_component(period)
    );
    if let Some(unit) = detail_unit {
        link.push_str("&detail_unit=");
        link.push_str(&url_component(unit));
    }
    link
}

fn url_component(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '~') {
                character.to_string()
            } else {
                format!("%{:02X}", character as u32)
            }
        })
        .collect()
}

pub fn intent_key(branch_id: Uuid, intent: &IntentInterpretation, period: &str, currency: &str) -> String {
    format!(
        "{branch_id}:{}:{}:{}:{}:{}",
        intent.original_intent.trim().to_ascii_lowercase(),
        intent.metric,
        intent
            .relative_change_percent
            .clone()
            .unwrap_or_else(|| "none".to_string()),
        period,
        currency
    )
}

pub fn compose_draft(input: ComposeInput<'_>) -> Result<GrowthPlanDraft, GrowthPlanError> {
    let intent = interpret_request(input.request, input.request.period.as_deref());
    let revenue_input = input.request.revenue.clone().unwrap_or_default();
    let period = intent
        .target_period
        .clone()
        .or_else(|| input.request.period.clone())
        .unwrap_or_else(|| "current".to_string());
    let currency = revenue_input
        .currency
        .clone()
        .or_else(|| input.request.currency.clone())
        .or_else(|| {
            revenue_input
                .baseline
                .as_ref()
                .and_then(|baseline| baseline.target_currency.clone())
        })
        .or_else(|| {
            input
                .request
                .baseline
                .as_ref()
                .and_then(|baseline| baseline.target_currency.clone())
        })
        .unwrap_or_else(|| "BRL".to_string());
    let (target_start, target_end) = parse_period_window(Some(&period));
    let revenue = resolve_revenue(
        &revenue_input,
        input.request.baseline.as_ref(),
        Some(&intent.metric),
        intent.comparison_period.as_deref(),
        Some(&currency),
        intent.relative_change_percent.as_deref(),
        Some(&period),
        input.restricted_finance,
        input.now,
    );
    // A refinement that changes only the wording has no new financial input.
    // Retain the original baseline, provenance and target in that case.
    let revenue = match input.prior_revenue {
        Some(prior) if input.request.revenue.is_none()
            && input.request.baseline.is_none()
            && prior.currency == currency
            && prior.metric == intent.metric
            && prior.target_period.as_deref() == Some(period.as_str())
            && intent.relative_change_percent.as_ref().is_none_or(|change| {
                prior.requested_relative_change.as_ref() == Some(change)
            }) => prior.clone(),
        _ => revenue,
    };
    let delta_minor = revenue.incremental_delta.as_ref().map(|value| value.minor_units);
    let org_units = build_org_units(&UnitBuildInput {
        units: input.units,
        members: input.members,
        member_names: input.member_names,
        restricted_unit_ids: input.restricted_unit_ids.clone(),
        detail_unit: intent.detail_unit.clone(),
    });
    let contributions = propose_contributions(
        input.draft_id,
        &org_units,
        delta_minor,
        &revenue.currency,
    );
    let reconciliation = reconcile_contributions(
        revenue
            .incremental_delta
            .as_ref()
            .map(|value| value.amount.as_str()),
        &contributions,
        &revenue.currency,
    );
    let objectives = propose_cascade(
        input.draft_id,
        &org_units,
        &revenue,
        &contributions,
        &input.existing_objectives,
        &period,
    )?;
    let mut available_hours_by_unit = std::collections::BTreeMap::new();
    for person in &input.request.people {
        if let Some(hours) = person.working_hours {
            let free = (hours - person.leave_hours.unwrap_or(0.0)).max(0.0);
            for unit_id in &person.unit_ids {
                *available_hours_by_unit.entry(*unit_id).or_insert(0.0) += free;
            }
        }
    }
    let initiative_context = InitiativeContext {
        draft_id: input.draft_id,
        revision: input.revision,
        units: org_units.clone(),
        objectives: objectives.clone(),
        contributions: contributions.clone(),
        existing_projects: input.request.existing_projects.clone(),
        period_start: target_start.or(revenue.target_window_start),
        period_end: target_end.or(revenue.target_window_end),
        currency: revenue.currency.clone(),
        rerun_unit_id: None,
        pinned_item_keys: Vec::new(),
        excluded_item_keys: Vec::new(),
        previous: Vec::new(),
        available_hours_by_unit,
    };
    let initiatives = propose_initiatives(&initiative_context).unwrap_or_default();
    let mut work_items = decompose_work_items(&initiative_context, &initiatives);
    let assignment_preview = assign_work(&AssignmentRequest {
        department_id: None,
        rerun_department_id: None,
        preserve_department_ids: Vec::new(),
        work_items: work_items.clone(),
        people: input.request.people.clone(),
        bookings: input.request.bookings.clone(),
        pinned: Vec::new(),
        locked_task_ids: Vec::new(),
        week_key: None,
        due_date: None,
    });
    apply_assignment_preview(&mut work_items, &assignment_preview);
    let preview_consent = consent_record(
        input.draft_id,
        input.revision,
        input.created_by,
        input.actor_role,
        "preview",
        Some("editable preview; no live records created"),
        false,
        None,
    );
    let consent_history = vec![preview_consent];
    let notifications = build_notifications(
        input.draft_id,
        input.revision,
        &[],
        &std::collections::BTreeMap::new(),
        None,
        false,
        false,
    );
    let review = build_review(ReviewSources {
        draft_id: input.draft_id,
        revision: input.revision,
        revenue: &revenue,
        org_units: &org_units,
        objectives: &objectives,
        contributions: &contributions,
        reconciliation: &reconciliation,
        initiatives: &initiatives,
        work_items: &work_items,
        assignment: &assignment_preview,
        notifications: &notifications,
        approval: None,
        consent_history: &consent_history,
        actor_role: input.actor_role,
        revenue_changed: false,
        restricted_finance: input.restricted_finance,
    });
    let mut unresolved = intent.unresolved_inputs.clone();
    unresolved.extend(revenue.unresolved.iter().cloned());
    for gap in &reconciliation.gaps {
        unresolved.push(UnresolvedInput {
            field: "contribution".to_string(),
            reason: gap.reason.clone(),
            material: true,
            question: gap
                .question
                .clone()
                .unwrap_or_else(|| "How should the uncovered delta be closed?".to_string()),
            provisional_allowed: true,
        });
    }
    let degraded = degraded_notice(input.request, input.actor_role);
    let deep_link = deep_link_for(
        input.draft_id,
        input.revision,
        &period,
        input.branch_id,
        intent.detail_unit.as_deref(),
    );
    let branch_key = format!("{}:{}", input.branch_id, period);
    let draft = GrowthPlanDraft {
        draft_id: input.draft_id,
        revision: input.revision,
        org_id: input.org_id,
        branch_id: input.branch_id,
        created_by: input.created_by,
        status: match intent.kind {
            RequestKind::Cancel => "cancelled".to_string(),
            RequestKind::ReadOnlyRevenueQuery => "read_only".to_string(),
            _ => "draft".to_string(),
        },
        intent,
        currency: revenue.currency.clone(),
        revenue,
        org_units,
        objectives,
        contributions,
        contribution_reconciliation: reconciliation,
        initiatives,
        work_items,
        assignment_preview,
        notifications,
        approval: None,
        publication: PublicationRecord {
            publication_id: stable_item_id(input.draft_id, "publication:not_started"),
            draft_id: input.draft_id,
            revision: input.revision,
            status: "not_started".to_string(),
            idempotency_key: String::new(),
            ..PublicationRecord::default()
        },
        consent_history,
        review,
        reconcile: None,
        unresolved_inputs: unresolved,
        degraded,
        deep_link,
        period,
        branch_key,
        edits_preserved: false,
        created_at: input.now,
        updated_at: input.now,
    };
    let _ = intent_key(input.branch_id, &draft.intent, &draft.period, &draft.currency);
    Ok(draft)
}

fn degraded_notice(
    request: &GrowthPlanDraftRequest,
    actor_role: &str,
) -> Option<DegradedNotice> {
    let automation_enabled = request.automation_enabled.unwrap_or(true);
    let ai_provider_available = request.ai_provider_available.unwrap_or(true);
    let source = request.source.as_deref().unwrap_or("");
    let manual_url = "/goals?tab=growth-plan&mode=manual";
    if source == "ui_automation_disabled" || !automation_enabled {
        return Some(DegradedNotice {
            reason: "automation_disabled".to_string(),
            message: "Automation is disabled; plan manually or open the editable Goals form."
                .to_string(),
            manual_fallback: true,
            manual_url: manual_url.to_string(),
            automation_enabled,
            ai_provider_available,
        });
    }
    if source == "ai_unavailable" || !ai_provider_available {
        return Some(DegradedNotice {
            reason: "ai_unavailable".to_string(),
            message: "The AI provider is unavailable; the draft uses rules and is fully editable."
                .to_string(),
            manual_fallback: true,
            manual_url: manual_url.to_string(),
            automation_enabled,
            ai_provider_available,
        });
    }
    if matches!(actor_role, "read_only_observer" | "observer" | "restricted_viewer") {
        return Some(DegradedNotice {
            reason: "insufficient_permissions".to_string(),
            message: "You can inspect this plan but not edit or publish it; ask an owner for changes."
                .to_string(),
            manual_fallback: true,
            manual_url: manual_url.to_string(),
            automation_enabled,
            ai_provider_available,
        });
    }
    None
}
