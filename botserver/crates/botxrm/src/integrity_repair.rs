//! #3343 — deterministic repairs for pipeline/portfolio integrity.

use std::collections::{HashMap, HashSet};
use serde_json::Value;
use uuid::Uuid;

use crate::integrity_rules::{
    applies_to, custom_object, default_pipelines, issue, known_slugs, stage_map, text_field, RepairPlan,
    Snapshot,
};

fn sanitize_key(raw: &str) -> String {
    let key: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let key = key.trim_matches('_').to_string();
    let key = if key.is_empty() {
        "stage".to_string()
    } else {
        key
    };
    key.chars().take(50).collect()
}

fn unique_key(base: &str, used: &HashSet<String>) -> String {
    let base = sanitize_key(base);
    if !used.contains(&base) {
        return base;
    }
    for suffix in 2..1000 {
        let candidate = format!("{base}_{suffix}");
        if !used.contains(&candidate) {
            return candidate;
        }
    }
    format!("{base}_{}", Uuid::new_v4().simple())
}

pub fn repair(snapshot: &mut Snapshot) -> RepairPlan {
    let mut plan = RepairPlan::default();
    let categories = applies_to(snapshot);
    let defaults = default_pipelines(snapshot);
    let slugs = known_slugs(snapshot);

    for pipeline in &mut snapshot.pipelines {
        let Some(expected) = categories.get(&pipeline.category_slug) else {
            plan.skipped.push(issue(
                "pipeline_unknown_category",
                "pipeline",
                pipeline.id,
                format!(
                    "pipeline references category '{}' outside the catalogue",
                    pipeline.category_slug
                ),
                false,
            ));
            continue;
        };
        if expected != &pipeline.entity_type {
            let detail = format!(
                "pipeline entity_type '{}' aligned with category applies_to '{expected}'",
                pipeline.entity_type
            );
            pipeline.entity_type = expected.clone();
            plan.actions.push(issue(
                "pipeline_entity_mismatch",
                "pipeline",
                pipeline.id,
                detail,
                true,
            ));
        }
    }

    for category in snapshot.categories.iter_mut().filter(|row| row.is_active) {
        let Some(expected) = defaults.get(&category.slug) else {
            plan.skipped.push(issue(
                "category_without_pipeline",
                "category",
                category.id,
                format!("category '{}' has no pipeline to default to", category.slug),
                false,
            ));
            continue;
        };
        if category.default_pipeline_id != Some(*expected) {
            category.default_pipeline_id = Some(*expected);
            plan.actions.push(issue(
                "category_default_pipeline",
                "category",
                category.id,
                format!("category '{}' now points at {expected}", category.slug),
                true,
            ));
        }
    }

    let pipeline_ids: HashSet<Uuid> = snapshot.pipelines.iter().map(|row| row.id).collect();
    let mut used: HashMap<Uuid, HashSet<String>> = HashMap::new();
    let mut owners: HashMap<(Uuid, String), Uuid> = HashMap::new();
    for stage in &snapshot.stages {
        let Some(pipeline_id) = stage.pipeline_id else {
            continue;
        };
        if !pipeline_ids.contains(&pipeline_id) {
            continue;
        }
        let key = stage.stage_key().to_lowercase();
        used.entry(pipeline_id).or_default().insert(key.clone());
        owners.entry((pipeline_id, key)).or_insert(stage.id);
    }
    for stage in &mut snapshot.stages {
        let Some(pipeline_id) = stage.pipeline_id else {
            continue;
        };
        if !pipeline_ids.contains(&pipeline_id) {
            plan.skipped.push(issue(
                "stage_orphaned",
                "stage",
                stage.id,
                format!("stage belongs to missing pipeline {pipeline_id}"),
                false,
            ));
            continue;
        }
        let raw_key_empty = stage
            .key
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty();
        let mut derived = false;
        if raw_key_empty && !stage.name.trim().is_empty() {
            let unique = unique_key(&stage.name, used.entry(pipeline_id).or_default());
            used.entry(pipeline_id).or_default().insert(unique.clone());
            stage.key = Some(unique);
            derived = true;
            plan.actions.push(issue(
                "stage_missing_key",
                "stage",
                stage.id,
                "derived a stable key from the stage name".to_string(),
                true,
            ));
        }
        if !derived {
            let normalized = stage.stage_key().to_lowercase();
            if owners.get(&(pipeline_id, normalized.clone())) != Some(&stage.id) {
                let unique = unique_key(&stage.stage_key(), used.entry(pipeline_id).or_default());
                used.entry(pipeline_id).or_default().insert(unique.clone());
                stage.name = unique.clone();
                stage.key = Some(unique);
                plan.actions.push(issue(
                    "stage_duplicate_key",
                    "stage",
                    stage.id,
                    format!("renamed duplicate stage key '{normalized}'"),
                    true,
                ));
            }
        }
        if !(0..=100).contains(&stage.probability) {
            stage.probability = stage.probability.clamp(0, 100);
            plan.actions.push(issue(
                "stage_probability",
                "stage",
                stage.id,
                format!("probability clamped to {}", stage.probability),
                true,
            ));
        }
    }

    let pipelines = snapshot
        .pipelines
        .iter()
        .map(|row| (row.id, row.category_slug.clone()))
        .collect::<HashMap<_, _>>();
    let stages = stage_map(snapshot);
    for record in &mut snapshot.portfolios {
        let mut object = custom_object(record);
        let mut changed = false;
        let raw_category = record
            .category_slug
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        if let Some(raw) = raw_category {
            if !slugs.contains(&raw) {
                match crate::categories::canonical_slug(&raw) {
                    Some(canonical) if slugs.contains(canonical) => {
                        record.category_slug = Some(canonical.to_string());
                        plan.actions.push(issue(
                            "portfolio_unknown_category",
                            "portfolio",
                            record.id,
                            format!("category '{raw}' repaired to '{canonical}'"),
                            true,
                        ));
                    }
                    _ => {
                        plan.skipped.push(issue(
                            "portfolio_unknown_category",
                            "portfolio",
                            record.id,
                            format!("category '{raw}' is not in the catalogue"),
                            false,
                        ));
                        continue;
                    }
                }
            }
        }
        let category = record
            .category_slug
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(expected) = category.and_then(|slug| categories.get(slug)) {
            if expected.as_str() != record.table.as_str() {
                plan.skipped.push(issue(
                    "portfolio_category_table",
                    "portfolio",
                    record.id,
                    format!("category applies to {expected}, record is a {}", record.table.as_str()),
                    false,
                ));
                continue;
            }
        }
        let raw_pipeline = text_field(&object, "pipeline_id");
        let raw_stage = text_field(&object, "stage");
        let default = category.and_then(|slug| defaults.get(slug).copied());
        let mut target = raw_pipeline
            .as_deref()
            .and_then(|value| Uuid::parse_str(value).ok())
            .filter(|id| {
                pipelines.get(id).is_some_and(|slug| {
                    category.map_or(true, |category| category == slug.as_str())
                })
            });
        if target.is_none() {
            if raw_pipeline.is_some() {
                match default {
                    Some(fallback) => {
                        target = Some(fallback);
                        plan.actions.push(issue(
                            "portfolio_unknown_pipeline",
                            "portfolio",
                            record.id,
                            format!("pipeline reference repaired to {fallback}"),
                            true,
                        ));
                    }
                    None => plan.skipped.push(issue(
                        "portfolio_unknown_pipeline",
                        "portfolio",
                        record.id,
                        "pipeline reference does not resolve and no default exists".to_string(),
                        false,
                    )),
                }
            } else if raw_stage.is_some() {
                if let Some(fallback) = default {
                    target = Some(fallback);
                    plan.actions.push(issue(
                        "portfolio_pipeline_missing",
                        "portfolio",
                        record.id,
                        format!("category pipeline {fallback} restored"),
                        true,
                    ));
                }
            }
        }
        let pipeline_value = target.map(|id| Value::String(id.to_string()));
        let current_pipeline = object.get("pipeline_id").cloned();
        if pipeline_value != current_pipeline {
            match pipeline_value {
                Some(value) => {
                    object.insert("pipeline_id".to_string(), value);
                    changed = true;
                }
                None => {
                    if object.remove("pipeline_id").is_some() {
                        changed = true;
                    }
                }
            }
        }
        if let Some(stage) = raw_stage.as_deref() {
            let entries = target.and_then(|id| stages.get(&id));
            let exists = entries.is_some_and(|entries| {
                entries.iter().any(|entry| entry.key == stage || entry.name == stage)
            });
            if !exists {
                match entries.and_then(|entries| entries.first()) {
                    Some(first) => {
                        object.insert("stage".to_string(), Value::String(first.key.clone()));
                        changed = true;
                        plan.actions.push(issue(
                            "portfolio_unknown_stage",
                            "portfolio",
                            record.id,
                            format!("stage '{stage}' repaired to '{}'", first.key),
                            true,
                        ));
                    }
                    None => plan.skipped.push(issue(
                        "portfolio_unknown_stage",
                        "portfolio",
                        record.id,
                        format!("stage '{stage}' cannot be resolved without a pipeline stage"),
                        false,
                    )),
                }
            }
        }
        if changed {
            record.custom_fields = Some(Value::Object(object));
        }
    }
    plan
}
