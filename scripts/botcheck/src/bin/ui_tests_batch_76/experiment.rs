use std::collections::{BTreeMap, BTreeSet};

pub const GROUPS: [&str; 3] = ["a", "b", "holdout"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weights {
    pub a: i64,
    pub b: i64,
    pub holdout: i64,
}

impl Weights {
    pub fn default_weights() -> Self {
        Self {
            a: 45,
            b: 45,
            holdout: 10,
        }
    }

    fn get(&self, key: &str) -> i64 {
        match key {
            "a" => self.a,
            "b" => self.b,
            _ => self.holdout,
        }
    }

    fn total(&self) -> i64 {
        self.a + self.b + self.holdout
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Metric {
    pub event: String,
    pub window_hours: i64,
}

#[derive(Clone, Debug)]
pub struct PlanInput {
    pub ids: Vec<String>,
    pub list_id: String,
    pub weights: Weights,
    pub variant_a: Variant,
    pub variant_b: Variant,
    pub metric: Metric,
    pub excluded: i64,
}

impl PlanInput {
    pub fn fixture(ids: Vec<String>) -> Self {
        Self {
            ids,
            list_id: "list-1".to_string(),
            weights: Weights::default_weights(),
            variant_a: Variant {
                subject: "Hello".to_string(),
                body: "<p>Hello A</p>".to_string(),
            },
            variant_b: Variant {
                subject: "Hello".to_string(),
                body: "<p>Hello B</p>".to_string(),
            },
            metric: Metric {
                event: "purchase".to_string(),
                window_hours: 72,
            },
            excluded: 4,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Definition {
    pub list_id: String,
    pub weights: Weights,
    pub variant_a: Variant,
    pub variant_b: Variant,
    pub metric: Metric,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub version: String,
    pub groups: BTreeMap<String, Vec<String>>,
    pub counts: BTreeMap<String, i64>,
    pub eligible: i64,
    pub excluded: i64,
    pub roster_hash: String,
    pub remainder_rule: String,
    pub window_hours: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeightCheck {
    pub ok: bool,
    pub total: i64,
    pub weights: Weights,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recheck {
    pub ok: bool,
    pub code: String,
    pub frozen: i64,
    pub preview: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct PlanDiff {
    pub moved: i64,
    pub removed: i64,
    pub added: i64,
    pub counts: BTreeMap<String, (i64, i64)>,
}

#[derive(Clone, Debug, Default)]
pub struct GroupOutcome {
    pub sent: Option<i64>,
    pub conversions: i64,
    pub opens: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Outcomes {
    pub observed_hours: f64,
    pub a: GroupOutcome,
    pub b: GroupOutcome,
    pub holdout: GroupOutcome,
}

impl Outcomes {
    pub fn group(&self, key: &str) -> &GroupOutcome {
        match key {
            "a" => &self.a,
            "b" => &self.b,
            _ => &self.holdout,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Difference {
    pub delta: f64,
    pub low: f64,
    pub high: f64,
    pub significant: bool,
}

#[derive(Clone, Debug)]
pub struct CompareRow {
    pub key: String,
    pub assigned: i64,
    pub conversions: i64,
    pub rate: Option<f64>,
    pub opens: Option<i64>,
    pub opens_measurable: bool,
}

#[derive(Clone, Debug)]
pub struct Lift {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct CompareWindow {
    pub observed_hours: f64,
    pub required_hours: f64,
    pub complete: bool,
}

#[derive(Clone, Debug)]
pub struct Comparison {
    pub present: bool,
    pub code: String,
    pub message: String,
    pub rows: Vec<CompareRow>,
    pub window: Option<CompareWindow>,
    pub deficits: BTreeMap<String, i64>,
    pub arm: Option<Difference>,
    pub lift: Lift,
}

pub fn fixture_ids(count: usize) -> Vec<String> {
    (1..=count).map(|index| format!("c{index:04}")).collect()
}

pub fn weights_of(input: &PlanInput) -> Weights {
    let clean = |value: i64| if value > 0 { value } else { 0 };
    Weights {
        a: clean(input.weights.a),
        b: clean(input.weights.b),
        holdout: clean(input.weights.holdout),
    }
}

pub fn validate_weights(weights: &Weights) -> WeightCheck {
    let clean = Weights {
        a: if weights.a > 0 { weights.a } else { 0 },
        b: if weights.b > 0 { weights.b } else { 0 },
        holdout: if weights.holdout > 0 { weights.holdout } else { 0 },
    };
    let total = clean.total();
    WeightCheck {
        ok: (total - 100).abs() < 0.001 && clean.a > 0 && clean.b > 0 && clean.holdout > 0,
        total,
        weights: clean,
    }
}

fn fnv1a(value: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in value.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn hex8(value: u32) -> String {
    format!("{value:08x}")
}

fn definition_of(input: &PlanInput) -> Definition {
    Definition {
        list_id: input.list_id.clone(),
        weights: weights_of(input),
        variant_a: input.variant_a.clone(),
        variant_b: input.variant_b.clone(),
        metric: input.metric.clone(),
    }
}

fn definition_json(definition: &Definition) -> String {
    let w = &definition.weights;
    format!(
        "{{\"list\":\"{}\",\"weights\":{{\"a\":{},\"b\":{},\"holdout\":{}}},\"variants\":{{\"a\":{{\"subject\":\"{}\",\"body\":\"{}\"}},\"b\":{{\"subject\":\"{}\",\"body\":\"{}\"}}}},\"metric\":{{\"event\":\"{}\",\"window_hours\":{}}}}}",
        definition.list_id,
        w.a,
        w.b,
        w.holdout,
        definition.variant_a.subject,
        definition.variant_a.body,
        definition.variant_b.subject,
        definition.variant_b.body,
        definition.metric.event,
        definition.metric.window_hours
    )
}

pub fn version_of(input: &PlanInput) -> String {
    format!("v{}", hex8(fnv1a(&definition_json(&definition_of(input)))))
}

pub fn unique_ids(ids: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut unique = Vec::new();
    for raw in ids {
        let value = raw.trim();
        if value.is_empty() || seen.contains(value) {
            continue;
        }
        seen.insert(value.to_string());
        unique.push(value.to_string());
    }
    unique
}

pub fn stable_order(ids: &[String], version: &str) -> Vec<String> {
    let mut ordered = unique_ids(ids);
    ordered.sort_by(|left, right| {
        let left_hash = fnv1a(&format!("{version}|{left}"));
        let right_hash = fnv1a(&format!("{version}|{right}"));
        if left_hash != right_hash {
            left_hash.cmp(&right_hash)
        } else {
            left.cmp(right)
        }
    });
    ordered
}

pub fn quotas(total: i64, weights: &Weights) -> BTreeMap<String, i64> {
    let mut result = BTreeMap::new();
    let count = total.max(0);
    let sum = weights.total();
    if count == 0 || sum <= 0 {
        for key in GROUPS {
            result.insert(key.to_string(), 0);
        }
        return result;
    }
    let raw: Vec<f64> = GROUPS
        .iter()
        .map(|key| count as f64 * weights.get(key) as f64 / sum as f64)
        .collect();
    let mut counts: Vec<i64> = raw.iter().map(|value| value.floor() as i64).collect();
    let mut assigned: i64 = counts.iter().sum();
    let mut order: Vec<(usize, f64)> = raw
        .iter()
        .enumerate()
        .map(|(index, value)| (index, value - counts[index] as f64))
        .collect();
    order.sort_by(|left, right| {
        if (right.1 - left.1).abs() > 1e-9 {
            if right.1 > left.1 {
                std::cmp::Ordering::Less
            } else if right.1 < left.1 {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        } else {
            left.0.cmp(&right.0)
        }
    });
    let mut cursor = 0usize;
    while assigned < count {
        counts[order[cursor % order.len()].0] += 1;
        assigned += 1;
        cursor += 1;
    }
    for (index, key) in GROUPS.iter().enumerate() {
        result.insert(key.to_string(), counts[index]);
    }
    result
}


#[path = "experiment_part2.rs"]
mod experiment_part2;
pub use experiment_part2::*;
