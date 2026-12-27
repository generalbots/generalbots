//! Deterministic A/B assignment, hashing and quota helpers (#4732).
//!
//! Mirrors `botui/ui/suite/js/campaigns/10_experiment.js`: FNV-1a over UTF-16
//! code units, the same definition JSON field order, largest-remainder quotas
//! and stable ordering by `hash(version|contactId)`.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};
use uuid::Uuid;

const EPSILON: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentGroup {
    VariantA,
    VariantB,
    Holdout,
}

impl ExperimentGroup {
    pub fn key(self) -> &'static str {
        match self {
            Self::VariantA => "a",
            Self::VariantB => "b",
            Self::Holdout => "holdout",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExperimentWeights {
    pub a: f64,
    pub b: f64,
    pub holdout: f64,
}

impl ExperimentWeights {
    pub fn total(self) -> f64 {
        self.a + self.b + self.holdout
    }

    pub fn validate(self) -> bool {
        self.a.is_finite()
            && self.b.is_finite()
            && self.holdout.is_finite()
            && self.a > 0.0
            && self.b > 0.0
            && self.holdout > 0.0
            && (self.total() - 100.0).abs() < EPSILON
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExperimentCounts {
    pub a: usize,
    pub b: usize,
    pub holdout: usize,
}

#[derive(Debug, Clone)]
pub struct ExperimentAssignment {
    pub version: String,
    pub groups: HashMap<Uuid, ExperimentGroup>,
    pub counts: ExperimentCounts,
    pub variant_b_subject: Option<String>,
    pub variant_b_body: Option<String>,
}

impl ExperimentAssignment {
    pub fn group(&self, contact_id: Uuid) -> Option<ExperimentGroup> {
        self.groups.get(&contact_id).copied()
    }

    pub fn variant_content<'a>(
        &'a self,
        contact_id: Uuid,
        subject: &'a str,
        body: &'a str,
    ) -> (&'a str, &'a str) {
        if self.group(contact_id) == Some(ExperimentGroup::VariantB) {
            (
                self.variant_b_subject.as_deref().unwrap_or(subject),
                self.variant_b_body.as_deref().unwrap_or(body),
            )
        } else {
            (subject, body)
        }
    }

    pub fn summary(&self) -> Value {
        json!({
            "version": self.version,
            "groups": {
                "a": self.counts.a,
                "b": self.counts.b,
                "holdout": self.counts.holdout,
            }
        })
    }
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

fn js_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0 {
        format!("{}", value as i64)
    } else {
        serde_json::to_string(&value).unwrap_or_else(|_| "0".to_string())
    }
}

/// JSON.stringify-compatible definition order for the browser plan hash.
pub fn definition_json(
    list_id: &str,
    weights: ExperimentWeights,
    variant_a_subject: &str,
    variant_a_body: &str,
    variant_b_subject: &str,
    variant_b_body: &str,
    metric_event: &str,
    window_hours: f64,
) -> String {
    format!(
        "{{\"list\":{},\"weights\":{{\"a\":{},\"b\":{},\"holdout\":{}}},\"variants\":{{\"a\":{{\"subject\":{},\"body\":{}}},\"b\":{{\"subject\":{},\"body\":{}}}}},\"metric\":{{\"event\":{},\"window_hours\":{}}}}}",
        json_string(list_id),
        js_number(weights.a),
        js_number(weights.b),
        js_number(weights.holdout),
        json_string(variant_a_subject),
        json_string(variant_a_body),
        json_string(variant_b_subject),
        json_string(variant_b_body),
        json_string(metric_event),
        js_number(window_hours),
    )
}

fn raw_hash(value: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in value.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

/// FNV-1a over UTF-16 code units, prefixed with the planner's `v` version tag.
pub fn fnv1a_hex(value: &str) -> String {
    format!("v{:08x}", raw_hash(value))
}

pub fn version_for_definition(
    list_id: &str,
    weights: ExperimentWeights,
    variant_a_subject: &str,
    variant_a_body: &str,
    variant_b_subject: &str,
    variant_b_body: &str,
    metric_event: &str,
    window_hours: f64,
) -> String {
    let body = definition_json(
        list_id,
        weights,
        variant_a_subject,
        variant_a_body,
        variant_b_subject,
        variant_b_body,
        metric_event,
        window_hours,
    );
    fnv1a_hex(&body)
}

pub fn roster_hash(ids: &[Uuid]) -> String {
    let mut values: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    values.sort();
    values.dedup();
    format!("{:08x}", raw_hash(&values.join(",")))
}

fn quotas(total: usize, weights: ExperimentWeights) -> [usize; 3] {
    let sum = weights.total();
    if total == 0 || sum <= 0.0 {
        return [0, 0, 0];
    }
    let raw = [
        total as f64 * weights.a / sum,
        total as f64 * weights.b / sum,
        total as f64 * weights.holdout / sum,
    ];
    let mut counts = [
        raw[0].floor() as usize,
        raw[1].floor() as usize,
        raw[2].floor() as usize,
    ];
    let mut assigned = counts[0] + counts[1] + counts[2];
    let mut order: Vec<(usize, f64)> = raw
        .iter()
        .enumerate()
        .map(|(index, value)| (index, value - counts[index] as f64))
        .collect();
    order.sort_by(|left, right| {
        if (right.1 - left.1).abs() > EPSILON {
            right.1
                .partial_cmp(&left.1)
                .unwrap_or(std::cmp::Ordering::Equal)
        } else {
            left.0.cmp(&right.0)
        }
    });
    let mut cursor = 0usize;
    while assigned < total {
        let index = order[cursor % order.len()].0;
        counts[index] += 1;
        assigned += 1;
        cursor += 1;
    }
    counts
}

pub fn assign_ids(
    version: &str,
    weights: ExperimentWeights,
    ids: &[Uuid],
) -> (HashMap<Uuid, ExperimentGroup>, ExperimentCounts) {
    let mut seen = HashSet::new();
    let mut ordered: Vec<(Uuid, String, u32)> = Vec::new();
    for id in ids {
        if !seen.insert(*id) {
            continue;
        }
        let key = id.to_string();
        let order = raw_hash(&format!("{version}|{key}"));
        ordered.push((*id, key, order));
    }
    ordered.sort_by(|left, right| {
        left.2
            .cmp(&right.2)
            .then_with(|| left.1.cmp(&right.1))
    });
    let counts = quotas(ordered.len(), weights);
    let mut groups = HashMap::with_capacity(ordered.len());
    for (index, (id, _, _)) in ordered.iter().enumerate() {
        let group = if index < counts[0] {
            ExperimentGroup::VariantA
        } else if index < counts[0] + counts[1] {
            ExperimentGroup::VariantB
        } else {
            ExperimentGroup::Holdout
        };
        groups.insert(*id, group);
    }
    (
        groups,
        ExperimentCounts {
            a: counts[0],
            b: counts[1],
            holdout: counts[2],
        },
    )
}

pub fn variant_content(
    assignment: Option<&ExperimentAssignment>,
    contact_id: Uuid,
    subject: &str,
    body: &str,
) -> (String, String) {
    match assignment {
        Some(assignment) => {
            let (subject, body) = assignment.variant_content(contact_id, subject, body);
            (subject.to_string(), body.to_string())
        }
        None => (subject.to_string(), body.to_string()),
    }
}
