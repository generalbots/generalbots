//! DOM half of the Rust port of
//! botui/ui/suite/goals/tests/3218_goal_picker_test.js

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::common::js_encode_uri_component;
use super::goal_picker_model::{
    attach_request, detach_request, filter_objectives, picker_model, PickerState,
};
use super::mini_dom::Dom;

const NONE: usize = usize::MAX;

fn goal_t(key: &str, fallback: &str) -> String {
    let found = match key {
        "app-goals-name" => "Goals",
        "goals-link-add" => "Link to objective",
        "goals-link-picker-label" => "Search objectives",
        "goals-link-placeholder" => "Search objectives…",
        "goals-link-empty" => "No objectives yet.",
        "goals-link-empty-action" => "Create an objective",
        "goals-link-empty-search" => "No objective matches that search.",
        "goals-link-detach" => "Unlink objective",
        "goals-link-load-failed" => "Objectives are unavailable right now.",
        "goals-link-saved" => "Objective linked.",
        "goals-link-removed" => "Objective unlinked.",
        "goals-link-attach-failed" => "Could not link the objective.",
        "goals-link-detach-failed" => "Could not unlink the objective.",
        "chat-link-goal" => "Link to goal",
        _ => fallback,
    };
    found.to_string()
}

#[derive(Debug, Clone)]
pub struct RecordedCall {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
enum PickerAction {
    ToggleAdd,
    AttachOption { objective_id: String, title: String },
    DetachGoal { objective_id: String },
    InputChanged,
    OpenGoals,
    OpenLink { link: String },
}

pub struct ScenarioOptions {
    pub objectives: Vec<Value>,
    pub attached: Vec<Value>,
}

pub struct Picker {
    pub dom: Dom,
    listeners: BTreeMap<(usize, String), PickerAction>,
    subject: String,
    id: String,
    root: usize,
    chip_list: usize,
    add_btn: usize,
    popover: usize,
    input: usize,
    list: usize,
    empty_node: usize,
    empty_text: usize,
    empty_action: usize,
    status_node: usize,
    goals: Vec<Value>,
    objectives: Vec<Value>,
    objectives_loaded: bool,
    query: String,
    open: bool,
    pub calls: Vec<RecordedCall>,
    objectives_source: Vec<Value>,
    attached_source: Vec<Value>,
    pub toasts: Vec<String>,
    pub opened_links: Vec<String>,
    pub goals_opened: usize,
}

fn goal_a() -> Value {
    json!({
        "id": "11111111-1111-4111-8111-111111111111",
        "title": "Grow ARR to 5M",
        "visibility": "team"
    })
}

impl Picker {
    pub fn scenario(options: ScenarioOptions) -> Self {
        Self {
            dom: Dom::new(),
            listeners: BTreeMap::new(),
            subject: String::new(),
            id: String::new(),
            root: NONE,
            chip_list: NONE,
            add_btn: NONE,
            popover: NONE,
            input: NONE,
            list: NONE,
            empty_node: NONE,
            empty_text: NONE,
            empty_action: NONE,
            status_node: NONE,
            goals: Vec::new(),
            objectives: Vec::new(),
            objectives_loaded: false,
            query: String::new(),
            open: false,
            calls: Vec::new(),
            objectives_source: options.objectives,
            attached_source: options.attached,
            toasts: Vec::new(),
            opened_links: Vec::new(),
            goals_opened: 0,
        }
    }

    fn listen(&mut self, node: usize, event: &str, action: PickerAction) {
        self.listeners.insert((node, event.to_string()), action);
    }

    fn el(&mut self, tag: &str, class_name: &str, attrs: &[(&str, &str)]) -> usize {
        let id = self.dom.create_element(tag);
        if !class_name.is_empty() {
            self.dom.set_class(id, class_name);
        }
        for (name, value) in attrs {
            self.dom.set_attr(id, name, value);
        }
        id
    }

    fn status(&mut self, message: &str) {
        if self.status_node != NONE {
            self.dom.set_text(self.status_node, message);
        }
    }

    fn scripted_fetch(&mut self, method: &str, url: &str, body: Option<Value>) -> Value {
        self.calls.push(RecordedCall {
            url: url.to_string(),
            method: method.to_string(),
            body,
        });
        if url.starts_with("/api/goals/objectives") {
            return Value::Array(self.objectives_source.clone());
        }
        if url.starts_with("/api/goals/links") {
            if method == "POST" {
                return json!({ "subject": "ticket:T-1", "goals": [goal_a()] });
            }
            if method == "DELETE" {
                return json!({ "subject": "ticket:T-1", "goals": [] });
            }
            return json!({ "subject": "ticket:T-1", "goals": self.attached_source.clone() });
        }
        Value::Null
    }

    fn ensure_objectives(&mut self) {
        if self.objectives_loaded {
            return;
        }
        let payload = self.scripted_fetch("GET", "/api/goals/objectives?limit=200", None);
        let raw = payload.as_array().cloned().unwrap_or_default();
        self.objectives = filter_objectives(&raw, "");
        self.objectives_loaded = true;
    }

    fn set_goals(&mut self, goals: Vec<Value>) {
        self.goals = goals;
        self.render();
    }

    fn render(&mut self) {
        if self.root == NONE {
            return;
        }
        let model = picker_model(&PickerState {
            goals: self.goals.clone(),
            objectives: self.objectives.clone(),
            objectives_loaded: self.objectives_loaded,
            query: self.query.clone(),
        });
        self.render_chips(&model.chips);
        self.render_options(&model.options, &model.empty);
        if self.input != NONE {
            let expanded = if self.open { "true" } else { "false" };
            self.dom.set_attr(self.input, "aria-expanded", expanded);
        }
        if let Some(node) = self.dom.nodes.get_mut(self.popover) {
            node.hidden = !self.open;
        }
        if let Some(node) = self.dom.nodes.get_mut(self.list) {
            node.hidden = !self.open;
        }
    }

    fn render_chips(&mut self, chips: &[super::goal_picker_model::Chip]) {
        if self.chip_list == NONE {
            return;
        }
        while let Some(child) = self.dom.first_child(self.chip_list) {
            self.dom.remove_child(self.chip_list, child);
        }
        for chip in chips {
            let item = self.el("li", "gb-goal-chip-item", &[]);
            let link = chip.link.clone();
            let button = self.el(
                "button",
                "gb-related-chip",
                &[
                    ("type", "button"),
                    ("data-gb-link", &chip.link),
                    ("data-gb-kind", "goal"),
                    ("title", &chip.title),
                ],
            );
            let title = self.el("span", "gb-related-chip-title", &[]);
            self.dom.set_text(title, &chip.title);
            let app = self.el(
                "span",
                "gb-related-chip-app",
                &[("data-i18n", "app-goals-name")],
            );
            let app_text = goal_t("app-goals-name", "Goals");
            self.dom.set_text(app, &app_text);
            self.dom.append_child(button, title);
            self.dom.append_child(button, app);
            self.listen(button, "click", PickerAction::OpenLink { link });
            let detach_label = goal_t("goals-link-detach", "Unlink objective");
            let detach = self.el(
                "button",
                "gb-goal-detach",
                &[
                    ("type", "button"),
                    ("data-gb-goal-detach", &chip.id),
                    ("data-i18n-aria-label", "goals-link-detach"),
                    ("data-i18n-title", "goals-link-detach"),
                    ("aria-label", &detach_label),
                    ("title", &detach_label),
                ],
            );
            self.dom.set_text(detach, "×");
            self.listen(
                detach,
                "click",
                PickerAction::DetachGoal {
                    objective_id: chip.id.clone(),
                },
            );
            self.dom.append_child(item, button);
            self.dom.append_child(item, detach);
            self.dom.append_child(self.chip_list, item);
        }
        if let Some(node) = self.dom.nodes.get_mut(self.chip_list) {
            node.hidden = chips.is_empty();
        }
    }

    fn render_options(&mut self, options: &[super::goal_picker_model::Chip], empty: &str) {
        if self.list == NONE {
            return;
        }
        while let Some(child) = self.dom.first_child(self.list) {
            self.dom.remove_child(self.list, child);
        }
        for (index, option) in options.iter().enumerate() {
            let option_id = format!("{}-option-{index}", self.id);
            let selected = if index == 0 { "true" } else { "false" };
            let item = self.el(
                "li",
                "gb-goal-option",
                &[
                    ("role", "option"),
                    ("id", &option_id),
                    ("data-gb-goal-option", &option.id),
                    ("aria-selected", selected),
                ],
            );
            self.dom.set_text(item, &option.title);
            self.listen(
                item,
                "mousedown",
                PickerAction::AttachOption {
                    objective_id: option.id.clone(),
                    title: option.title.clone(),
                },
            );
            self.dom.append_child(self.list, item);
        }
        if self.empty_node != NONE {
            if let Some(node) = self.dom.nodes.get_mut(self.empty_node) {
                node.hidden = empty.is_empty();
            }
            if let Some(node) = self.dom.nodes.get_mut(self.empty_action) {
                node.hidden = empty != "no-goals";
            }
            let (text_key, text_fallback) = if empty == "no-match" {
                ("goals-link-empty-search", "No objective matches that search.")
            } else {
                ("goals-link-empty", "No objectives yet.")
            };
            let empty_text = goal_t(text_key, text_fallback);
            self.dom.set_text(self.empty_text, &empty_text);
            self.dom.set_attr(self.empty_text, "data-i18n", text_key);
        }
    }

    fn open_picker(&mut self) {
        self.open = true;
        self.query.clear();
        if self.input != NONE {
            self.dom.set_value(self.input, "");
        }
        self.render();
        self.ensure_objectives();
        self.render();
    }

    fn close_picker(&mut self) {
        self.open = false;
        self.status("");
        self.render();
    }

    fn refresh(&mut self) {
        let url = format!(
            "/api/goals/links?subject={}",
            js_encode_uri_component(&self.subject)
        );
        let payload = self.scripted_fetch("GET", &url, None);
        let goals = payload
            .get("goals")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.set_goals(goals);
    }

    fn attach_goal(&mut self, objective_id: &str, title: &str) {
        if objective_id.is_empty() {
            return;
        }
        self.status("");
        let spec = attach_request(&self.subject, objective_id);
        let payload = self.scripted_fetch(&spec.method, &spec.url, spec.body);
        let goals = payload
            .get("goals")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.set_goals(goals);
        self.close_picker();
        let message = goal_t("goals-link-saved", "Objective linked.");
        let full = if title.is_empty() {
            message
        } else {
            format!("{message} {title}")
        };
        self.toasts.push(full);
    }

    fn detach_goal(&mut self, objective_id: &str) {
        self.status("");
        let spec = detach_request(&self.subject, objective_id);
        let payload = self.scripted_fetch(&spec.method, &spec.url, spec.body);
        let goals = payload
            .get("goals")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.set_goals(goals);
        self.toasts
            .push(goal_t("goals-link-removed", "Objective unlinked."));
    }
}

#[path = "goal_picker_build.rs"]
mod build;
