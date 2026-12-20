//! Deterministic Rust model for `69_connect_params.js`, `70_connect_refresh.js`,
//! `71_connect_lineage.js` and `72_connect_boot.js`.

use super::connect_core_model::{empty_state, field, js_string, js_truthy};
use super::connect_feed_model::{no_credential_scan, refresh_now};
use super::connect_ui_model::{Ctx, QUERY_TYPES};
use serde_json::{json, Value};

pub fn short_time(iso: &Value) -> String {
    if !js_truthy(iso) {
        return String::new();
    }
    let raw = js_string(iso);
    let clipped: String = raw.chars().take(16).collect();
    clipped.replacen('T', " ", 1)
}

pub fn status_text(status: &str) -> String {
    if status == "success" {
        "{sheet-connect-status-success}".to_string()
    } else if status == "failed" {
        "{sheet-connect-status-failed}".to_string()
    } else {
        "{sheet-connect-status-never}".to_string()
    }
}

pub fn feed_state() -> Value {
    let mut state = empty_state();
    if let Some(map) = state.as_object_mut() {
        map.insert(
            "connectors".to_string(),
            json!([{
                "id": "c1", "name": "Feed c1", "type": "csv",
                "config": {"url": "https://data.example.com/feed"},
                "createdAt": "2026-01-01T00:00:00.000Z"
            }]),
        );
        map.insert("activeConnectorId".to_string(), json!("c1"));
    }
    state
}

pub fn snapshot_state() -> Value {
    let mut state = feed_state();
    let sample = super::connect_feed_model::sample_feed(None);
    let columns = field(&sample, "columns");
    let rows = field(&sample, "rows");
    let lineage = field(&sample, "lineage");
    let row_count = rows.as_array().map(|items| items.len()).unwrap_or(0);
    if let Some(map) = state.as_object_mut() {
        map.insert(
            "snapshot".to_string(),
            json!({
                "createdAt": "2026-03-01T06:00:00.000Z",
                "connectorId": "c1",
                "sourceLabel": "Feed c1",
                "columns": columns,
                "rows": rows,
                "lineage": lineage,
                "rowCount": row_count,
                "stepsApplied": 0,
                "stale": false,
                "simulated": false,
                "provenance": "authenticated-connector"
            }),
        );
    }
    state
}

pub fn params_input_count(state: &Value) -> usize {
    field(state, "parameters")
        .as_array()
        .map(|items| items.len())
        .unwrap_or(0)
}

pub fn params_defaults(state: &Value) -> Vec<String> {
    field(state, "parameters")
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|parameter| js_string(&field(parameter, "defaultValue")))
                .collect()
        })
        .unwrap_or_default()
}

pub fn params_defaults_disabled() -> bool {
    true
}

pub fn param_change(state: &mut Value, index: usize, value: &str, ctx: &mut Ctx) -> bool {
    let mut parameters = field(state, "parameters").as_array().cloned().unwrap_or_default();
    let target_id = match parameters.get(index) {
        Some(parameter) => field(parameter, "id"),
        None => return false,
    };
    for parameter in parameters.iter_mut() {
        if field(parameter, "id") == target_id {
            if let Some(map) = parameter.as_object_mut() {
                map.insert("value".to_string(), json!(value));
            }
        }
    }
    if let Some(map) = state.as_object_mut() {
        map.insert("parameters".to_string(), Value::Array(parameters));
    }
    ctx.set_status("sheet-connect-param-saved", false);
    true
}

pub fn params_reset(state: &mut Value, ctx: &mut Ctx) {
    let mut parameters = field(state, "parameters").as_array().cloned().unwrap_or_default();
    for parameter in parameters.iter_mut() {
        let default_value = field(parameter, "defaultValue");
        if let Some(map) = parameter.as_object_mut() {
            map.insert("value".to_string(), default_value);
        }
    }
    if let Some(map) = state.as_object_mut() {
        map.insert("parameters".to_string(), Value::Array(parameters));
    }
    ctx.set_status("sheet-connect-param-reset-done", false);
    ctx.rerender();
}

pub fn refresh_model(state: &mut Value, ctx: &mut Ctx) -> Value {
    let result = refresh_now(state);
    let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ok {
        ctx.set_status("sheet-connect-refresh-failed", true);
    } else {
        ctx.set_status("sheet-connect-refresh-ok", false);
        ctx.rerender();
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshRenderFlags {
    pub unavailable_note: bool,
    pub refresh_disabled: bool,
    pub has_table: bool,
    pub no_snapshot_note: bool,
    pub stale: bool,
}

pub fn refresh_render_flags(state: &Value) -> RefreshRenderFlags {
    let has_snapshot = field(state, "snapshot").is_object();
    let offline = js_truthy(&field(state, "offline"));
    RefreshRenderFlags {
        unavailable_note: true,
        refresh_disabled: true,
        has_table: has_snapshot,
        no_snapshot_note: !has_snapshot,
        stale: offline && has_snapshot,
    }
}

pub fn step_label(state: &Value, step_id: Option<&str>) -> String {
    let id = match step_id {
        None => return "{sheet-connect-lineage-source-step}".to_string(),
        Some(value) if value.is_empty() || value == "source" => {
            return "{sheet-connect-lineage-source-step}".to_string();
        }
        Some(value) => value,
    };
    let steps = field(state, "steps");
    let found = steps.as_array().and_then(|items| {
        items
            .iter()
            .find(|step| js_string(&field(step, "id")) == id)
            .cloned()
    });
    let step = match found {
        Some(value) => value,
        None => return id.to_string(),
    };
    let step_type = js_string(&field(&step, "type"));
    for &(value, key, _) in QUERY_TYPES {
        if value == step_type.as_str() {
            return format!("{{{key}}}");
        }
    }
    step_type
}

pub fn select_cell(state: &mut Value, row: usize, col: usize) -> bool {
    let snapshot = field(state, "snapshot");
    let lineage_row = snapshot
        .get("lineage")
        .and_then(|lineage| lineage.as_array())
        .and_then(|rows| rows.get(row))
        .and_then(|line| line.as_array())
        .cloned();
    let line = match lineage_row {
        Some(found) => found,
        None => return false,
    };
    let cell = line.get(col).cloned().unwrap_or_else(|| json!({}));
    let step_id = match cell.get("stepId") {
        Some(value) if js_truthy(value) => value.clone(),
        _ => json!("source"),
    };
    let source_field = match cell.get("sourceField") {
        Some(value) if js_truthy(value) => value.clone(),
        _ => json!(""),
    };
    if let Some(map) = state.as_object_mut() {
        map.insert(
            "selectedCell".to_string(),
            json!({
                "row": row,
                "col": col,
                "stepId": step_id,
                "sourceField": source_field
            }),
        );
    }
    true
}

pub fn run_check(state: &mut Value, ctx: &mut Ctx) -> Value {
    let result = no_credential_scan(state);
    let pass = result.get("pass").and_then(|v| v.as_bool()).unwrap_or(false);
    if pass {
        ctx.set_status("sheet-connect-check-pass", false);
    } else {
        ctx.set_status("sheet-connect-check-fail", true);
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineageRenderFlags {
    pub has_grid: bool,
    pub has_panel: bool,
}

pub fn lineage_render_flags(state: &Value) -> LineageRenderFlags {
    LineageRenderFlags {
        has_grid: field(state, "snapshot").is_object(),
        has_panel: field(state, "selectedCell").is_object(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootModel {
    pub tabs: Vec<&'static str>,
    pub active: String,
    pub open: bool,
    pub role: String,
    pub aria_modal: String,
    pub status_role: String,
    pub status_live: String,
    pub i18n_key: String,
    pub i18n_text: String,
}

impl BootModel {
    pub fn new() -> Self {
        Self {
            tabs: vec!["connectors", "query", "parameters", "refresh", "lineage"],
            active: "connectors".to_string(),
            open: false,
            role: "dialog".to_string(),
            aria_modal: "true".to_string(),
            status_role: "status".to_string(),
            status_live: "polite".to_string(),
            i18n_key: "sheet-connect-local-note".to_string(),
            i18n_text: String::new(),
        }
    }

    pub fn switch_tab(&mut self, id: &str) {
        self.active = id.to_string();
    }

    pub fn active_tab(&self) -> String {
        self.active.clone()
    }

    pub fn tab_selected(&self, id: &str) -> bool {
        self.active == id
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }

    pub fn relocalize(&mut self) {
        self.i18n_text = format!("{{{}}}", self.i18n_key);
    }

    pub fn root_connected(&self) -> bool {
        self.open
    }
}
