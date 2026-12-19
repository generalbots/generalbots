//! Pure rules for XRM pipeline-stage integrity (pipeline_integrity.py).

use crate::xrm_tools::categories::{is_canonical, slug_value, CANONICAL_CATEGORIES};
use crate::xrm_tools::pipeline_catalogue::{default_pipelines, Phase, GLOBAL_STAGES};
use crate::xrm_tools::value::{
    namespace_bytes, obj, parse_int_strict, py_casefold, py_str, py_str_or_empty, row_to_value,
    str_or_empty, uuid5, uuid5_namespace_bytes, Row, Value, NAMESPACE_URL,
};
use serde_json::Number;
use std::collections::{BTreeMap, HashSet};

type GroupKey = (String, Option<String>);

pub struct Update {
    pub id: String,
    pub values: Row,
}

pub struct Insert {
    pub values: Row,
    pub codes: Vec<String>,
}

fn int_value(value: Option<&Value>) -> i64 {
    let value = value.cloned().unwrap_or(Value::Null);
    parse_int_strict(&py_str(&value)).unwrap_or(0)
}

fn flag_value(value: Option<&Value>) -> bool {
    let value = value.cloned().unwrap_or(Value::Null);
    let text = py_casefold(py_str(&value).trim());
    matches!(text.as_str(), "1" | "true" | "yes" | "y")
}

fn group_of(stage: &Row) -> GroupKey {
    let branch = str_or_empty(stage.get("branch_id"));
    let pipeline_raw = str_or_empty(stage.get("pipeline_id"));
    let pipeline = if pipeline_raw.is_empty() { None } else { Some(pipeline_raw) };
    (branch, pipeline)
}

fn sort_key(stage: &Row) -> (i64, String, String) {
    (
        int_value(stage.get("stage_order")),
        str_or_empty(stage.get("name")),
        str_or_empty(stage.get("id")),
    )
}

fn terminal(category: Option<&str>, won: bool) -> Phase {
    let phases: &[Phase] = category
        .and_then(default_pipelines)
        .unwrap_or(&GLOBAL_STAGES);
    for phase in phases {
        if phase.is_won == won && phase.is_lost == !won {
            return *phase;
        }
    }
    if won {
        Phase { key: "won", label: "Won", probability: 100, is_won: true, is_lost: false }
    } else {
        Phase { key: "lost", label: "Lost", probability: 0, is_won: false, is_lost: true }
    }
}

fn unique_key(base: &str, used: &mut HashSet<String>) -> String {
    let raw = slug_value(base);
    let candidate = if raw.is_empty() { "stage".to_string() } else { raw };
    if !used.contains(&candidate) {
        used.insert(candidate.clone());
        return candidate;
    }
    let mut index = 2;
    loop {
        let probe = format!("{candidate}_{index}");
        if !used.contains(&probe) {
            used.insert(probe.clone());
            return probe;
        }
        index += 1;
    }
}

fn namespace_integrity() -> [u8; 16] {
    let _ = namespace_bytes(NAMESPACE_URL);
    uuid5_namespace_bytes("general-bots/xrm/integrity")
}

fn issue(code: &str, table: &str, id: String, detail: String) -> Value {
    obj(vec![
        ("code", Value::String(code.to_string())),
        ("table", Value::String(table.to_string())),
        ("id", Value::String(id)),
        ("detail", Value::String(detail)),
    ])
}

pub fn plan_pipelines(pipelines: &[Row]) -> (Vec<Row>, Vec<Update>, Vec<Value>) {
    let mut normalized = Vec::new();
    let mut updates = Vec::new();
    let mut issues = Vec::new();
    let mut seen_default: HashSet<(String, String)> = HashSet::new();
    let mut sorted: Vec<Row> = pipelines.to_vec();
    sorted.sort_by_key(|row| str_or_empty(row.get("id")));
    for pipeline in sorted {
        let mut row = pipeline;
        let mut values = Row::new();
        let id = str_or_empty(row.get("id"));
        let category = str_or_empty(row.get("category_slug")).trim().to_string();
        if category.is_empty() {
            issues.push(issue(
                "unknown_category",
                "pipelines",
                id.clone(),
                "pipeline has no category".to_string(),
            ));
        } else if !is_canonical(&category) {
            issues.push(issue(
                "unknown_category",
                "pipelines",
                id.clone(),
                category.clone(),
            ));
        }
        if str_or_empty(row.get("name")).trim().is_empty() {
            let fallback = if category.is_empty() { "Pipeline".to_string() } else { category.clone() };
            values.insert("name".to_string(), Value::String(fallback));
        }
        let branch = str_or_empty(row.get("branch_id"));
        if flag_value(row.get("is_default")) && CANONICAL_CATEGORIES.contains(&category.as_str()) {
            let key = (branch, category.clone());
            if seen_default.contains(&key) {
                issues.push(issue(
                    "duplicate_default_pipeline",
                    "pipelines",
                    id.clone(),
                    format!("another default for {category}"),
                ));
            } else {
                seen_default.insert(key);
            }
        }
        if !values.is_empty() {
            for (key, value) in &values {
                row.insert(key.clone(), value.clone());
            }
            updates.push(Update { id, values });
        }
        normalized.push(row);
    }
    (normalized, updates, issues)
}

fn append_inserts(
    group: &mut Vec<Row>,
    group_key: &GroupKey,
    phases: &[Phase],
    start: i64,
    category_of: &BTreeMap<String, String>,
    inserts: &mut Vec<Insert>,
    normalized: &mut Vec<Row>,
) {
    let branch = group_key.0.clone();
    let pipeline = group_key.1.clone();
    let mut used: HashSet<String> = group
        .iter()
        .map(|row| py_casefold(&str_or_empty(row.get("key"))))
        .collect();
    let category = category_of
        .get(pipeline.as_deref().unwrap_or(""))
        .cloned()
        .filter(|value| !value.is_empty());
    for (offset, phase) in phases.iter().enumerate() {
        let index = start + offset as i64;
        let key = unique_key(phase.key, &mut used);
        let mut values = Row::new();
        values.insert(
            "id".to_string(),
            Value::String(uuid5(
                namespace_integrity(),
                &format!("stage:{branch}:{}:{key}", pipeline.as_deref().unwrap_or("")),
            )),
        );
        values.insert("branch_id".to_string(), Value::String(branch.clone()));
        values.insert(
            "pipeline_id".to_string(),
            match &pipeline {
                Some(value) => Value::String(value.clone()),
                None => Value::Null,
            },
        );
        values.insert(
            "category_slug".to_string(),
            match &category {
                Some(value) => Value::String(value.clone()),
                None => Value::Null,
            },
        );
        values.insert("name".to_string(), Value::String(phase.key.to_string()));
        values.insert("key".to_string(), Value::String(key));
        values.insert("label".to_string(), Value::String(phase.label.to_string()));
        values.insert("stage_order".to_string(), Value::Number(Number::from(index)));
        values.insert("probability".to_string(), Value::Number(Number::from(phase.probability)));
        values.insert(
            "is_won".to_string(),
            Value::Number(Number::from(if phase.is_won { 1 } else { 0 })),
        );
        values.insert(
            "is_lost".to_string(),
            Value::Number(Number::from(if phase.is_lost { 1 } else { 0 })),
        );
        values.insert("required_fields".to_string(), Value::String("[]".to_string()));
        inserts.push(Insert {
            values: values.clone(),
            codes: vec!["missing_terminal_stage".to_string()],
        });
        group.push(values.clone());
        normalized.push(values);
    }
}

pub fn plan_stages(
    stages: &[Row],
    pipelines: &[Row],
    seed_missing: bool,
) -> (Vec<Row>, Vec<Update>, Vec<Insert>) {
    let mut category_of: BTreeMap<String, String> = BTreeMap::new();
    let mut branch_of: BTreeMap<String, String> = BTreeMap::new();
    for pipeline in pipelines {
        let id = str_or_empty(pipeline.get("id"));
        let category = str_or_empty(pipeline.get("category_slug")).trim().to_string();
        category_of.insert(id.clone(), category);
        branch_of.insert(id, str_or_empty(pipeline.get("branch_id")));
    }
    let mut groups: BTreeMap<GroupKey, Vec<Row>> = BTreeMap::new();
    for stage in stages {
        groups.entry(group_of(stage)).or_default().push(stage.clone());
    }
    let mut updates: Vec<Update> = Vec::new();
    let mut inserts: Vec<Insert> = Vec::new();
    let mut normalized: Vec<Row> = Vec::new();
    let mut keys: Vec<GroupKey> = groups.keys().cloned().collect();
    keys.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.as_deref().unwrap_or("").cmp(b.1.as_deref().unwrap_or("")))
    });
    for group_key in keys {
        let branch = group_key.0.clone();
        let pipeline = group_key.1.clone();
        let category = category_of
            .get(pipeline.as_deref().unwrap_or(""))
            .cloned()
            .filter(|value| !value.is_empty());
        let mut group = groups.remove(&group_key).unwrap_or_default();
        group.sort_by_key(sort_key);
        let mut used: HashSet<String> = HashSet::new();
        let mut norm_indices: Vec<usize> = Vec::new();
        let original_len = group.len();
        for idx in 0..original_len {
            let mut stage = group[idx].clone();
            let mut values = Row::new();
            let index = idx as i64 + 1;
            if int_value(stage.get("stage_order")) != index {
                values.insert("stage_order".to_string(), Value::Number(Number::from(index)));
            }
            let mut name = str_or_empty(stage.get("name")).trim().to_string();
            if name.is_empty() {
                name = format!("stage_{index}");
                values.insert("name".to_string(), Value::String(name.clone()));
            }
            let old_key = str_or_empty(stage.get("key"));
            let key_source = if old_key.is_empty() { name.clone() } else { old_key.clone() };
            let key = unique_key(&key_source, &mut used);
            if old_key != key {
                values.insert("key".to_string(), Value::String(key));
            }
            if str_or_empty(stage.get("label")).trim().is_empty() {
                values.insert("label".to_string(), Value::String(name));
            }
            let raw_probability = int_value(stage.get("probability"));
            let probability = raw_probability.clamp(0, 100);
            if raw_probability != probability {
                values.insert("probability".to_string(), Value::Number(Number::from(probability)));
            }
            let won = flag_value(stage.get("is_won"));
            let mut lost = flag_value(stage.get("is_lost"));
            if won && lost {
                lost = false;
            }
            if flag_value(stage.get("is_won")) != won {
                values.insert("is_won".to_string(), Value::Number(Number::from(if won { 1 } else { 0 })));
            }
            if flag_value(stage.get("is_lost")) != lost {
                values.insert("is_lost".to_string(), Value::Number(Number::from(if lost { 1 } else { 0 })));
            }
            if won && probability != 100 {
                values.insert("probability".to_string(), Value::Number(Number::from(100)));
            }
            if lost && probability != 0 {
                values.insert("probability".to_string(), Value::Number(Number::from(0)));
            }
            let required_original = str_or_empty(stage.get("required_fields"));
            if required_original != "[]" {
                let raw = stage.get("required_fields").cloned().unwrap_or(Value::Null);
                let parsed_ok = matches!(serde_json::from_str::<Value>(&py_str(&raw)), Ok(Value::Array(_)));
                if !parsed_ok {
                    values.insert("required_fields".to_string(), Value::String("[]".to_string()));
                }
            }
            if !values.is_empty() {
                for (key, value) in &values {
                    stage.insert(key.clone(), value.clone());
                }
                let id = str_or_empty(stage.get("id"));
                updates.push(Update { id, values });
            }
            group[idx] = stage.clone();
            normalized.push(stage);
            norm_indices.push(normalized.len() - 1);
        }
        let mut won_indices: Vec<usize> = (0..group.len())
            .filter(|idx| flag_value(group[*idx].get("is_won")))
            .collect();
        won_indices.sort_by_key(|idx| sort_key(&group[*idx]));
        let mut lost_indices: Vec<usize> = (0..group.len())
            .filter(|idx| flag_value(group[*idx].get("is_lost")))
            .collect();
        lost_indices.sort_by_key(|idx| sort_key(&group[*idx]));
        won_indices = keeper(won_indices, true, &group, category.as_deref());
        lost_indices = keeper(lost_indices, false, &group, category.as_deref());
        for idx in won_indices.iter().skip(1) {
            group[*idx].insert("is_won".to_string(), Value::Number(Number::from(0)));
            let id = str_or_empty(group[*idx].get("id"));
            let mut values = Row::new();
            values.insert("is_won".to_string(), Value::Number(Number::from(0)));
            updates.push(Update { id, values });
            if let Some(norm_idx) = norm_indices.get(*idx) {
                if let Some(row) = normalized.get_mut(*norm_idx) {
                    row.insert("is_won".to_string(), Value::Number(Number::from(0)));
                }
            }
        }
        for idx in lost_indices.iter().skip(1) {
            group[*idx].insert("is_lost".to_string(), Value::Number(Number::from(0)));
            let id = str_or_empty(group[*idx].get("id"));
            let mut values = Row::new();
            values.insert("is_lost".to_string(), Value::Number(Number::from(0)));
            updates.push(Update { id, values });
            if let Some(norm_idx) = norm_indices.get(*idx) {
                if let Some(row) = normalized.get_mut(*norm_idx) {
                    row.insert("is_lost".to_string(), Value::Number(Number::from(0)));
                }
            }
        }
        if won_indices.is_empty() && seed_missing {
            let start = group.len() as i64 + 1;
            append_inserts(
                &mut group,
                &group_key,
                &[terminal(category.as_deref(), true)],
                start,
                &category_of,
                &mut inserts,
                &mut normalized,
            );
        }
        if lost_indices.is_empty() && seed_missing {
            let start = group.len() as i64 + 1;
            append_inserts(
                &mut group,
                &group_key,
                &[terminal(category.as_deref(), false)],
                start,
                &category_of,
                &mut inserts,
                &mut normalized,
            );
        }
        groups.insert((branch, pipeline), group);
    }
    if seed_missing {
        let mut sorted: Vec<Row> = pipelines.to_vec();
        sorted.sort_by_key(|row| str_or_empty(row.get("id")));
        for pipeline in sorted {
            let pipeline_id = str_or_empty(pipeline.get("id"));
            let branch = branch_of.get(&pipeline_id).cloned().unwrap_or_default();
            let lookup_key = (branch.clone(), Some(pipeline_id.clone()));
            if groups.contains_key(&lookup_key) {
                continue;
            }
            let category = category_of.get(&pipeline_id).cloned().unwrap_or_default();
            if let Some(phases) = default_pipelines(&category) {
                let mut new_group: Vec<Row> = Vec::new();
                append_inserts(
                    &mut new_group,
                    &lookup_key,
                    phases,
                    1,
                    &category_of,
                    &mut inserts,
                    &mut normalized,
                );
                groups.insert(lookup_key, new_group);
            }
        }
    }
    (normalized, updates, inserts)
}

fn keeper(mut rows: Vec<usize>, won: bool, group: &[Row], category: Option<&str>) -> Vec<usize> {
    if rows.is_empty() {
        return rows;
    }
    let terminal_phase = terminal(category, won);
    let fallback = if won { "won" } else { "lost" };
    let wanted: HashSet<String> = [
        py_casefold(terminal_phase.key),
        fallback.to_string(),
    ]
    .into_iter()
    .collect();
    let is_preferred = |idx: usize| -> bool {
        let row = &group[idx];
        let key = py_casefold(&str_or_empty(row.get("key")));
        let name = py_casefold(&str_or_empty(row.get("name")));
        wanted.contains(&key) || wanted.contains(&name)
    };
    let preferred: Vec<usize> = rows.iter().copied().filter(|idx| is_preferred(*idx)).collect();
    let mut result = preferred.clone();
    for idx in &rows {
        let in_preferred = preferred
            .iter()
            .any(|pref_idx| group[*idx] == group[*pref_idx]);
        if !in_preferred {
            result.push(*idx);
        }
    }
    rows.clear();
    result
}

pub fn plan_deals(
    deals: &[Row],
    stages: &[Row],
    pipelines: &[Row],
) -> (Vec<Value>, Vec<Value>) {
    let mut by_group: Vec<(GroupKey, Vec<Row>)> = Vec::new();
    for stage in stages {
        let key = group_of(stage);
        if let Some((_, rows)) = by_group.iter_mut().find(|(group_key, _)| *group_key == key) {
            rows.push(stage.clone());
        } else {
            by_group.push((key, vec![stage.clone()]));
        }
    }
    for (_, rows) in &mut by_group {
        rows.sort_by_key(sort_key);
    }
    let mut default: BTreeMap<(String, String), String> = BTreeMap::new();
    for pipeline in pipelines {
        if flag_value(pipeline.get("is_default")) {
            let key = (
                str_or_empty(pipeline.get("branch_id")),
                str_or_empty(pipeline.get("category_slug")),
            );
            default
                .entry(key)
                .or_insert_with(|| str_or_empty(pipeline.get("id")));
        }
    }
    let lookup_default = |branch: &str, category: &str| -> Option<String> {
        if let Some(value) = default.get(&(branch.to_string(), category.to_string())) {
            if !value.is_empty() {
                return Some(value.clone());
            }
        }
        if let Some(value) = default.get(&(String::new(), category.to_string())) {
            if !value.is_empty() {
                return Some(value.clone());
            }
        }
        None
    };
    let mut updates: Vec<Value> = Vec::new();
    let mut issues: Vec<Value> = Vec::new();
    for deal in deals {
        let branch = str_or_empty(deal.get("branch_id"));
        let category = str_or_empty(deal.get("category_slug")).trim().to_string();
        let pipeline_id = lookup_default(&branch, &category);
        let find_group = |key: &GroupKey| -> Option<Vec<Row>> {
            by_group
                .iter()
                .find(|(group_key, rows)| *group_key == *key && !rows.is_empty())
                .map(|(_, rows)| rows.clone())
        };
        let mut scope = find_group(&(branch.clone(), pipeline_id.clone()));
        if scope.is_none() {
            scope = find_group(&(branch.clone(), None));
        }
        let mut scope = match scope {
            Some(scope) => scope,
            None => Vec::new(),
        };
        if scope.is_empty() {
            for (group_key, rows) in &by_group {
                if group_key.0 == branch {
                    scope.extend(rows.iter().cloned());
                }
            }
        }
        if scope.is_empty() {
            issues.push(issue(
                "no_pipeline_stages",
                "deals",
                str_or_empty(deal.get("id")),
                "no stage to resolve a deal".to_string(),
            ));
            continue;
        }
        let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
        for (idx, stage) in scope.iter().enumerate() {
            by_id.insert(str_or_empty(stage.get("id")), idx);
        }
        let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
        for (idx, stage) in scope.iter().enumerate() {
            let name = py_casefold(&str_or_empty(stage.get("name")));
            by_name.entry(name).or_insert(idx);
            let key = py_casefold(&str_or_empty(stage.get("key")));
            by_name.entry(key).or_insert(idx);
        }
        let wanted = py_casefold(str_or_empty(deal.get("stage")).trim());
        let deal_stage_id = str_or_empty(deal.get("stage_id"));
        let resolved = if let Some(idx) = by_id.get(&deal_stage_id) {
            *idx
        } else if let Some(idx) = by_name.get(&wanted) {
            *idx
        } else {
            0
        };
        let stage = &scope[resolved];
        let mut desired: Vec<(&str, Value)> = Vec::new();
        desired.push(("stage_id", Value::String(str_or_empty(stage.get("id")))));
        desired.push(("stage", Value::String(str_or_empty(stage.get("name")))));
        desired.push((
            "probability",
            Value::Number(Number::from(int_value(stage.get("probability")))),
        ));
        desired.push((
            "won",
            Value::Number(Number::from(if flag_value(stage.get("is_won")) { 1 } else { 0 })),
        ));
        let mut values = Row::new();
        for (name, value) in &desired {
            let current = deal.get(*name).map(py_str).unwrap_or_default();
            if current != py_str(value) {
                values.insert((*name).to_string(), value.clone());
            }
        }
        if !values.is_empty() {
            let mut codes = vec!["deal_stage_mismatch".to_string()];
            if resolved == 0 && !by_id.contains_key(&deal_stage_id) {
                codes.push("unmapped_deal_stage".to_string());
            }
            updates.push(obj(vec![
                ("id", Value::String(str_or_empty(deal.get("id")))),
                ("values", row_to_value(&values)),
                (
                    "codes",
                    Value::Array(codes.into_iter().map(Value::String).collect()),
                ),
            ]));
        }
    }
    (updates, issues)
}

pub fn _unused() {
    let _ = py_str_or_empty;
}
