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

pub fn roster_hash(ids: &[String]) -> String {
    let mut unique = unique_ids(ids);
    unique.sort();
    hex8(fnv1a(&unique.join(",")))
}

fn count_of(counts: &BTreeMap<String, i64>, key: &str) -> i64 {
    match counts.get(key) {
        Some(value) => *value,
        None => 0,
    }
}

pub fn build_plan(input: &PlanInput) -> Plan {
    let definition = definition_of(input);
    let version = version_of(input);
    let ordered = stable_order(&input.ids, &version);
    let counts = quotas(ordered.len() as i64, &definition.weights);
    let count_a = count_of(&counts, "a") as usize;
    let count_b = count_of(&counts, "b") as usize;
    let mut groups = BTreeMap::new();
    groups.insert("a".to_string(), ordered[..count_a].to_vec());
    groups.insert(
        "b".to_string(),
        ordered[count_a..count_a + count_b].to_vec(),
    );
    groups.insert("holdout".to_string(), ordered[count_a + count_b..].to_vec());
    Plan {
        version,
        groups,
        counts,
        eligible: ordered.len() as i64,
        excluded: input.excluded.max(0),
        roster_hash: roster_hash(&ordered),
        remainder_rule: "largest-remainder".to_string(),
        window_hours: definition.metric.window_hours,
    }
}

fn group_index(plan: &Plan) -> BTreeMap<String, String> {
    let mut index = BTreeMap::new();
    for key in GROUPS {
        if let Some(ids) = plan.groups.get(key) {
            for id in ids {
                index.insert(id.clone(), key.to_string());
            }
        }
    }
    index
}

pub fn memberships(plan: &Plan) -> BTreeMap<String, String> {
    group_index(plan)
}

pub fn diff_plans(previous: &Plan, next: &Plan) -> PlanDiff {
    let before = group_index(previous);
    let after = group_index(next);
    let mut moved = 0;
    let mut removed = 0;
    for (id, group) in &before {
        match after.get(id) {
            None => removed += 1,
            Some(next_group) if next_group != group => moved += 1,
            Some(_) => {}
        }
    }
    let added = after.keys().filter(|id| !before.contains_key(*id)).count() as i64;
    let mut counts = BTreeMap::new();
    for key in GROUPS {
        counts.insert(
            key.to_string(),
            (
                count_of(&previous.counts, key),
                count_of(&next.counts, key),
            ),
        );
    }
    PlanDiff {
        moved,
        removed,
        added,
        counts,
    }
}

pub fn recheck_eligible(plan_eligible: i64, preview: Option<i64>) -> Recheck {
    match preview {
        None => Recheck {
            ok: true,
            code: "unchecked".to_string(),
            frozen: plan_eligible,
            preview: None,
        },
        Some(value) => {
            let preview = value.max(0);
            let frozen = plan_eligible.max(0);
            Recheck {
                ok: frozen == preview,
                code: if frozen == preview { "match" } else { "drift" }.to_string(),
                frozen,
                preview: Some(preview),
            }
        }
    }
}

fn difference(
    first: i64,
    first_total: i64,
    second: i64,
    second_total: i64,
) -> Option<Difference> {
    if first_total == 0 || second_total == 0 {
        return None;
    }
    let first_rate = first as f64 / first_total as f64;
    let second_rate = second as f64 / second_total as f64;
    let standard_error = (first_rate * (1.0 - first_rate) / first_total as f64
        + second_rate * (1.0 - second_rate) / second_total as f64)
        .sqrt();
    let delta = first_rate - second_rate;
    let low = delta - 1.96 * standard_error;
    let high = delta + 1.96 * standard_error;
    Some(Difference {
        delta,
        low,
        high,
        significant: low > 0.0 || high < 0.0,
    })
}

fn points(value: f64) -> String {
    if !value.is_finite() {
        return "0.0".to_string();
    }
    format!("{:.1}", value * 100.0)
}

fn empty_comparison() -> Comparison {
    Comparison {
        present: false,
        code: "no-outcomes".to_string(),
        message: "No outcomes loaded; no winner can be declared.".to_string(),
        rows: Vec::new(),
        window: None,
        deficits: BTreeMap::from([("a".to_string(), 0), ("b".to_string(), 0)]),
        arm: None,
        lift: Lift {
            code: "unavailable".to_string(),
            message: String::new(),
        },
    }
}

pub fn compare(plan: &Plan, outcomes: Option<&Outcomes>, min_sample: i64) -> Comparison {
    let outcomes = match outcomes {
        Some(value) => value,
        None => return empty_comparison(),
    };
    let required_hours = plan.window_hours as f64;
    let observed_hours = outcomes.observed_hours;
    let window_complete = observed_hours.is_finite() && observed_hours >= required_hours;
    let mut rows = Vec::new();
    for key in GROUPS {
        let raw = outcomes.group(key);
        let assigned = count_of(&plan.counts, key);
        let conversions = raw.conversions.max(0);
        let opens = if key == "holdout" {
            None
        } else {
            raw.opens.map(|value| value.max(0))
        };
        rows.push(CompareRow {
            key: key.to_string(),
            assigned,
            conversions,
            rate: if assigned > 0 {
                Some(conversions as f64 / assigned as f64)
            } else {
                None
            },
            opens,
            opens_measurable: key != "holdout",
        });
    }
    let deficit_a = (min_sample - rows[0].assigned).max(0);
    let deficit_b = (min_sample - rows[1].assigned).max(0);
    let insufficient = deficit_a > 0 || deficit_b > 0;
    let mut deficits = BTreeMap::new();
    deficits.insert("a".to_string(), deficit_a);
    deficits.insert("b".to_string(), deficit_b);
    let arm = difference(
        rows[1].conversions,
        rows[1].assigned,
        rows[0].conversions,
        rows[0].assigned,
    );
    let incremental = difference(
        rows[0].conversions + rows[1].conversions,
        rows[0].assigned + rows[1].assigned,
        rows[2].conversions,
        rows[2].assigned,
    );
    let mut code = "no-difference".to_string();
    let mut message = String::new();
    if !window_complete {
        code = "window-incomplete".to_string();
        message = format!(
            "Observation window incomplete: {} of {} h. No winner yet.",
            if observed_hours.is_finite() { observed_hours } else { 0.0 },
            required_hours
        );
    } else if insufficient {
        code = "insufficient-sample".to_string();
        message = format!(
            "Insufficient sample size: {} more contacts needed per arm. No winner yet.",
            deficit_a.max(deficit_b)
        );
    } else if match &incremental {
        Some(value) => value.low <= 0.0,
        None => true,
    } {
        code = "no-incremental-lift".to_string();
        let low = match &incremental {
            Some(value) => points(value.low),
            None => "—".to_string(),
        };
        let high = match &incremental {
            Some(value) => points(value.high),
            None => "—".to_string(),
        };
        message = format!(
            "No incremental lift over the holdout, so neither variant can be declared a winner (95% interval {low} to {high})."
        );
    } else if match &arm {
        Some(value) => value.low > 0.0,
        None => false,
    } {
        code = "b-wins".to_string();
        if let Some(value) = &arm {
            message = format!(
                "Variant B is ahead by {} percentage points (95% interval {} to {}).",
                points(value.delta),
                points(value.low),
                points(value.high)
            );
        }
    } else if match &arm {
        Some(value) => value.high < 0.0,
        None => false,
    } {
        code = "a-wins".to_string();
        if let Some(value) = &arm {
            message = format!(
                "Variant A is ahead by {} percentage points (95% interval {} to {}).",
                points(-value.delta),
                points(-value.high),
                points(-value.low)
            );
        }
    } else {
        let low = match &arm {
            Some(value) => points(value.low),
            None => "—".to_string(),
        };
        let high = match &arm {
            Some(value) => points(value.high),
            None => "—".to_string(),
        };
        message = format!(
            "The difference is within the noise (95% interval {low} to {high}). No winner."
        );
    }
    let mut lift = Lift {
        code: "unavailable".to_string(),
        message: String::new(),
    };
    if window_complete && !insufficient {
        if let Some(value) = &incremental {
            if value.low > 0.0 {
                lift.code = "incremental-lift".to_string();
                lift.message = format!(
                    "The holdout confirms {} percentage points of incremental lift (95% interval {} to {}).",
                    points(value.delta),
                    points(value.low),
                    points(value.high)
                );
            } else {
                lift.code = "no-lift".to_string();
                lift.message = format!(
                    "No incremental lift over the holdout (95% interval {} to {}).",
                    points(value.low),
                    points(value.high)
                );
            }
        }
    }
    Comparison {
        present: true,
        code,
        message,
        rows,
        window: Some(CompareWindow {
            observed_hours: if observed_hours.is_finite() {
                observed_hours
            } else {
                0.0
            },
            required_hours,
            complete: window_complete,
        }),
        deficits,
        arm,
        lift,
    }
}
