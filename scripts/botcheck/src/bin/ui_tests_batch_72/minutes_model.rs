use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Field {
    pub value: String,
    pub focused: bool,
    pub events: Vec<String>,
}

impl Field {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_string(),
            focused: false,
            events: Vec::new(),
        }
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn write(&mut self, value: &str) {
        self.value = value.to_string();
        self.events.push("input".to_string());
    }
}

#[derive(Clone, Debug)]
pub struct UndoButton {
    pub attributes: BTreeMap<String, String>,
    pub text_content: String,
    pub kind_type: String,
}

#[derive(Clone, Debug)]
pub struct DraftSnapshot {
    title: String,
    owner: String,
    due: String,
    priority: String,
    content: String,
}

#[derive(Clone, Debug)]
pub struct MinutesForm {
    pub kind: String,
    pub meeting_id: Field,
    pub title: Field,
    pub owner: Field,
    pub due: Field,
    pub priority: Field,
    pub content: Field,
}

impl MinutesForm {
    pub fn endpoint(&self) -> &'static str {
        if self.kind == "followup" {
            "/api/minutes/forms/action"
        } else {
            "/api/minutes/forms/document"
        }
    }
}

pub struct Scenario {
    pub meeting_id: String,
    pub kind: String,
    pub form: MinutesForm,
    pub notes_value: String,
    pub selection_start: usize,
    pub selection_end: usize,
    pub status_text: String,
    pub status_children: Vec<UndoButton>,
    undo: Option<DraftSnapshot>,
}

pub struct CallLog {
    pub confirm: Vec<String>,
    pub fetch: usize,
    pub confirm_result: bool,
}

impl CallLog {
    pub fn new(confirm_result: bool) -> Self {
        Self {
            confirm: Vec::new(),
            fetch: 0,
            confirm_result,
        }
    }
}

impl Scenario {
    pub fn fixture(meeting_id: &str, kind: &str, state: &[(&str, &str)]) -> Self {
        let value_of = |name: &str| -> String {
            state
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_string())
                .unwrap_or_default()
        };
        let priority = match state.iter().find(|(key, _)| *key == "priority") {
            Some((_, value)) => (*value).to_string(),
            None => "medium".to_string(),
        };
        let form = MinutesForm {
            kind: kind.to_string(),
            meeting_id: Field::new(meeting_id),
            title: Field::new(&value_of("title")),
            owner: Field::new(&value_of("owner")),
            due: Field::new(&value_of("due")),
            priority: Field::new(&priority),
            content: Field::new(&value_of("content")),
        };
        Self {
            meeting_id: meeting_id.to_string(),
            kind: kind.to_string(),
            form,
            notes_value: String::new(),
            selection_start: 0,
            selection_end: 0,
            status_text: String::new(),
            status_children: Vec::new(),
            undo: None,
        }
    }

    pub fn select(&mut self, value: &str, start: usize, end: usize) {
        self.notes_value = value.to_string();
        self.selection_start = start;
        self.selection_end = end;
    }

    fn set_status(&mut self, text: &str) {
        self.status_text = text.to_string();
        self.status_children.clear();
    }

    pub fn selected_line(&self) -> String {
        let value = &self.notes_value;
        if value.is_empty() {
            return String::new();
        }
        let len = value.len();
        let start = self.selection_start.min(len);
        let end = self.selection_end.min(len);
        if end > start {
            return value[start..end].trim().to_string();
        }
        let at = start;
        let from = if at > 0 { at - 1 } else { 0 };
        let prefix_end = (from + 1).min(len);
        let line_start = match value[..prefix_end].rfind('\n') {
            Some(index) => index + 1,
            None => 0,
        };
        let search_from = at.min(len);
        let line_end = match value[search_from..].find('\n') {
            Some(offset) => search_from + offset,
            None => len,
        };
        value[line_start..line_end].trim().to_string()
    }

    fn snapshot(&self) -> DraftSnapshot {
        DraftSnapshot {
            title: self.form.title.value.clone(),
            owner: self.form.owner.value.clone(),
            due: self.form.due.value.clone(),
            priority: self.form.priority.value.clone(),
            content: self.form.content.value.clone(),
        }
    }

    fn meaningful(&self, draft: &DraftSnapshot) -> bool {
        if !draft.title.trim().is_empty() {
            return true;
        }
        if self.kind == "followup" {
            if !draft.owner.trim().is_empty() || !draft.due.trim().is_empty() {
                return true;
            }
            return !draft.priority.is_empty() && draft.priority != "medium";
        }
        !draft.content.trim().is_empty()
    }

    fn apply_draft(&mut self, line: &str) {
        self.form.title.write(line);
        if self.kind == "followup" {
            self.form.owner.write("");
            self.form.due.write("");
            self.form.priority.write("medium");
        } else {
            self.form.content.write("");
        }
        self.form.title.focus();
    }

    fn restore_draft(&mut self, draft: &DraftSnapshot) {
        self.form.title.write(&draft.title);
        if self.kind == "followup" {
            self.form.owner.write(&draft.owner);
            self.form.due.write(&draft.due);
            self.form.priority.write(&draft.priority);
        } else {
            self.form.content.write(&draft.content);
        }
        self.form.title.focus();
    }

    fn render_undo(&mut self) {
        let mut attributes = BTreeMap::new();
        attributes.insert("data-minutes-undo".to_string(), self.kind.clone());
        attributes.insert("data-i18n".to_string(), "minutes-convert-undo".to_string());
        self.status_children.push(UndoButton {
            attributes,
            text_content: "Undo".to_string(),
            kind_type: "button".to_string(),
        });
    }

    fn convert(&mut self, calls: &mut CallLog, selector: &str) {
        let kind = if selector == "[data-minutes-to-followup]" {
            "followup"
        } else {
            "decision"
        };
        let line = self.selected_line();
        if line.is_empty() {
            self.set_status("Select a line in the live notes first.");
            return;
        }
        if self.kind != kind || self.form.endpoint().is_empty() {
            self.set_status("The decision form is not available here.");
            return;
        }
        let form_id = self.form.meeting_id.value.clone();
        if !self.meeting_id.is_empty() && !form_id.is_empty() && self.meeting_id != form_id {
            self.set_status("The decision form is not available here.");
            return;
        }
        let before = self.snapshot();
        if !self.meaningful(&before) {
            self.undo = None;
            self.apply_draft(&line);
            if kind == "followup" {
                self.set_status(
                    "Selection copied into the follow-up draft. Review owner and due date before assigning.",
                );
            } else {
                self.set_status(
                    "Selection copied into the decision draft. Review it before recording.",
                );
            }
            return;
        }
        calls.confirm.push(
            "This form already has a draft. Replace it with the selected text? Choose Cancel to keep editing the current draft."
                .to_string(),
        );
        if calls.confirm_result {
            self.undo = Some(before);
            self.apply_draft(&line);
            self.set_status(
                "Draft replaced with the selection. Undo restores the previous values.",
            );
            self.render_undo();
        } else {
            self.set_status("Draft kept. The selection was not applied.");
        }
    }

    fn undo_conversion(&mut self) {
        let pending = match self.undo.take() {
            Some(value) => value,
            None => return,
        };
        self.restore_draft(&pending);
        self.set_status("Previous draft restored.");
    }

    pub fn click_action(&mut self, calls: &mut CallLog, selector: &str) {
        self.convert(calls, selector);
    }

    pub fn click_undo(&mut self) {
        self.undo_conversion();
    }
}
