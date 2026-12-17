//! Rust port of botui/ui/suite/goals/tests/3228_automation_fallback_test.js
//! (mirrors goals/modules/07_links.js deep-link routing).

use std::collections::BTreeMap;

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyResult {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Objective {
    pub id: String,
    pub key_results: Vec<KeyResult>,
}

#[derive(Debug, Default)]
pub struct App {
    pub objectives: Vec<Objective>,
    pub selected_objective: Option<Objective>,
    pub calls: Vec<Value>,
}

impl App {
    pub fn select_objective(&mut self, id: &str) {
        self.selected_objective = self
            .objectives
            .iter()
            .find(|objective| objective.id == id)
            .cloned();
        self.calls.push(json!(["selectObjective", id]));
    }

    pub fn switch_goals_view(&mut self, view: &str, keep_filter: bool) {
        self.calls
            .push(json!(["switchGoalsView", view, { "keepFilter": keep_filter }]));
    }

    pub fn open_runs_for_key_result(&mut self, id: &str) {
        self.calls.push(json!(["openRunsForKeyResult", id]));
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeepLinkParams {
    pub okr_id: String,
    pub kr_id: String,
    pub tab: String,
}

pub struct DeepLinkModule {
    pub app: App,
    pub listeners: BTreeMap<String, usize>,
    pub window_params: DeepLinkParams,
    pub location_search: String,
}

fn form_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &value[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        if bytes[index] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[index]);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

impl DeepLinkModule {
    pub fn new(app: App, window_params: DeepLinkParams, location_search: &str) -> Self {
        let mut module = Self {
            app,
            listeners: BTreeMap::new(),
            window_params,
            location_search: location_search.to_string(),
        };
        // `document.addEventListener("gb:deep-link", ...)`
        *module
            .listeners
            .entry("gb:deep-link".to_string())
            .or_insert(0) += 1;
        let params = module.deep_link_params();
        if !params.okr_id.is_empty() {
            open_target(&mut module.app, &params, 20);
        }
        module
    }

    pub fn deep_link_params(&self) -> DeepLinkParams {
        let mut out = DeepLinkParams {
            okr_id: self.window_params.okr_id.clone(),
            kr_id: self.window_params.kr_id.clone(),
            tab: self.window_params.tab.clone(),
        };
        if let Some(query) = self.location_search.strip_prefix('?') {
            for pair in query.split('&') {
                let Some((key, value)) = pair.split_once('=') else {
                    continue;
                };
                let decoded = form_decode(value);
                match key {
                    "okr_id" if out.okr_id.is_empty() => out.okr_id = decoded,
                    "kr_id" if out.kr_id.is_empty() => out.kr_id = decoded,
                    "tab" if out.tab.is_empty() => out.tab = decoded,
                    _ => {}
                }
            }
        }
        out
    }

    pub fn dispatch_deep_link(&mut self, params: &DeepLinkParams) {
        let mut merged = self.deep_link_params();
        if !params.okr_id.is_empty() {
            merged.okr_id = params.okr_id.clone();
        }
        if !params.kr_id.is_empty() {
            merged.kr_id = params.kr_id.clone();
        }
        if !params.tab.is_empty() {
            merged.tab = params.tab.clone();
        }
        if !merged.okr_id.is_empty() {
            open_target(&mut self.app, &merged, 20);
        }
    }
}

fn open_key_result(app: &mut App, kr_id: &str, tries_left: i32) {
    let found = app
        .selected_objective
        .as_ref()
        .map(|objective| objective.key_results.iter().any(|kr| kr.id == kr_id))
        .unwrap_or(false);
    if found {
        app.open_runs_for_key_result(kr_id);
        return;
    }
    if tries_left <= 0 {
        return;
    }
    // `window.setTimeout(fn, 300)` runs synchronously in the test harness.
    open_key_result(app, kr_id, tries_left - 1);
}

fn open_target(app: &mut App, params: &DeepLinkParams, tries_left: i32) {
    if params.okr_id.is_empty() {
        return;
    }
    let found = app
        .objectives
        .iter()
        .any(|objective| objective.id == params.okr_id);
    if found {
        app.select_objective(&params.okr_id);
        if !params.tab.is_empty() {
            app.switch_goals_view(&params.tab, true);
        }
        if !params.kr_id.is_empty() {
            open_key_result(app, &params.kr_id, 20);
        }
        return;
    }
    if tries_left <= 0 {
        return;
    }
    open_target(app, params, tries_left - 1);
}

#[cfg(test)]
mod tests {
    use super::super::common::{count_matches, read_repo_file};
    use super::*;

    const OBJECTIVE_ID: &str = "objective-3228";
    const KEY_RESULT_ID: &str = "kr-3228";

    fn fixture_app() -> App {
        App {
            objectives: vec![Objective {
                id: OBJECTIVE_ID.to_string(),
                key_results: vec![KeyResult {
                    id: KEY_RESULT_ID.to_string(),
                    title: "Automate the report".to_string(),
                }],
            }],
            selected_objective: None,
            calls: Vec::new(),
        }
    }

    #[test]
    fn fallback_lands_on_runs_tab_and_keeps_key_result_context() {
        let module = DeepLinkModule::new(
            fixture_app(),
            DeepLinkParams {
                okr_id: OBJECTIVE_ID.to_string(),
                tab: "runs".to_string(),
                kr_id: KEY_RESULT_ID.to_string(),
            },
            "",
        );
        let expected = json!([
            ["selectObjective", OBJECTIVE_ID],
            ["switchGoalsView", "runs", { "keepFilter": true }],
            ["openRunsForKeyResult", KEY_RESULT_ID]
        ]);
        assert_eq!(Value::Array(module.app.calls.clone()), expected);
        assert_eq!(
            module.listeners.get("gb:deep-link").copied(),
            Some(1),
            "one gb:deep-link listener is registered"
        );
    }

    #[test]
    fn query_params_and_event_merge_supply_missing_context() {
        let mut module = DeepLinkModule::new(
            fixture_app(),
            DeepLinkParams::default(),
            &format!("?kr_id={KEY_RESULT_ID}&tab=runs"),
        );
        module.dispatch_deep_link(&DeepLinkParams {
            okr_id: OBJECTIVE_ID.to_string(),
            ..DeepLinkParams::default()
        });
        let expected = json!([
            ["selectObjective", OBJECTIVE_ID],
            ["switchGoalsView", "runs", { "keepFilter": true }],
            ["openRunsForKeyResult", KEY_RESULT_ID]
        ]);
        assert_eq!(Value::Array(module.app.calls), expected);
    }

    #[test]
    fn shipped_links_module_keeps_the_contract() {
        let source = match read_repo_file("botui/ui/suite/goals/modules/07_links.js") {
            Ok(source) => source,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        assert_eq!(
            count_matches(&source, "document.addEventListener(\"gb:deep-link\""),
            1
        );
        assert!(source.contains("app.selectObjective(objectiveId)"));
        assert!(source.contains("app.switchGoalsView(String(params.tab), { keepFilter: true })"));
        assert!(!source.contains("setTimeout"), "no timer-driven reselection");
        assert!(source.contains("lookupKeyResult(krId)"), "single kr_id resolves via authorized read");
        assert!(
            source.contains("if (tab === \"runs\")"),
            "only an explicit Runs link opens Runs"
        );
        assert!(source.contains("goals-link-filtered"), "filtered target is explained");
        assert!(source.contains("goals-link-archived"), "archived target is explained");
        assert!(source.contains("goals-link-removed"), "removed target is explained");
        assert!(source.contains("goals-link-inaccessible"), "inaccessible target is explained");
    }
}
