//! What the pack produces on read (#3229): the stored template skeleton, the
//! period an apply lands in, the season window and the idempotency helpers.

use super::*;
use chrono::{Datelike, Duration, NaiveDate};

/// The two JSONB halves exactly as `encode_skeleton` stores them, so the shipped
/// template gallery reads the row with `decode_skeleton` and applies it with
/// `build_apply_plan` without a translation step.
pub(crate) fn template_skeleton_json(pack: &GoalPack) -> (serde_json::Value, serde_json::Value) {
    let template = &pack.template;
    let objective = serde_json::json!({
        "title": template.objective_title,
        "description": template.objective_description,
        "period_kind": template.period_kind,
        "tags": template.tags,
    });
    let key_results: Vec<serde_json::Value> = template
        .key_results
        .iter()
        .map(|key_result| {
            serde_json::json!({
                "title": key_result.title,
                "metric_type": key_result.metric_type,
                "suggested_target": key_result.target_value,
                "description": key_result.description,
                "start_value": key_result.start_value,
                "unit": key_result.unit,
                "weight": key_result.weight,
                "scoring_type": key_result.scoring_type,
            })
        })
        .collect();
    (objective, serde_json::Value::Array(key_results))
}

/// The period a template's cadence implies when the caller names none — the
/// same rule as `templates_plan::default_period`. Test-only: the seed never
/// applies a template, the test asserts the apply path would read the same
/// quarter.
#[cfg(test)]
pub(crate) fn default_period(period_kind: &str, today: NaiveDate) -> String {
    use chrono::Datelike;

    let year = today.year();
    match period_kind {
        "month" => format!("m{}-{year}", today.month()),
        "half" => {
            let half = if today.month() <= 6 { 1 } else { 2 };
            format!("h{half}-{year}")
        }
        "annual" => format!("annual-{year}"),
        _ => format!("q{}-{year}", (today.month() - 1) / 3 + 1),
    }
}

/// What applying the shipped template produces: one objective plus its key
/// results in one period. Mirrors `build_apply_plan`, so the test asserts the
/// tree the template endpoint would write (hence test-only).
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TemplatePlan {
    pub period: String,
    pub objective_title: String,
    pub objective_description: String,
    pub tags: Vec<String>,
    pub key_results: Vec<PackKeyResult>,
}

#[cfg(test)]
pub(crate) fn template_plan(pack: &GoalPack, today: NaiveDate) -> Result<TemplatePlan, String> {
    validate_pack(pack)?;
    Ok(TemplatePlan {
        period: default_period(&pack.template.period_kind, today),
        objective_title: pack.template.objective_title.clone(),
        objective_description: pack.template.objective_description.clone(),
        tags: pack.template.tags.clone(),
        key_results: pack.template.key_results.clone(),
    })
}

/// The season window the pack seeds as a registered custom period: a half
/// window around today keeps the demo current instead of frozen in the past.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SeasonWindow {
    pub key: String,
    pub label: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
}

pub(crate) fn season_window(today: NaiveDate) -> SeasonWindow {
    SeasonWindow {
        key: format!("season-{}", today.year()),
        label: format!("Season {}", today.year()),
        start: today - Duration::days(42),
        end: today + Duration::days(50),
    }
}

/// Objectives the branch still lacks, given the titles already stored. This is
/// the whole idempotency rule of the seed: a second run finds nothing pending.
pub(crate) fn pending_objectives<'a>(
    pack: &'a GoalPack,
    existing_titles: &[String],
) -> Vec<&'a PackObjective> {
    pack.objectives
        .iter()
        .filter(|objective| {
            !existing_titles
                .iter()
                .any(|title| title == &objective.title)
        })
        .collect()
}

/// Key results of one objective the branch still lacks.
pub(crate) fn pending_key_results<'a>(
    objective: &'a PackObjective,
    existing_titles: &[String],
) -> Vec<&'a PackKeyResult> {
    objective
        .key_results
        .iter()
        .filter(|key_result| {
            !existing_titles
                .iter()
                .any(|title| title == &key_result.title)
        })
        .collect()
}

/// Whether the tenant template still has to be written.
pub(crate) fn pending_template(pack: &GoalPack, existing_names: &[String]) -> bool {
    !existing_names
        .iter()
        .any(|name| name == &pack.template.name)
}
