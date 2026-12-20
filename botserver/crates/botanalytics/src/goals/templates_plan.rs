//! Storage encoding, the apply plan and the permission helpers of the
//! template library (#3253). Split from `templates.rs` to keep both files well
//! under the size limit; everything here is still a pure function.

use super::*;
use chrono::Datelike;

pub(crate) fn encode_skeleton(
    skeleton: &TemplateSkeleton,
) -> (serde_json::Value, serde_json::Value) {
    let objective = serde_json::json!({
        "title": skeleton.objective.title,
        "description": skeleton.objective.description,
        "period_kind": skeleton.period_kind,
        "tags": skeleton.tags,
    });
    let key_results = serde_json::to_value(&skeleton.key_results).unwrap_or(serde_json::json!([]));
    (objective, key_results)
}

/// The stored objective half. `period_kind`/`tags` default so rows written
/// before #3253 remain readable.
#[derive(Debug, Deserialize)]
struct StoredObjective {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    period_kind: Option<PeriodKind>,
    #[serde(default)]
    tags: Vec<String>,
}

/// Read a stored template back into a skeleton. A malformed row is a typed
/// `422` here — the caller decides whether that fails the request or is
/// tolerated in a list.
pub(crate) fn decode_skeleton(
    name: &str,
    description: Option<String>,
    category: Option<String>,
    objective_template: &serde_json::Value,
    key_result_templates: &serde_json::Value,
) -> Result<TemplateSkeleton, TemplateError> {
    let objective: StoredObjective = serde_json::from_value(objective_template.clone())
        .map_err(|_| TemplateError::invalid_skeleton("objective_template"))?;
    let key_results: Vec<KeyResultTemplate> = serde_json::from_value(key_result_templates.clone())
        .map_err(|_| TemplateError::invalid_skeleton("key_result_templates"))?;
    let title = if objective.title.trim().is_empty() {
        name.to_string()
    } else {
        objective.title
    };
    let request = SaveTemplateRequest {
        name: name.to_string(),
        description,
        category,
        period_kind: objective.period_kind,
        tags: objective.tags,
        objective: Some(ObjectiveTemplate {
            title,
            description: objective.description,
        }),
        key_results,
    };
    validate_save(&request)
}

/// Build the complete tree an apply writes.
pub(crate) fn build_apply_plan(
    skeleton: &TemplateSkeleton,
    request: &ApplyTemplateRequest,
    today: NaiveDate,
) -> Result<ApplyPlan, TemplateError> {
    let period = match request.period.as_deref() {
        Some(period) => normalize_period(period)?,
        None => normalize_period(&default_period(skeleton.period_kind, today))?,
    };
    let key_results = skeleton
        .key_results
        .iter()
        .enumerate()
        .map(|(index, template)| validate_key_result(template, index))
        .collect::<Result<Vec<_>, _>>()?;
    if key_results.is_empty() {
        return Err(TemplateError::invalid_skeleton("no_key_results"));
    }
    Ok(ApplyPlan {
        objective: ObjectiveDraft {
            title: skeleton.objective.title.clone(),
            description: skeleton.objective.description.clone(),
            period: period.clone(),
            tags: skeleton.tags.clone(),
        },
        key_results,
        period,
    })
}

/// The period a skeleton's cadence implies when the caller names none.
pub(crate) fn default_period(kind: PeriodKind, today: NaiveDate) -> String {
    let year = today.year();
    match kind {
        PeriodKind::Month => format!("m{}-{year}", today.month()),
        PeriodKind::Quarter => format!("q{}-{year}", (today.month() - 1) / 3 + 1),
        PeriodKind::Half => {
            let half = if today.month() <= 6 { 1 } else { 2 };
            format!("h{half}-{year}")
        }
        PeriodKind::Annual => format!("annual-{year}"),
    }
}

/// Duplicate rule: the same template already produced an objective with the
/// same period in this branch, so a second apply is a typed conflict unless the
/// caller explicitly asks for an independent copy.
pub(crate) fn decide_apply(existing: Option<Uuid>, copy: bool) -> ApplyDecision {
    match (existing, copy) {
        (Some(objective_id), false) => ApplyDecision::Duplicate(objective_id),
        _ => ApplyDecision::Create,
    }
}

/// Only the creator or an admin may edit/delete a template. Seeded rows are
/// refused earlier, so `is_system` never reaches here with `true`.
pub(crate) fn can_edit(
    created_by: Option<Uuid>,
    actor: Uuid,
    is_admin: bool,
    is_system: bool,
) -> bool {
    if is_system {
        return false;
    }
    is_admin || created_by.is_none() || created_by == Some(actor)
}

/// Any authenticated member may apply a template that is either seeded or in
/// their own organization/branch. A row from another tenant is never offered.
pub(crate) fn can_apply(
    is_system: bool,
    template_org: Uuid,
    template_branch: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
) -> bool {
    is_system || (template_org == org_id && template_branch == branch_id)
}

/// Tenant scope of a read/write. System rows are global by design; every other
/// row must match both ids, so one tenant can never read or mutate another's.
#[cfg(test)]
pub(crate) fn in_scope(
    is_system: bool,
    template_org: Uuid,
    template_branch: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
) -> bool {
    can_apply(is_system, template_org, template_branch, org_id, branch_id)
}

/// Parse a request body.
pub(crate) fn parse_body<T: serde::de::DeserializeOwned>(
    body: &[u8],
    field: &str,
) -> Result<T, TemplateError> {
    if body.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Err(TemplateError::invalid(field, "required"));
    }
    serde_json::from_slice(body).map_err(|error| {
        let mut detail = error.to_string();
        detail.truncate(200);
        log::info!("goals template body rejected on {field}: {detail}");
        TemplateError::invalid(field, "unreadable_json")
    })
}

/// Parse an apply body, where "no body" means "apply to the skeleton's period".
pub(crate) fn parse_optional_body<T: serde::de::DeserializeOwned + Default>(
    body: &[u8],
    field: &str,
) -> Result<T, TemplateError> {
    if body.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Ok(T::default());
    }
    parse_body(body, field)
}
