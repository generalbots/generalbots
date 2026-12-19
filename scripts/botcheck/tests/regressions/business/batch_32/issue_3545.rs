use crate::business::batch_32::batch_common::common::{ensure, locale_text, read_suite, re_match, LOCALES};
use serde_json::{json, Value};
use std::collections::HashSet;

fn pick<'a>(source: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let object = source.as_object()?;
    for key in keys {
        if let Some(value) = object.get(*key) {
            if !value.is_null() {
                return Some(value);
            }
        }
    }
    None
}

fn pick_str(source: &Value, keys: &[&str], fallback: &str) -> String {
    match pick(source, keys) {
        Some(Value::String(value)) if !value.is_empty() => value.clone(),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::Bool(value)) => value.to_string(),
        _ => fallback.to_string(),
    }
}

#[derive(Clone, Debug)]
struct Row {
    id: String,
    address: String,
    target: String,
    saved_target: String,
    action: String,
    saved_action: String,
    reason: String,
    saved_reason: String,
}

impl Row {
    fn is_unmatched(&self) -> bool {
        if matches!(self.action.as_str(), "archive" | "skip") {
            return false;
        }
        if matches!(self.action.as_str(), "unmatched" | "reject") {
            return true;
        }
        self.target.is_empty()
    }

    fn is_dirty(&self) -> bool {
        self.target != self.saved_target
            || self.action != self.saved_action
            || self.reason != self.saved_reason
    }
}

#[derive(Clone, Copy, Debug)]
struct Changes {
    added: usize,
    changed: usize,
    cleared: usize,
    skipped: usize,
    unresolved: usize,
    total: usize,
}

#[derive(Clone, Debug)]
struct ExplainConfig {
    title: String,
    context: String,
    question: String,
    id: String,
    recheck: bool,
}

struct MappingState {
    rows: Vec<Row>,
    version: Option<i64>,
    scope_job_id: Option<String>,
    scope_target: String,
    scope_source: String,
    job_id: Option<String>,
    dirty: bool,
    invalidations: Vec<String>,
    dry_run_status: String,
    engine_checked: bool,
    engine_available: Option<bool>,
    snapshot_id: Option<String>,
    totals_items: Option<i64>,
    items_len: usize,
    surfaces_count: usize,
}

impl MappingState {
    fn new() -> Self {
        Self {
            rows: Vec::new(),
            version: None,
            scope_job_id: None,
            scope_target: String::new(),
            scope_source: String::new(),
            job_id: None,
            dirty: false,
            invalidations: Vec::new(),
            dry_run_status: "none".to_string(),
            engine_checked: false,
            engine_available: None,
            snapshot_id: None,
            totals_items: None,
            items_len: 0,
            surfaces_count: 0,
        }
    }

    fn ingest(&mut self, payload: &Value) {
        let empty = json!({});
        let envelope = if payload.is_object() { payload } else { &empty };
        let job = match envelope.get("job").filter(|value| value.is_object()) {
            Some(value) => value,
            None => envelope,
        };
        let map = pick(envelope, &["map", "mapping"])
            .or_else(|| pick(job, &["map", "mapping"]))
            .cloned()
            .unwrap_or_else(|| json!({}));
        let map = if map.is_object() { map } else { json!({}) };
        let source_rows = pick(&map, &["rows", "identities", "users", "entries"])
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut rows = Vec::new();
        for row in source_rows {
            let address = pick_str(&row, &["address", "primary_address", "email"], "");
            let id = match pick(&row, &["id", "source_id"]) {
                Some(Value::String(value)) if !value.is_empty() => value.clone(),
                Some(Value::Number(value)) => value.to_string(),
                _ => address.clone(),
            };
            let target = pick_str(&row, &["target", "target_address", "targetAddress"], "");
            let default_action = if target.is_empty() { "unmatched" } else { "map" };
            let action = pick_str(&row, &["action", "decision"], default_action);
            let reason = pick_str(&row, &["reason", "transform"], "");
            rows.push(Row {
                id,
                address,
                saved_target: target.clone(),
                target,
                saved_action: action.clone(),
                action,
                saved_reason: reason.clone(),
                reason,
            });
        }
        self.rows = rows;
        self.version = pick(&map, &["version", "map_version"])
            .or_else(|| pick(job, &["map_version"]))
            .and_then(Value::as_i64);
        self.scope_job_id = pick(job, &["id"]).and_then(Value::as_str).map(str::to_string);
        self.scope_target = pick_str(job, &["target_org", "target", "target_org_id"], "");
        self.scope_source = pick_str(job, &["source", "source_kind", "provider"], "");
        self.dirty = false;
    }

    fn changes(&self) -> Changes {
        let mut added = 0;
        let mut changed = 0;
        let mut cleared = 0;
        let mut skipped = 0;
        let mut unresolved = 0;
        let mut touched: HashSet<String> = HashSet::new();
        for row in &self.rows {
            let before = &row.saved_target;
            let after = &row.target;
            let was = &row.saved_action;
            let now = &row.action;
            let key = if !row.id.is_empty() {
                row.id.clone()
            } else {
                row.address.clone()
            };
            if !after.is_empty() && before.is_empty() {
                added += 1;
                touched.insert(key.clone());
            } else if !after.is_empty() && !before.is_empty() && after != before {
                changed += 1;
                touched.insert(key.clone());
            } else if after.is_empty() && !before.is_empty() {
                cleared += 1;
                touched.insert(key.clone());
            } else if !was.is_empty() && !now.is_empty() && was != now && now != "skip" {
                changed += 1;
                touched.insert(key.clone());
            }
            if now == "skip" && (was != "skip" || before != after) {
                skipped += 1;
                touched.insert(key);
            }
            if row.is_unmatched() {
                unresolved += 1;
            }
        }
        Changes {
            added,
            changed,
            cleared,
            skipped,
            unresolved,
            total: touched.len(),
        }
    }

    fn mark_dirty(&mut self, _reason: &str) {
        self.dirty = true;
        self.invalidations.push("map".to_string());
    }

    fn source_text(&self) -> String {
        if self.snapshot_id.is_none() && self.totals_items.is_none() && self.items_len == 0 {
            return "No inventory snapshot loaded.".to_string();
        }
        let count = self.totals_items.unwrap_or(self.items_len as i64);
        let snapshot = self.snapshot_id.as_deref().unwrap_or("—");
        format!(
            "Snapshot {snapshot} · {count} items across {} surfaces",
            self.surfaces_count
        )
    }

    fn scope_text(&self) -> String {
        if self.job_id.is_none() && self.scope_target.is_empty() {
            return "No job scope is selected.".to_string();
        }
        let job = self
            .job_id
            .as_deref()
            .or(self.scope_job_id.as_deref())
            .unwrap_or("—");
        let target = if self.scope_target.is_empty() {
            "not reported"
        } else {
            self.scope_target.as_str()
        };
        format!("Job {job} · target {target}")
    }

    fn validation(&self) -> (&'static str, &'static str, &'static str) {
        if self.engine_checked && self.engine_available == Some(false) {
            return ("unavailable", "Engine unavailable", "blocked");
        }
        match self.dry_run_status.as_str() {
            "ready" => ("ready", "Dry run: Go", "ready"),
            "blocked" => ("blocked", "Dry run: No-go", "blocked"),
            "stale" => ("stale", "Dry run: out of date", "stale"),
            "running" => ("running", "Dry run: validating", "pending"),
            _ => ("none", "Not validated", "pending"),
        }
    }

    fn open_explain(&self, step: &str, category: &str) -> ExplainConfig {
        let step_label = match step {
            "mapping" => "Mapping",
            "dryrun" => "Dry run",
            _ => "Migration",
        };
        let category_label = match category {
            "blocking" => "Blocking",
            "warning" => "Warning",
            _ => "Info",
        };
        ExplainConfig {
            title: "Explain this mapping warning".to_string(),
            context: format!("Step: {step_label} · Validation: {category_label}"),
            question: "Explain this mapping warning".to_string(),
            id: format!("migration-{}", if step.is_empty() { "warning" } else { step }),
            recheck: true,
        }
    }
}

fn payload() -> Value {
    json!({
        "job": {
            "id": "job-3545",
            "target_org": "target.example",
            "source": "microsoft-365",
            "map": {
                "version": 4,
                "rows": [
                    { "id": "u1", "address": "a@example.com", "target": "a@target.example" },
                    { "id": "u2", "address": "b@example.com", "target": "b@target.example" },
                    { "id": "u3", "address": "c@example.com", "target": "" },
                    { "id": "u4", "address": "d@example.com", "target": "d@target.example" }
                ]
            }
        }
    })
}

#[path = "issue_3545/part2.rs"]
mod part2;

pub use self::part2::*;
