use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskField {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) kind: String,
    pub(crate) value: String,
    pub(crate) required: bool,
    pub(crate) hint: Option<String>,
    pub(crate) error: String,
    pub(crate) error_hidden: bool,
    pub(crate) invalid: bool,
    pub(crate) focused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskValues {
    pub(crate) values: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskResult {
    pub(crate) confirmed: bool,
    pub(crate) values: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub(crate) struct TaskDialog {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) confirm_label: String,
    pub(crate) cancel_label: String,
    pub(crate) destructive: bool,
    pub(crate) restore_focus: bool,
    pub(crate) fields: Vec<TaskField>,
    pub(crate) status: String,
    pub(crate) status_hidden: bool,
    pub(crate) busy: bool,
    pub(crate) settled: bool,
    pub(crate) visible: bool,
    pub(crate) result: Option<Option<TaskResult>>,
    pub(crate) primary_text: String,
    pub(crate) primary_disabled: bool,
    pub(crate) cancel_disabled: bool,
    pub(crate) close_disabled: bool,
    pub(crate) focused: String,
    pub(crate) previous_focus: Option<String>,
    pub(crate) confirm_calls: usize,
    pub(crate) busy_attr: String,
    pub(crate) danger_class: bool,
}

impl TaskDialog {
    pub(crate) fn open(
        id: &str,
        title: &str,
        description: &str,
        confirm_label: &str,
        cancel_label: &str,
        destructive: bool,
        restore_focus: bool,
        previous_focus: Option<&str>,
        field_specs: &[(&str, &str, &str, &str, bool)],
    ) -> Self {
        let fields: Vec<TaskField> = field_specs
            .iter()
            .map(|(name, label, kind, value, required)| TaskField {
                name: (*name).to_string(),
                label: (*label).to_string(),
                kind: (*kind).to_string(),
                value: (*value).to_string(),
                required: *required,
                hint: None,
                error: String::new(),
                error_hidden: true,
                invalid: false,
                focused: false,
            })
            .collect();
        let mut focused = if destructive {
            "cancel".to_string()
        } else if let Some(first) = fields.first() {
            first.name.clone()
        } else {
            "primary".to_string()
        };
        if destructive {
            focused = "cancel".to_string();
        }
        Self {
            id: id.to_string(),
            title: title.to_string(),
            description: description.to_string(),
            confirm_label: confirm_label.to_string(),
            cancel_label: cancel_label.to_string(),
            destructive,
            restore_focus,
            fields,
            status: String::new(),
            status_hidden: true,
            busy: false,
            settled: false,
            visible: true,
            result: None,
            primary_text: confirm_label.to_string(),
            primary_disabled: false,
            cancel_disabled: false,
            close_disabled: false,
            focused,
            previous_focus: previous_focus.map(str::to_string),
            confirm_calls: 0,
            busy_attr: "false".to_string(),
            danger_class: destructive,
        }
    }

    pub(crate) fn read_values(&self) -> BTreeMap<String, String> {
        self.fields
            .iter()
            .map(|field| (field.name.clone(), field.value.clone()))
            .collect()
    }

    pub(crate) fn read_values_mut(&mut self) -> BTreeMap<String, String> {
        let values = self.read_values();
        for field in &mut self.fields {
            field.error.clear();
            field.error_hidden = true;
            field.invalid = false;
        }
        self.status.clear();
        self.status_hidden = true;
        values
    }

    pub(crate) fn field_index(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|field| field.name == name)
    }

    pub(crate) fn show_failure(&mut self, failure: &str) {
        self.status = failure.to_string();
        self.status_hidden = false;
        if self.fields.len() == 1 {
            let field = &mut self.fields[0];
            field.error = failure.to_string();
            field.error_hidden = false;
            field.invalid = true;
        }
    }

    pub(crate) fn show_field_failure(&mut self, field_name: &str, message: &str) {
        self.status = message.to_string();
        self.status_hidden = false;
        if let Some(index) = self.field_index(field_name) {
            let field = &mut self.fields[index];
            field.error = message.to_string();
            field.error_hidden = false;
            field.invalid = true;
        }
    }

    pub(crate) fn set_input(&mut self, name: &str, value: &str) {
        if let Some(index) = self.field_index(name) {
            let field = &mut self.fields[index];
            field.value = value.to_string();
            field.error.clear();
            field.error_hidden = true;
            field.invalid = false;
        }
        self.status.clear();
        self.status_hidden = true;
    }

    pub(crate) fn set_busy(&mut self, busy: bool, label: Option<&str>) {
        self.busy = busy;
        self.busy_attr = if busy { "true" } else { "false" }.to_string();
        self.primary_disabled = busy;
        self.cancel_disabled = busy;
        self.close_disabled = busy;
        self.primary_text = if busy {
            label.unwrap_or("Working…").to_string()
        } else {
            self.confirm_label.clone()
        };
    }

    pub(crate) fn submit_validation(&mut self, failure: Option<&str>) -> bool {
        if self.busy || self.settled {
            return false;
        }
        let _values = self.read_values_mut();
        match failure {
            Some(message) => {
                if self.fields.len() == 1 {
                    self.show_failure(message);
                } else {
                    self.show_failure(message);
                }
                false
            }
            None => true,
        }
    }

    pub(crate) fn start_confirm(&mut self, values: BTreeMap<String, String>, ok: bool) -> bool {
        if self.busy || self.settled {
            return false;
        }
        self.confirm_calls += 1;
        if ok {
            self.result = Some(Some(TaskResult {
                confirmed: true,
                values,
            }));
            self.settled = true;
            self.visible = false;
            self.set_busy(true, None);
            return true;
        }
        self.set_busy(true, None);
        true
    }

    pub(crate) fn resolve_confirm_success(&mut self) {
        if self.settled {
            return;
        }
        self.settled = true;
        self.visible = false;
        self.result = Some(Some(TaskResult {
            confirmed: true,
            values: self.read_values(),
        }));
    }

    pub(crate) fn reject_confirm(&mut self, message: Option<&str>) {
        self.set_busy(false, None);
        if let Some(text) = message {
            self.status = text.to_string();
            self.status_hidden = false;
        }
    }

    pub(crate) fn cancel(&mut self) -> Option<()> {
        if self.busy || self.settled {
            return None;
        }
        self.settled = true;
        self.visible = false;
        self.result = Some(None);
        Some(())
    }

    pub(crate) fn escape(&mut self) -> Option<()> {
        // Escape dismisses like Cancel and resolves without a result (null in JS).
        let _ = self.cancel();
        None
    }

    pub(crate) fn click_cancel(&mut self) -> Option<TaskResult> {
        if self.busy || self.settled {
            return None;
        }
        self.settled = true;
        self.visible = false;
        let result = None;
        self.result = Some(result.clone());
        result
    }

    pub(crate) fn aria_invalid(&self, name: &str) -> Option<String> {
        self.field_index(name)
            .map(|index| if self.fields[index].invalid { "true" } else { "false" }.to_string())
    }

    pub(crate) fn described_by(&self, name: &str) -> Option<String> {
        self.field_index(name).map(|index| {
            let field = &self.fields[index];
            let base = format!("office-task-field-{index}-{}-hint", field.name);
            if field.invalid {
                format!("{base} office-task-field-{index}-{}-error", field.name)
            } else {
                base
            }
        })
    }
}

pub(crate) fn trap_tab(current: &str, shift: bool, items: &[&str]) -> String {
    let first = items.first().copied().unwrap_or("");
    let last = items.last().copied().unwrap_or("");
    if shift && (current == first || !items.contains(&current)) {
        return last.to_string();
    }
    if !shift && (current == last || !items.contains(&current)) {
        return first.to_string();
    }
    current.to_string()
}
