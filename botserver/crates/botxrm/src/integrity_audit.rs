//! #3343 — read-only audit rules for pipeline/portfolio integrity.

use std::collections::HashMap;
use uuid::Uuid;

use crate::integrity_rules::{
    applies_to, custom_object, default_pipelines, issue, known_slugs, pipeline_by_id, stage_map,
    text_field, IntegrityIssue, Snapshot,
};

pub fn audit(snapshot: &Snapshot) -> Vec<IntegrityIssue> {
    let mut issues = Vec::new();
    let defaults = default_pipelines(snapshot);
    let categories = applies_to(snapshot);

    for pipeline in &snapshot.pipelines {
        match categories.get(&pipeline.category_slug) {
            None => issues.push(issue(
                "pipeline_unknown_category",
                "pipeline",
                pipeline.id,
                format!(
                    "pipeline references category '{}' outside the catalogue",
                    pipeline.category_slug
                ),
                false,
            )),
            Some(expected) if expected != &pipeline.entity_type => issues.push(issue(
                "pipeline_entity_mismatch",
                "pipeline",
                pipeline.id,
                format!(
                    "pipeline entity_type '{}' disagrees with category applies_to '{expected}'",
                    pipeline.entity_type
                ),
                true,
            )),
            Some(_) => {}
        }
    }

    for category in snapshot.categories.iter().filter(|row| row.is_active) {
        match defaults.get(&category.slug) {
            Some(expected) if category.default_pipeline_id == Some(*expected) => {}
            Some(_) => issues.push(issue(
                "category_default_pipeline",
                "category",
                category.id,
                format!(
                    "category '{}' does not point at its default pipeline",
                    category.slug
                ),
                true,
            )),
            None => issues.push(issue(
                "category_without_pipeline",
                "category",
                category.id,
                format!("category '{}' has no pipeline to default to", category.slug),
                false,
            )),
        }
    }

    let mut seen_keys: HashMap<(Uuid, String), Uuid> = HashMap::new();
    for stage in &snapshot.stages {
        let key = stage.stage_key();
        let raw_key_empty = stage
            .key
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty();
        if raw_key_empty && !stage.name.trim().is_empty() {
            issues.push(issue(
                "stage_missing_key",
                "stage",
                stage.id,
                "stage has a name but no stable key".to_string(),
                true,
            ));
        }
        if !(0..=100).contains(&stage.probability) {
            issues.push(issue(
                "stage_probability",
                "stage",
                stage.id,
                format!("probability {} is outside 0..100", stage.probability),
                true,
            ));
        }
        let Some(pipeline_id) = stage.pipeline_id else {
            continue;
        };
        if pipeline_by_id(snapshot, pipeline_id).is_none() {
            issues.push(issue(
                "stage_orphaned",
                "stage",
                stage.id,
                format!("stage belongs to missing pipeline {pipeline_id}"),
                false,
            ));
            continue;
        }
        let normalized = key.to_lowercase();
        if seen_keys.contains_key(&(pipeline_id, normalized.clone())) {
            issues.push(issue(
                "stage_duplicate_key",
                "stage",
                stage.id,
                format!("stage key '{key}' is duplicated inside one pipeline"),
                true,
            ));
        } else {
            seen_keys.insert((pipeline_id, normalized), stage.id);
        }
    }

    let slugs = known_slugs(snapshot);
    let tables = applies_to(snapshot);
    let pipelines = snapshot
        .pipelines
        .iter()
        .map(|row| (row.id, row.category_slug.clone()))
        .collect::<HashMap<_, _>>();
    let stages = stage_map(snapshot);
    for record in &snapshot.portfolios {
        let object = custom_object(record);
        let category = record
            .category_slug
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut resolved_category = category.map(str::to_string);
        if let Some(raw) = category {
            if !slugs.contains(raw) {
                match crate::categories::canonical_slug(raw) {
                    Some(canonical) if slugs.contains(canonical) => {
                        issues.push(issue(
                            "portfolio_unknown_category",
                            "portfolio",
                            record.id,
                            format!("category '{raw}' can be repaired to '{canonical}'"),
                            true,
                        ));
                        resolved_category = Some(canonical.to_string());
                    }
                    _ => issues.push(issue(
                        "portfolio_unknown_category",
                        "portfolio",
                        record.id,
                        format!("category '{raw}' is not in the catalogue"),
                        false,
                    )),
                }
            }
        }
        if let (Some(raw), Some(expected)) =
            (resolved_category.as_deref(), resolved_category.as_deref().and_then(|slug| tables.get(slug)))
        {
            if expected.as_str() != record.table.as_str() {
                issues.push(issue(
                    "portfolio_category_table",
                    "portfolio",
                    record.id,
                    format!("category '{raw}' applies to {expected}, record is a {}", record.table.as_str()),
                    false,
                ));
            }
        }
        let raw_pipeline = text_field(&object, "pipeline_id");
        let raw_stage = text_field(&object, "stage");
        let default = resolved_category.as_deref().and_then(|slug| defaults.get(slug).copied());
        let resolved_pipeline = raw_pipeline
            .as_deref()
            .and_then(|value| Uuid::parse_str(value).ok())
            .filter(|id| {
                pipelines.get(id).is_some_and(|slug| {
                    resolved_category
                        .as_deref()
                        .map_or(true, |category| category == slug.as_str())
                })
            });
        if raw_pipeline.is_some() && resolved_pipeline.is_none() {
            issues.push(issue(
                "portfolio_unknown_pipeline",
                "portfolio",
                record.id,
                "pipeline reference does not resolve for this branch and category".to_string(),
                default.is_some(),
            ));
        }
        if raw_pipeline.is_none() && raw_stage.is_some() {
            match default {
                Some(_) => issues.push(issue(
                    "portfolio_pipeline_missing",
                    "portfolio",
                    record.id,
                    "stage is set without the category pipeline".to_string(),
                    true,
                )),
                None => issues.push(issue(
                    "portfolio_stage_without_pipeline",
                    "portfolio",
                    record.id,
                    "stage is set but no pipeline resolves".to_string(),
                    false,
                )),
            }
        }
        if let (Some(stage), Some(pipeline_id)) = (raw_stage.as_deref(), resolved_pipeline.or(default)) {
            let exists = stages
                .get(&pipeline_id)
                .is_some_and(|entries| entries.iter().any(|entry| entry.key == stage || entry.name == stage));
            if !exists {
                let first = stages.get(&pipeline_id).and_then(|entries| entries.first());
                issues.push(issue(
                    "portfolio_unknown_stage",
                    "portfolio",
                    record.id,
                    format!("stage '{stage}' is not part of the resolved pipeline"),
                    first.is_some(),
                ));
            }
        }
    }
    issues
}
