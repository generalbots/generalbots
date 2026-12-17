//! Conservative JSON extraction and raw WBS payload shapes (#4289).

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use super::errors::{malformed, oversized_validation, GenerationFailure};
use super::normalize::parse_tasks;
use super::types::*;
use super::MAX_WBS_TASKS;

const MAX_JSON_CANDIDATES: usize = 8;

fn push_unique(candidates: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty() || candidates.iter().any(|known| known == trimmed) {
        return;
    }
    if candidates.len() < MAX_JSON_CANDIDATES {
        candidates.push(trimmed.to_string());
    }
}

fn fenced_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("```") {
        let after_open = &rest[open + 3..];
        let Some(newline) = after_open.find('\n') else {
            break;
        };
        let body = &after_open[newline + 1..];
        let Some(close) = body.find("```") else {
            break;
        };
        blocks.push(body[..close].trim().to_string());
        rest = &body[close + 3..];
    }
    blocks
}

fn balanced_blocks(text: &str, open: char, close: char) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        if character == '"' {
            in_string = true;
        } else if character == open {
            if depth == 0 {
                start = index;
            }
            depth += 1;
        } else if character == close && depth > 0 {
            depth -= 1;
            if depth == 0 {
                let end = index + character.len_utf8();
                if end > start {
                    blocks.push(text[start..end].to_string());
                }
            }
        }
    }
    blocks
}

fn json_candidates(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    push_unique(&mut candidates, trimmed);
    for block in fenced_blocks(trimmed) {
        push_unique(&mut candidates, &block);
    }
    for block in balanced_blocks(trimmed, '{', '}') {
        push_unique(&mut candidates, &block);
    }
    for block in balanced_blocks(trimmed, '[', ']') {
        push_unique(&mut candidates, &block);
    }
    candidates
}

fn parse_payload(raw: &str) -> Result<Value, GenerationFailure> {
    for candidate in json_candidates(raw) {
        let Ok(value) = serde_json::from_str::<Value>(&candidate) else {
            continue;
        };
        let has_envelope = value.is_array()
            || value.get("tasks").is_some()
            || value.get("work_breakdown").is_some()
            || value.get("draft_tasks").is_some()
            || value.get("items").is_some();
        if has_envelope {
            return Ok(value);
        }
    }
    Err(malformed("unreadable_json"))
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawWbsTask {
    #[serde(default)]
    pub(super) id: Option<String>,
    #[serde(default)]
    pub(super) key: Option<String>,
    #[serde(default)]
    pub(super) source_uid: Option<String>,
    #[serde(default)]
    pub(super) name: Option<String>,
    #[serde(default)]
    pub(super) description: Option<String>,
    #[serde(default)]
    pub(super) deliverable: Option<String>,
    #[serde(default, alias = "acceptanceCriteria")]
    pub(super) acceptance_criteria: Vec<String>,
    #[serde(default, alias = "type")]
    pub(super) kind: Option<String>,
    #[serde(default)]
    pub(super) effort: Option<RawEffort>,
    #[serde(default, alias = "estimatedHours")]
    pub(super) estimated_hours: Option<f32>,
    #[serde(default, alias = "disciplines")]
    pub(super) required_disciplines: Vec<String>,
    #[serde(default, alias = "requiredQualifications")]
    pub(super) required_qualifications: Vec<String>,
    #[serde(default, alias = "resourceDemand")]
    pub(super) resource_demand: Vec<RoleDemand>,
    #[serde(default, alias = "duration", alias = "durationDays")]
    pub(super) duration_days: Option<u32>,
    #[serde(default, alias = "leadTimeDays")]
    pub(super) lead_time_days: Option<u32>,
    #[serde(default, alias = "parentId")]
    pub(super) parent_id: Option<String>,
    #[serde(default, alias = "parentKey", alias = "parent", alias = "parentWbs")]
    pub(super) parent_key: Option<String>,
    #[serde(default, alias = "siblingOrder")]
    pub(super) sibling_order: Option<u32>,
    #[serde(default)]
    pub(super) wbs: Option<String>,
    #[serde(default, alias = "outlineLevel")]
    pub(super) outline_level: Option<u32>,
    #[serde(default, alias = "ownerId")]
    pub(super) owner_id: Option<Uuid>,
    #[serde(default, alias = "milestoneOwner")]
    pub(super) milestone_owner: Option<Uuid>,
    #[serde(default, alias = "goalId")]
    pub(super) goal_id: Option<Uuid>,
    #[serde(default, alias = "approvalGate")]
    pub(super) is_approval_gate: Option<bool>,
    #[serde(default, alias = "illustrativeGate")]
    pub(super) illustrative_gate: Option<bool>,
    #[serde(default)]
    pub(super) locked: Option<bool>,
    #[serde(default)]
    pub(super) manual: Option<bool>,
    #[serde(default)]
    pub(super) pinned: Option<bool>,
    #[serde(default, alias = "allowOverlap")]
    pub(super) allow_overlap: Option<bool>,
    #[serde(default, alias = "startConstraint")]
    pub(super) start_constraint: Option<NaiveDate>,
    #[serde(default, alias = "actualStart")]
    pub(super) actual_start: Option<NaiveDate>,
    #[serde(default, alias = "actualFinish")]
    pub(super) actual_finish: Option<NaiveDate>,
    #[serde(default, alias = "percentComplete")]
    pub(super) percent_complete: Option<u8>,
    #[serde(default)]
    pub(super) notes: Option<String>,
    #[serde(default)]
    pub(super) dependencies: Vec<RawDependency>,
    #[serde(default, alias = "predecessorIds")]
    pub(super) predecessor_ids: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawEffort {
    #[serde(default, alias = "lowHours")]
    pub(super) low_hours: Option<f32>,
    #[serde(default, alias = "highHours")]
    pub(super) high_hours: Option<f32>,
    #[serde(default)]
    pub(super) confidence: Option<f32>,
    #[serde(default)]
    pub(super) provenance: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawDependency {
    #[serde(default, alias = "predecessorId")]
    pub(super) predecessor_id: Option<String>,
    #[serde(default)]
    pub(super) predecessor_key: Option<String>,
    #[serde(default)]
    pub(super) predecessor_wbs: Option<String>,
    #[serde(default)]
    pub(super) predecessor_name: Option<String>,
    #[serde(default, alias = "predecessor", alias = "from")]
    pub(super) predecessor_ref: Option<String>,
    #[serde(default, alias = "linkType", alias = "type", alias = "dependencyType")]
    pub(super) dependency_type: Option<String>,
    #[serde(default, alias = "lag", alias = "lagDays")]
    pub(super) lag_days: Option<i32>,
    #[serde(default)]
    pub(super) hard: Option<bool>,
    #[serde(default, alias = "allowOverlap")]
    pub(super) allow_overlap: Option<bool>,
}

fn raw_items(value: Value) -> Result<Vec<RawWbsTask>, GenerationFailure> {
    let items = match value {
        Value::Array(items) => items,
        Value::Object(mut object) => match object
            .remove("tasks")
            .or_else(|| object.remove("work_breakdown"))
            .or_else(|| object.remove("draft_tasks"))
            .or_else(|| object.remove("items"))
        {
            Some(Value::Array(items)) => items,
            Some(_) => return Err(malformed("tasks_not_array")),
            None => return Err(malformed("tasks_missing")),
        },
        _ => return Err(malformed("unreadable_json")),
    };
    if items.is_empty() {
        return Err(malformed("no_tasks"));
    }
    if items.len() > MAX_WBS_TASKS {
        return Err(GenerationFailure::Validation(oversized_validation(
            items.len(),
        )));
    }
    items
        .into_iter()
        .map(|item| {
            serde_json::from_value::<RawWbsTask>(item)
                .map_err(|_| malformed("malformed_task"))
        })
        .collect()
}

pub(super) fn parse_raw_tasks(
    raw: &str,
    seed: &str,
    existing: &[PlanningTask],
) -> Result<Vec<PlanningTask>, GenerationFailure> {
    let value = parse_payload(raw)?;
    let raws = raw_items(value)?;
    parse_tasks(raws, seed, existing)
}
