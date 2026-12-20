use super::sheet_model::{
    b2_bounds, capture, parse_range, put_request_parameters, refresh, sensible, stale_reason,
    Book, Cell, Instance, SelectionSnapshot, Snapshot, Worksheet,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(crate) const I18N_KEYS: &[&str] = &[
    "sheet-ai-change-range",
    "sheet-ai-range-use",
    "sheet-ai-range-cancel",
    "sheet-ai-select-cells",
    "sheet-ai-range-updated",
    "sheet-ai-range-invalid",
    "sheet-ai-waiting",
    "sheet-ai-cancel-request",
    "sheet-ai-request-cancelled",
    "sheet-ai-offline",
    "sheet-ai-request-error",
];

pub(crate) fn plan_book() -> Book {
    Book {
        id: "s1".to_string(),
        name: "Budget".to_string(),
        worksheets: vec![
            Worksheet::new(
                None,
                "Plan",
                &[
                    ((0, 0), Cell::value("1")),
                    ((0, 1), Cell::value("2")),
                    ((1, 0), Cell::value("3")),
                    ((1, 1), Cell::value("4")),
                ],
            ),
            Worksheet::new(
                Some("ws-actual"),
                "Actual",
                &[
                    ((0, 0), Cell::value("10")),
                    ((0, 1), Cell::value("20")),
                    ((1, 0), Cell::value("30")),
                    ((1, 1), Cell::with_formula("60", "=SUM(A1:A2)")),
                ],
            ),
        ],
    }
}

pub(crate) fn other_book() -> Book {
    Book {
        id: "s2".to_string(),
        name: "Other".to_string(),
        worksheets: vec![
            Worksheet::new(None, "Plan", &[((1, 1), Cell::with_formula("1", "=0+1"))]),
            Worksheet::new(
                None,
                "Actual",
                &[((1, 1), Cell::with_formula("7", "=1+6"))],
            ),
        ],
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Picker {
    pub(crate) state: String,
    pub(crate) hint: String,
    pub(crate) input: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Host {
    pub(crate) active_form: Option<usize>,
    pub(crate) range_line_text: String,
    pub(crate) range_line_range: Option<String>,
    pub(crate) change_button: Option<String>,
    pub(crate) picker: Option<Picker>,
    pub(crate) response_text: String,
}

#[derive(Clone, Debug)]
pub(crate) struct UiForm {
    pub(crate) id: usize,
    pub(crate) window_index: usize,
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) prompt: String,
    pub(crate) picking: Option<SelectionSnapshot>,
}

#[derive(Clone, Debug)]
pub(crate) struct SubmitOutcome {
    pub(crate) prevented: bool,
    pub(crate) parameters: BTreeMap<String, Value>,
}

pub(crate) struct ContextEnv {
    pub(crate) instances: Vec<Instance>,
    pub(crate) windows: Vec<Host>,
    pub(crate) pending: BTreeMap<String, Snapshot>,
    pub(crate) forms: Vec<UiForm>,
    pub(crate) active_window: Option<usize>,
}

impl ContextEnv {
    pub(crate) fn new() -> Self {
        Self {
            instances: Vec::new(),
            windows: Vec::new(),
            pending: BTreeMap::new(),
            forms: Vec::new(),
            active_window: None,
        }
    }

    pub(crate) fn add_window(&mut self, book: &Book, window_id: &str) -> usize {
        let index = self.instances.len();
        self.instances.push(Instance::new(window_id, book, 1, 1));
        self.windows.push(Host::default());
        self.active_window = Some(index);
        index
    }

    pub(crate) fn window_id(&self, window_index: usize) -> String {
        self.instances[window_index].window_id.clone()
    }

    pub(crate) fn open_dialog(&mut self, window_index: usize) -> usize {
        let window_id = self.window_id(window_index);
        let snapshot = capture(&self.instances[window_index], b2_bounds());
        self.pending.insert(window_id.clone(), snapshot.clone());
        let form_id = self.forms.len();
        self.forms.push(UiForm {
            id: form_id,
            window_index,
            snapshot: None,
            prompt: "Explain Alpha".to_string(),
            picking: None,
        });
        let host = &mut self.windows[window_index];
        host.active_form = Some(form_id);
        host.response_text.clear();
        host.picker = None;
        host.change_button = Some("Change range".to_string());
        host.range_line_text = format!(
            "{} · {}",
            snapshot.worksheet_name, snapshot.selection.range
        );
        host.range_line_range = Some(snapshot.selection.range.clone());
        // htmx:afterSwap binds the pending snapshot to the new form.
        let pending_snapshot = match self.pending.remove(&window_id) {
            Some(snapshot) => snapshot,
            None => snapshot,
        };
        let form = &mut self.forms[form_id];
        form.snapshot = Some(pending_snapshot);
        form_id
    }

    pub(crate) fn click_advanced_card(&mut self, window_index: usize) {
        let snapshot = capture(&self.instances[window_index], b2_bounds());
        self.pending.insert(self.window_id(window_index), snapshot);
    }

    pub(crate) fn set_card_form(&mut self, window_index: usize, prompt: &str) -> usize {
        let form_id = self.forms.len();
        self.forms.push(UiForm {
            id: form_id,
            window_index,
            snapshot: None,
            prompt: prompt.to_string(),
            picking: None,
        });
        let host = &mut self.windows[window_index];
        host.active_form = Some(form_id);
        host.response_text.clear();
        host.picker = None;
        host.change_button = None;
        host.range_line_text.clear();
        host.range_line_range = None;
        form_id
    }

    pub(crate) fn submit(&mut self, form_id: usize) -> SubmitOutcome {
        let form = match self.forms.get(form_id) {
            Some(form) => form.clone(),
            None => { assert!(false, "missing form {form_id}"); unreachable!() },
        };
        let mut parameters: BTreeMap<String, Value> = BTreeMap::new();
        parameters.insert("command".to_string(), json!("Explain Alpha"));
        parameters.insert("id".to_string(), json!("current"));
        let window_id = self.window_id(form.window_index);
        let snapshot = match form.snapshot.clone().or_else(|| self.pending.remove(&window_id)) {
            Some(snapshot) => snapshot,
            None => capture(&self.instances[form.window_index], b2_bounds()),
        };
        if let Some(message) = stale_reason(&snapshot, &self.instances[form.window_index]) {
            self.windows[form.window_index].response_text = message;
            return SubmitOutcome {
                prevented: true,
                parameters,
            };
        }
        let selection = match refresh(&snapshot, &self.instances[form.window_index]) {
            Some(selection) => selection,
            None => snapshot.selection.clone(),
        };
        let mut updated = snapshot;
        updated.selection = selection;
        put_request_parameters(&mut parameters, &updated, &updated.selection);
        if let Some(slot) = self.forms.get_mut(form_id) {
            slot.snapshot = Some(updated);
        }
        self.pending.remove(&window_id);
        SubmitOutcome {
            prevented: false,
            parameters,
        }
    }

    pub(crate) fn click_change(&mut self, window_index: usize) -> bool {
        let form_id = match self.windows[window_index].active_form {
            Some(id) => id,
            None => return false,
        };
        if self.windows[window_index].picker.is_some() {
            return false;
        }
        if self.forms[form_id].picking.is_some() {
            return false;
        }
        let snapshot = match self.forms[form_id].snapshot.clone() {
            Some(snapshot) => snapshot,
            None => capture(&self.instances[window_index], b2_bounds()),
        };
        self.forms[form_id].snapshot = Some(snapshot.clone());
        self.forms[form_id].picking = Some(snapshot.selection.clone());
        self.windows[window_index].picker = Some(Picker {
            state: "picking".to_string(),
            hint: "Select the cells on the sheet…".to_string(),
            input: snapshot.selection.range.clone(),
        });
        true
    }

    pub(crate) fn select_bounds(&mut self, bounds: super::sheet_model::Bounds) {
        let bounds = sensible(bounds);
        let Some(active) = self.active_window else {
            return;
        };
        let form_id = match self.windows[active].active_form {
            Some(id) => id,
            None => return,
        };
        if self.windows[active].picker.is_none() {
            return;
        }
        let snapshot = match self.forms[form_id].snapshot.clone() {
            Some(snapshot) => snapshot,
            None => return,
        };
        let mut probe = snapshot.clone();
        probe.selection.bounds = bounds;
        let next = match refresh(&probe, &self.instances[active]) {
            Some(selection) => selection,
            None => return,
        };
        let mut updated = snapshot;
        updated.selection = next;
        self.forms[form_id].snapshot = Some(updated.clone());
        self.pending.insert(self.window_id(active), updated.clone());
        let host = &mut self.windows[active];
        host.range_line_text = format!("{} · {}", updated.worksheet_name, updated.selection.range);
        host.range_line_range = Some(updated.selection.range.clone());
        if let Some(picker) = host.picker.as_mut() {
            picker.input = updated.selection.range.clone();
            picker.hint = format!("AI target updated to {}", updated.selection.range);
            picker.state = "picked".to_string();
        }
    }

    pub(crate) fn set_picker_input(&mut self, window_index: usize, value: &str) {
        if let Some(picker) = self.windows[window_index].picker.as_mut() {
            picker.input = value.to_string();
        }
    }

    pub(crate) fn press_enter(&mut self, window_index: usize) {
        let form_id = match self.windows[window_index].active_form {
            Some(id) => id,
            None => return,
        };
        let input = match self.windows[window_index].picker.as_ref() {
            Some(picker) => picker.input.clone(),
            None => return,
        };
        match parse_range(&input) {
            Some(bounds) => {
                self.select_bounds(bounds);
                self.close_picker(window_index, false);
            }
            None => {
                if let Some(picker) = self.windows[window_index].picker.as_mut() {
                    picker.state = "invalid".to_string();
                    picker.hint = "Enter a valid range, such as B2:D8.".to_string();
                }
                let _ = form_id;
            }
        }
    }

    pub(crate) fn close_picker(&mut self, window_index: usize, restore: bool) {
        let form_id = match self.windows[window_index].active_form {
            Some(id) => id,
            None => return,
        };
        let previous = self.forms[form_id].picking.take();
        self.windows[window_index].picker = None;
        if restore {
            if let (Some(previous), Some(snapshot)) = (previous, self.forms[form_id].snapshot.clone()) {
                let mut updated = snapshot;
                updated.selection = previous;
                self.forms[form_id].snapshot = Some(updated.clone());
                self.pending.insert(self.window_id(window_index), updated.clone());
                let host = &mut self.windows[window_index];
                host.range_line_text =
                    format!("{} · {}", updated.worksheet_name, updated.selection.range);
                host.range_line_range = Some(updated.selection.range.clone());
            }
        }
    }

    pub(crate) fn cancel_picker(&mut self, window_index: usize) {
        self.close_picker(window_index, true);
    }
}

pub(crate) fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub(crate) fn selection_range(parameters: &BTreeMap<String, Value>) -> Option<String> {
    parameters
        .get("selection")
        .and_then(|selection| selection.get("range"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

