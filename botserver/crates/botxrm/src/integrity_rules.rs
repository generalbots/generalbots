//! #3343 — pure rules for pipeline/portfolio integrity.
//!
//! A portfolio record (account or contact) points at a pipeline through
//! `custom_fields.pipeline_id` and at a phase through `custom_fields.stage`.
//! The write paths inherit both from the category catalogue, but imports,
//! category edits and pipeline clones can leave a record pointing at a
//! pipeline of another category or at a stage that no longer exists. This
//! module audits a snapshot and repairs the references without deleting rows:
//! an unresolvable reference is reported, never guessed.

use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct IntegrityIssue {
    pub code: &'static str,
    pub entity: &'static str,
    pub record_id: Uuid,
    pub detail: String,
    pub repairable: bool,
}

#[derive(Debug, Clone)]
pub struct CategoryRecord {
    pub id: Uuid,
    pub slug: String,
    pub applies_to: String,
    pub default_pipeline_id: Option<Uuid>,
    pub is_active: bool,
}

#[derive(Debug, Clone)]
pub struct PipelineRecord {
    pub id: Uuid,
    pub category_slug: String,
    pub entity_type: String,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct StageRecord {
    pub id: Uuid,
    pub pipeline_id: Option<Uuid>,
    pub name: String,
    pub key: Option<String>,
    pub stage_order: i32,
    pub probability: i32,
}

impl StageRecord {
    pub fn stage_key(&self) -> String {
        match self.key.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
            Some(key) => key.to_string(),
            None => self.name.trim().to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortfolioTable {
    Account,
    Contact,
}

impl PortfolioTable {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Contact => "contact",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PortfolioRecord {
    pub id: Uuid,
    pub table: PortfolioTable,
    pub category_slug: Option<String>,
    pub custom_fields: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub categories: Vec<CategoryRecord>,
    pub pipelines: Vec<PipelineRecord>,
    pub stages: Vec<StageRecord>,
    pub portfolios: Vec<PortfolioRecord>,
}

#[derive(Debug, Default)]
pub struct RepairPlan {
    pub actions: Vec<IntegrityIssue>,
    pub skipped: Vec<IntegrityIssue>,
}

pub(crate) fn issue(
    code: &'static str,
    entity: &'static str,
    record_id: Uuid,
    detail: String,
    repairable: bool,
) -> IntegrityIssue {
    IntegrityIssue {
        code,
        entity,
        record_id,
        detail,
        repairable,
    }
}

pub(crate) fn pipeline_by_id(snapshot: &Snapshot, id: Uuid) -> Option<&PipelineRecord> {
    snapshot.pipelines.iter().find(|pipeline| pipeline.id == id)
}

pub(crate) fn default_pipelines(snapshot: &Snapshot) -> HashMap<String, Uuid> {
    let mut defaults = HashMap::new();
    for category in snapshot.categories.iter().filter(|row| row.is_active) {
        let declared = category
            .default_pipeline_id
            .filter(|id| {
                snapshot
                    .pipelines
                    .iter()
                    .any(|pipeline| pipeline.id == *id && pipeline.category_slug == category.slug)
            })
            .or_else(|| {
                snapshot
                    .pipelines
                    .iter()
                    .find(|pipeline| pipeline.category_slug == category.slug && pipeline.is_default)
                    .map(|pipeline| pipeline.id)
            })
            .or_else(|| {
                snapshot
                    .pipelines
                    .iter()
                    .find(|pipeline| pipeline.category_slug == category.slug)
                    .map(|pipeline| pipeline.id)
            });
        if let Some(id) = declared {
            defaults.entry(category.slug.clone()).or_insert(id);
        }
    }
    defaults
}

pub(crate) fn known_slugs(snapshot: &Snapshot) -> HashSet<String> {
    snapshot
        .categories
        .iter()
        .filter(|row| row.is_active)
        .map(|row| row.slug.clone())
        .collect()
}

pub(crate) fn applies_to(snapshot: &Snapshot) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for category in snapshot.categories.iter().filter(|row| row.is_active) {
        map.entry(category.slug.clone())
            .or_insert_with(|| category.applies_to.clone());
    }
    map
}

pub(crate) fn stage_map(snapshot: &Snapshot) -> HashMap<Uuid, Vec<StageEntry>> {
    let mut map: HashMap<Uuid, Vec<StageEntry>> = HashMap::new();
    for stage in &snapshot.stages {
        let Some(pipeline_id) = stage.pipeline_id else {
            continue;
        };
        map.entry(pipeline_id).or_default().push(StageEntry {
            key: stage.stage_key(),
            name: stage.name.clone(),
            order: stage.stage_order,
        });
    }
    for stages in map.values_mut() {
        stages.sort_by(|left, right| {
            left.order
                .cmp(&right.order)
                .then_with(|| left.key.cmp(&right.key))
        });
    }
    map
}

#[derive(Debug, Clone)]
pub(crate) struct StageEntry {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) order: i32,
}

pub(crate) fn custom_object(record: &PortfolioRecord) -> Map<String, Value> {
    record
        .custom_fields
        .as_ref()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

pub(crate) fn text_field(object: &Map<String, Value>, key: &str) -> Option<String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}
