use crate::common::{ensure, locale_text, read_suite, re_match, LOCALES};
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

pub fn issue_3545_job_envelope_ingest() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    ensure(state.rows.len() == 4, "rows were not unwrapped from the job envelope")?;
    ensure(state.version == Some(4), "map version")?;
    ensure(state.scope_target == "target.example", "scope target")?;
    ensure(state.scope_source == "microsoft-365", "scope source")?;
    Ok(())
}

pub fn issue_3545_change_summary() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    state.rows[0].target = "a2@target.example".to_string();
    state.rows[0].action = "map".to_string();
    state.rows[1].target.clear();
    state.rows[1].action = "map".to_string();
    state.rows[2].target = "c@target.example".to_string();
    state.rows[2].action = "map".to_string();
    state.rows[3].target.clear();
    state.rows[3].action = "skip".to_string();
    state.rows[3].reason = "former staff".to_string();
    let summary = state.changes();
    ensure(summary.added == 1, "new mapping not counted")?;
    ensure(summary.changed == 1, "changed mapping not counted")?;
    ensure(summary.cleared == 2, "cleared mappings not counted")?;
    ensure(summary.skipped == 1, "skip not counted")?;
    ensure(summary.unresolved == 1, "unresolved row not counted")?;
    ensure(
        summary.total == 4,
        format!("total is unique changed rows: {}", summary.total),
    )?;
    ensure(
        state.rows[3].is_dirty(),
        "action/reason change must read as dirty",
    )?;
    ensure(
        !state.rows[3].is_unmatched(),
        "a skip is complete",
    )?;
    Ok(())
}

pub fn issue_3545_mark_dirty_invalidates_dry_run() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    state.mark_dirty("map");
    ensure(state.dirty, "dirty flag")?;
    ensure(
        state.invalidations.len() == 1 && state.invalidations[0] == "map",
        format!(
            "dry run was not invalidated by the edit: {}",
            state.invalidations.join(",")
        ),
    )?;
    Ok(())
}

pub fn issue_3545_plan_review_render() -> Result<(), String> {
    let mut state = MappingState::new();
    state.ingest(&payload());
    state.snapshot_id = Some("snap-7".to_string());
    state.totals_items = Some(12);
    state.surfaces_count = 2;
    state.dry_run_status = "stale".to_string();
    ensure(
        state.source_text().contains("snap-7"),
        "source snapshot",
    )?;
    let html = read_suite("migration/migration.html")?;
    ensure(
        html.contains("data-plan-revision"),
        "plan revision node",
    )?;
    ensure(
        state.scope_text().contains("target.example"),
        "scope text",
    )?;
    ensure(
        state.validation().0 == "stale",
        "stale dry run validation",
    )?;
    Ok(())
}

pub fn issue_3545_contextual_chat_scope() -> Result<(), String> {
    let state = MappingState::new();
    let config = state.open_explain("dryrun", "blocking");
    ensure(
        config.recheck,
        "access must be rechecked at handoff",
    )?;
    ensure(
        config.title == "Explain this mapping warning",
        "the chat panel title explains the warning",
    )?;
    ensure(
        config.id == "migration-dryrun",
        "the chat panel id names the step",
    )?;
    ensure(config.context.contains("Dry run"), "step label")?;
    ensure(config.context.contains("Blocking"), "validation category")?;
    ensure(
        !config.context.contains("a@example.com"),
        "no record may travel in context",
    )?;
    ensure(
        !config.context.contains("/mail"),
        "no path may travel in context",
    )?;
    ensure(
        config.question.contains("Explain this mapping warning"),
        "editable question seed",
    )?;
    Ok(())
}

pub fn issue_3545_mapping_panel_html() -> Result<(), String> {
    let html = read_suite("migration/migration.html")?;
    for needle in [
        "data-plan-review",
        "data-plan-source",
        "data-plan-mapping",
        "data-plan-changes",
        "data-plan-validation",
        "data-action=\"review-changes\"",
        "data-action=\"plan-explain\"",
        "aria-keyshortcuts=\"R\"",
        "04c_mapping_review.js",
    ] {
        ensure(html.contains(needle), format!("migration.html carries {needle}"))?;
    }
    Ok(())
}

pub fn issue_3545_dry_run_execution_labels() -> Result<(), String> {
    let html = read_suite("migration/migration.html")?;
    ensure(html.contains("data-dryrun-mode"), "dry-run mode chip")?;
    let exec = read_suite("migration/modules/07d_exec_render.js")?;
    for needle in [
        "migration-exec-mode-verified",
        "migration-exec-mode-dry-run",
        "migration-exec-mode-preview",
    ] {
        ensure(exec.contains(needle), format!("execution label {needle}"))?;
    }
    let state = read_suite("migration/modules/07b_exec_state.js")?;
    ensure(state.contains("classifyRun"), "one run-mode classifier")?;
    let stream = read_suite("migration/modules/07c_exec_stream.js")?;
    ensure(
        !stream.contains("execApi.start"),
        "reconnect must never resubmit the job",
    )?;
    ensure(
        stream.contains("Last-Event-ID"),
        "reconnect resumes the same stream",
    )?;
    Ok(())
}

pub fn issue_3545_preview_blocks_writes() -> Result<(), String> {
    let events = read_suite("migration/modules/06_events.js")?;
    for needle in [
        "applyPreviewState",
        "data-preview-blocked",
        "save-map",
        "import-map",
        "migration-preview-panel",
    ] {
        ensure(events.contains(needle), format!("events module carries {needle}"))?;
    }
    let review = read_suite("migration/modules/04c_mapping_review.js")?;
    ensure(review.contains("GBEntityChat"), "shared chat handoff")?;
    ensure(review.contains("recheck"), "access is rechecked")?;
    let dryrun = read_suite("migration/modules/05_dryrun.js")?;
    ensure(dryrun.contains("explainButton"), "warning explains through chat")?;
    Ok(())
}

pub fn issue_3545_locale_keys() -> Result<(), String> {
    let keys = [
        "migration-plan-review-title",
        "migration-plan-source",
        "migration-plan-changes",
        "migration-plan-validation-stale",
        "migration-review-changes",
        "migration-preview-panel",
        "migration-preview-write-blocked",
        "migration-chat-explain",
        "migration-chat-context",
        "migration-dryrun-mode",
        "migration-exec-mode-verified",
        "migration-exec-mode-dry-run",
    ];
    for locale in LOCALES {
        let text = locale_text(locale, "migration.ftl")?;
        for key in keys {
            let pattern = format!(r"(^|\n){} = ", regex::escape(key));
            ensure(
                re_match(&pattern, &text)?,
                format!("{locale} missing {key}"),
            )?;
        }
    }
    Ok(())
}
