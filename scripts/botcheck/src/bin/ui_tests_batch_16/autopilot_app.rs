//! Autopilot app state, translation helpers and text projections.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::autopilot_state::{
    autopilot_state, bind_runs, default_hint, default_label, explicit_key_result_id,
    js_number_string, number_value, strings, target_key, truthy_string, AutopilotInfo, Binding,
};
use super::common::translate_template;


#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAutopilot {
    pub state: &'static str,
    pub info: AutopilotInfo,
    pub run: Option<Value>,
    pub binding: Option<Binding>,
}

pub struct AutopilotApp {
    pub selected_objective: Option<Value>,
    pub runs_by_objective: BTreeMap<String, Vec<Value>>,
    pub autopilot_by_kr: BTreeMap<String, Binding>,
    pub warnings: Vec<(String, String)>,
    pub console_warnings: Vec<String>,
    warned: BTreeSet<String>,
    pub empty_i18n: bool,
}

impl AutopilotApp {
    pub fn new(empty_i18n: bool) -> Self {
        Self {
            selected_objective: None,
            runs_by_objective: BTreeMap::new(),
            autopilot_by_kr: BTreeMap::new(),
            warnings: Vec::new(),
            console_warnings: Vec::new(),
            warned: BTreeSet::new(),
            empty_i18n,
        }
    }

    pub fn raw_translate(
        &self,
        key: &str,
        fallback: Option<&str>,
        params: &[(&str, &str)],
    ) -> String {
        if self.empty_i18n {
            return String::new();
        }
        let base = match strings(key) {
            Some(value) => value.to_string(),
            None => match fallback {
                Some(value) => value.to_string(),
                None => key.to_string(),
            },
        };
        translate_template(&base, params)
    }

    pub fn translate(
        &self,
        key: &str,
        fallback: &str,
        params: &[(&str, &str)],
    ) -> String {
        let value = self.raw_translate(key, Some(fallback), params);
        let text = value.trim();
        if !text.is_empty() && text != key {
            text.to_string()
        } else {
            fallback.to_string()
        }
    }

    pub fn state_label(&self, state_name: &str) -> String {
        let key = match state_name {
            "running" => "goals-autopilot-state-running",
            "paused" => "goals-autopilot-state-paused",
            "failed" => "goals-autopilot-state-failed",
            "done" => "goals-autopilot-state-done",
            _ => "goals-autopilot-state-manual",
        };
        let value = self.translate(key, default_label(state_name), &[]);
        if value.is_empty() {
            default_label(state_name).to_string()
        } else {
            value
        }
    }

    pub fn state_hint(&self, state_name: &str) -> String {
        let key = match state_name {
            "running" => "goals-autopilot-running-hint",
            "paused" => "goals-autopilot-paused-hint",
            "failed" => "goals-autopilot-failed-hint",
            "done" => "goals-autopilot-done-hint",
            _ => "goals-autopilot-manual-hint",
        };
        self.translate(key, default_hint(state_name), &[])
    }

    pub fn reason_text(&self, run: &Value) -> String {
        let raw = truthy_string(run, "reason").unwrap_or_default();
        if raw.is_empty() {
            return String::new();
        }
        let known = match raw.as_str() {
            "paused" => Some(("goals-autopilot-reason-owner", "Paused by the owner")),
            "stopped" => Some(("goals-autopilot-reason-stopped", "Run stopped")),
            "failure_limit" | "program_failed" | "run_timeout" => {
                Some(("goals-autopilot-reason-failure", "Paused after repeated failures"))
            }
            "objective_archived" => Some((
                "goals-autopilot-reason-archived",
                "Paused because the objective is archived",
            )),
            "checkpoint_budget" => Some(("goals-autopilot-reason-budget", "Paused at the checkpoint budget")),
            _ => None,
        };
        if let Some((key, fallback)) = known {
            self.translate(key, fallback, &[])
        } else {
            let fallback = format!("Reason: {raw}");
            self.translate("goals-autopilot-reason-generic", &fallback, &[("reason", &raw)])
        }
    }

    pub fn program_text(&self, run: &Value) -> String {
        let reference = truthy_string(run, "program_ref").unwrap_or_default();
        if reference.is_empty() {
            return self.translate("goals-autopilot-program-none", "Metric source", &[]);
        }
        if let Some(rest) = reference.strip_prefix("tool:") {
            rest.to_string()
        } else {
            reference
        }
    }

    pub fn failure_text(&self, run: &Value) -> String {
        let failures = number_value(run.get("failure_count"));
        let max = number_value(run.get("max_failures"));
        let failures = match failures {
            Some(value) if value.is_finite() && value > 0.0 => value,
            _ => return String::new(),
        };
        let count = js_number_string(failures);
        match max {
            Some(value) if value.is_finite() && value > 0.0 => {
                let max_text = js_number_string(value);
                let fallback = format!("Failures: {count} of {max_text}");
                self.translate(
                    "goals-autopilot-failure-ratio",
                    &fallback,
                    &[("count", &count), ("max", &max_text)],
                )
            }
            _ => {
                let fallback = format!("Failures: {count}");
                self.translate(
                    "goals-autopilot-failure-count",
                    &fallback,
                    &[("count", &count)],
                )
            }
        }
    }

    pub fn last_run_text(&self, run: &Value) -> String {
        let at = truthy_string(run, "last_run_at").unwrap_or_default();
        if at.is_empty() {
            return String::new();
        }
        let fallback = format!("Last run: {at}");
        self.translate("goals-autopilot-last-run", &fallback, &[("when", &at)])
    }

    pub fn last_output_text(&self, run: &Value) -> String {
        let raw = truthy_string(run, "last_output").unwrap_or_default();
        if raw.is_empty() {
            return String::new();
        }
        let collapsed = raw.split_whitespace().collect::<Vec<&str>>().join(" ");
        let clipped = if collapsed.chars().count() > 140 {
            let mut head: String = collapsed.chars().take(137).collect();
            head.push('…');
            head
        } else {
            collapsed
        };
        let fallback = format!("Last output: {clipped}");
        self.translate(
            "goals-autopilot-last-output",
            &fallback,
            &[("text", &clipped)],
        )
    }

    pub fn detail_text(&self, run: &Value) -> String {
        [self.last_run_text(run), self.failure_text(run), self.program_text(run)]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<String>>()
            .join(" · ")
    }

    pub fn bind_for_objective(&mut self, objective: Option<&Value>) -> BTreeMap<String, Binding> {
        let subject = match objective {
            Some(value) => Some(value.clone()),
            None => self.selected_objective.clone(),
        };
        let Some(subject) = subject else {
            return BTreeMap::new();
        };
        let Some(id) = subject.get("id").and_then(Value::as_str).map(str::to_string) else {
            return BTreeMap::new();
        };
        let runs = self
            .runs_by_objective
            .get(&id)
            .cloned()
            .unwrap_or_default();
        let key_results = subject
            .get("key_results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let map = bind_runs(&key_results, &runs);
        let mut warnings = Vec::new();
        for (kr_id, binding) in &map {
            let info = autopilot_state(Some(&binding.run));
            if !info.warning.is_empty() {
                warnings.push((kr_id.clone(), info.warning));
            }
        }
        self.autopilot_by_kr = map.clone();
        self.warnings = warnings;
        map
    }

    pub fn ingest_runs(&mut self, objective_id: &str, runs: Vec<Value>) {
        if !objective_id.is_empty() {
            self.runs_by_objective.insert(objective_id.to_string(), runs);
        }
        let selected_id = self
            .selected_objective
            .as_ref()
            .and_then(|objective| objective.get("id"))
            .and_then(Value::as_str)
            .map(str::to_string);
        if selected_id.as_deref() == Some(objective_id) {
            self.bind_for_objective(None);
        }
    }

    pub fn autopilot_for_kr(&self, kr_id: &str) -> Option<&Binding> {
        self.autopilot_by_kr.get(kr_id)
    }

    pub fn run_matches_key_result(&self, run: &Value, kr_id: &str) -> bool {
        if kr_id.is_empty() {
            return false;
        }
        if let Some(explicit) = explicit_key_result_id(run) {
            return explicit == kr_id;
        }
        let key_results = match self
            .selected_objective
            .as_ref()
            .and_then(|objective| objective.get("key_results"))
            .and_then(Value::as_array)
        {
            Some(list) => list,
            None => return false,
        };
        let kr = match key_results.iter().find(|kr| {
            kr.get("id")
                .and_then(Value::as_str)
                .map(|id| id == kr_id)
                .unwrap_or(false)
        }) {
            Some(kr) => kr,
            None => return false,
        };
        let key = target_key(kr.get("target_value"));
        if key.is_empty() {
            return false;
        }
        let same_target = key_results
            .iter()
            .filter(|entry| target_key(entry.get("target_value")) == key)
            .count();
        same_target == 1 && target_key(run.get("target_value")) == key
    }

    fn warn_unknown(&mut self, info: &AutopilotInfo, run: Option<&Value>) {
        if info.warning.is_empty() || info.warning == "no_run" {
            return;
        }
        let run_id = run
            .and_then(|value| value.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("?");
        let key = format!("{run_id}|{}", info.warning);
        if !self.warned.insert(key) {
            return;
        }
        let run_label = run
            .and_then(|value| value.get("id"))
            .map(|value| match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            })
            .unwrap_or_else(|| "undefined".to_string());
        self.console_warnings
            .push(format!("[goals] autopilot: {} for run {run_label}", info.warning));
    }

    pub fn state_of(&mut self, kr: &Value) -> ResolvedAutopilot {
        let binding = kr
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| self.autopilot_by_kr.get(id).cloned());
        let run = binding.as_ref().map(|entry| entry.run.clone());
        let info = autopilot_state(run.as_ref());
        self.warn_unknown(&info, run.as_ref());
        ResolvedAutopilot {
            state: info.state,
            info,
            run,
            binding,
        }
    }

    pub fn accessible_name(&mut self, kr: &Value) -> String {
        let resolved = self.state_of(kr);
        let fallback_state = default_label(resolved.state).to_string();
        let state_label = self.state_label(resolved.state);
        let fallback = format!("Autopilot: {fallback_state}");
        let base = self.translate(
            "goals-autopilot-a11y",
            &fallback,
            &[("state", &state_label)],
        );
        let base = if base.is_empty() { fallback } else { base };
        let mut parts = vec![base];
        if let Some(run) = &resolved.run {
            let detail = self.detail_text(run);
            if !detail.is_empty() {
                parts.push(detail);
            }
            let reason = self.reason_text(run);
            if !reason.is_empty() {
                parts.push(reason);
            }
            let output = self.last_output_text(run);
            if !output.is_empty() {
                parts.push(output);
            }
        }
        if resolved.info.warning.starts_with("unknown_status") {
            let status = if resolved.info.raw_status.is_empty() {
                "?".to_string()
            } else {
                resolved.info.raw_status.clone()
            };
            let fallback = format!("Unknown run status: {status}");
            parts.push(self.translate(
                "goals-autopilot-unknown",
                &fallback,
                &[("status", &status)],
            ));
        }
        let name = parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<String>>()
            .join(" · ");
        let trimmed = name.trim();
        if trimmed.is_empty() {
            format!("Autopilot: {fallback_state}")
        } else {
            trimmed.to_string()
        }
    }
}
