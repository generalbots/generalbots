//! Pure rules of the template library (#3253): validation, the storage
//! encoding, the apply plan and the permission/duplicate decisions.
//!
//! Nothing here touches a database, so every acceptance rule that does not
//! need one is asserted offline: a malformed skeleton is refused before any
//! write, the apply plan is the complete tree (objective + weighted, scored key
//! results), a duplicate apply is a typed conflict unless `copy` is set, and
//! only the creator or an admin may edit an org template.

use super::*;

/// Upper bounds that keep a malicious or accidental body small. They are part
/// of the contract, not implementation detail: the refusal names the field.
pub(crate) const MAX_NAME: usize = 255;
pub(crate) const MAX_CATEGORY: usize = 100;
pub(crate) const MAX_DESCRIPTION: usize = 4_000;
pub(crate) const MAX_TITLE: usize = 500;
pub(crate) const MAX_UNIT: usize = 32;
pub(crate) const MAX_TAGS: usize = 20;
pub(crate) const MAX_TAG: usize = 64;
pub(crate) const MAX_KEY_RESULTS: usize = 20;
pub(crate) const MAX_PERIOD: usize = 64;

/// A fully validated template: the two JSONB halves plus the ordinary columns.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateSkeleton {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub period_kind: PeriodKind,
    pub tags: Vec<String>,
    pub objective: ObjectiveTemplate,
    pub key_results: Vec<KeyResultTemplate>,
}

/// The objective an apply creates, before ids/timestamps are attached.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveDraft {
    pub title: String,
    pub description: String,
    pub period: String,
    pub tags: Vec<String>,
}

/// One key result an apply creates.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyResultDraft {
    pub title: String,
    pub description: Option<String>,
    pub metric_type: MetricType,
    pub start_value: f64,
    pub target_value: f64,
    pub unit: Option<String>,
    pub weight: f32,
    pub scoring_type: ScoringType,
}

/// The complete tree an apply writes.
#[derive(Debug, Clone, PartialEq)]
pub struct ApplyPlan {
    pub objective: ObjectiveDraft,
    pub key_results: Vec<KeyResultDraft>,
    pub period: String,
}

/// Whether a second apply into the same period is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyDecision {
    /// Write a new objective tree.
    Create,
    /// An objective from the same template already exists in this period.
    Duplicate(Uuid),
}

fn trimmed(value: &str) -> &str {
    value.trim()
}

fn text(value: &str, field: &str, max: usize) -> Result<String, TemplateError> {
    if !value.is_empty() && value.len() > max {
        return Err(TemplateError::invalid(field, "too_long"));
    }
    Ok(value.to_string())
}

fn required(value: &str, field: &str, max: usize) -> Result<String, TemplateError> {
    let value = trimmed(value);
    if value.is_empty() {
        return Err(TemplateError::invalid(field, "required"));
    }
    text(value, field, max)
}

fn optional(
    value: Option<String>,
    field: &str,
    max: usize,
) -> Result<Option<String>, TemplateError> {
    match value {
        Some(value) if trimmed(&value).is_empty() => Ok(None),
        Some(value) => Ok(Some(text(trimmed(&value), field, max)?)),
        None => Ok(None),
    }
}

/// Tags are trimmed, de-duplicated and bounded; an empty tag is refused rather
/// than silently dropped, so the caller sees what was rejected.
pub(crate) fn normalize_tags(tags: Vec<String>) -> Result<Vec<String>, TemplateError> {
    if tags.len() > MAX_TAGS {
        return Err(TemplateError::invalid("tags", "too_many"));
    }
    let mut normalized: Vec<String> = Vec::new();
    for tag in tags {
        let tag = trimmed(&tag);
        if tag.is_empty() {
            return Err(TemplateError::invalid("tags", "empty_tag"));
        }
        if tag.len() > MAX_TAG {
            return Err(TemplateError::invalid("tags", "too_long"));
        }
        if !normalized.iter().any(|existing| existing == tag) {
            normalized.push(tag.to_string());
        }
    }
    Ok(normalized)
}

/// A period label is free-form (the import already writes `Q2 2026`), so the
/// only rules are non-empty, bounded and free of control characters.
pub(crate) fn normalize_period(period: &str) -> Result<String, TemplateError> {
    let period = trimmed(period);
    if period.is_empty() {
        return Err(TemplateError::invalid("period", "required"));
    }
    if period.len() > MAX_PERIOD {
        return Err(TemplateError::invalid("period", "too_long"));
    }
    if period.chars().any(char::is_control) {
        return Err(TemplateError::invalid("period", "invalid_characters"));
    }
    Ok(period.to_string())
}

pub(crate) fn validate_key_result(
    template: &KeyResultTemplate,
    index: usize,
) -> Result<KeyResultDraft, TemplateError> {
    let field = format!("key_results[{index}]");
    let title = required(&template.title, &format!("{field}.title"), MAX_TITLE)?;
    let description = optional(
        template.description.clone(),
        &format!("{field}.description"),
        MAX_DESCRIPTION,
    )?;
    let unit = optional(template.unit.clone(), &format!("{field}.unit"), MAX_UNIT)?;
    let start_value = template.start_value.unwrap_or(0.0);
    if !start_value.is_finite() {
        return Err(TemplateError::invalid(
            &format!("{field}.start_value"),
            "not_finite",
        ));
    }
    let target_value = template.suggested_target.unwrap_or(0.0);
    if !target_value.is_finite() {
        return Err(TemplateError::invalid(
            &format!("{field}.suggested_target"),
            "not_finite",
        ));
    }
    let weight = template.weight.unwrap_or(1.0);
    if !weight.is_finite() || weight <= 0.0 {
        return Err(TemplateError::invalid(
            &format!("{field}.weight"),
            "not_positive",
        ));
    }
    Ok(KeyResultDraft {
        title,
        description,
        metric_type: template.metric_type.clone(),
        start_value,
        target_value,
        unit,
        weight,
        scoring_type: template
            .scoring_type
            .unwrap_or(crate::goals::ScoringType::Linear),
    })
}

/// Validate an authored skeleton. Runs before the transaction, so a bad body
/// can never leave a partially written template behind.
pub(crate) fn validate_save(
    request: &SaveTemplateRequest,
) -> Result<TemplateSkeleton, TemplateError> {
    let objective = request
        .objective
        .as_ref()
        .ok_or_else(|| TemplateError::invalid("objective", "required"))?;
    validate_parts(ValidationInput {
        name: &request.name,
        description: request.description.clone(),
        category: request.category.clone(),
        period_kind: request.period_kind,
        tags: request.tags.clone(),
        objective,
        key_results: &request.key_results,
    })
}

/// Validate an edit: the stored skeleton with the patch applied.
pub(crate) fn merge_update(
    stored: &TemplateSkeleton,
    request: &UpdateTemplateRequest,
) -> Result<TemplateSkeleton, TemplateError> {
    let objective = request
        .objective
        .clone()
        .unwrap_or_else(|| stored.objective.clone());
    let key_results = request
        .key_results
        .clone()
        .unwrap_or_else(|| stored.key_results.clone());
    validate_parts(ValidationInput {
        name: request.name.as_deref().unwrap_or(&stored.name),
        description: match request.description.clone() {
            Some(value) => Some(value),
            None => stored.description.clone(),
        },
        category: match request.category.clone() {
            Some(value) => Some(value),
            None => stored.category.clone(),
        },
        period_kind: request.period_kind.or(Some(stored.period_kind)),
        tags: request.tags.clone().unwrap_or_else(|| stored.tags.clone()),
        objective: &objective,
        key_results: &key_results,
    })
}

struct ValidationInput<'a> {
    name: &'a str,
    description: Option<String>,
    category: Option<String>,
    period_kind: Option<PeriodKind>,
    tags: Vec<String>,
    objective: &'a ObjectiveTemplate,
    key_results: &'a [KeyResultTemplate],
}

fn validate_parts(input: ValidationInput<'_>) -> Result<TemplateSkeleton, TemplateError> {
    let name = required(input.name, "name", MAX_NAME)?;
    let description = optional(input.description, "description", MAX_DESCRIPTION)?;
    let category = optional(input.category, "category", MAX_CATEGORY)?;
    let title = required(&input.objective.title, "objective.title", MAX_TITLE)?;
    let objective_description = text(
        &input.objective.description,
        "objective.description",
        MAX_DESCRIPTION,
    )?;
    if input.key_results.is_empty() {
        return Err(TemplateError::invalid("key_results", "required"));
    }
    if input.key_results.len() > MAX_KEY_RESULTS {
        return Err(TemplateError::invalid("key_results", "too_many"));
    }
    let mut drafts = Vec::with_capacity(input.key_results.len());
    for (index, template) in input.key_results.iter().enumerate() {
        drafts.push(validate_key_result(template, index)?);
    }
    Ok(TemplateSkeleton {
        name,
        description,
        category,
        period_kind: input.period_kind.unwrap_or(PeriodKind::Quarter),
        tags: normalize_tags(input.tags)?,
        objective: ObjectiveTemplate {
            title,
            description: objective_description,
        },
        key_results: drafts.into_iter().map(draft_to_template).collect(),
    })
}

/// A validated draft is normalized exactly as it will be stored, so the read
/// back is byte-stable (no `None`/`Some(0)` drift between apply and storage).
fn draft_to_template(draft: KeyResultDraft) -> KeyResultTemplate {
    KeyResultTemplate {
        title: draft.title,
        metric_type: draft.metric_type,
        suggested_target: Some(draft.target_value),
        description: draft.description,
        start_value: Some(draft.start_value),
        unit: draft.unit,
        weight: Some(draft.weight),
        scoring_type: Some(draft.scoring_type),
    }
}
