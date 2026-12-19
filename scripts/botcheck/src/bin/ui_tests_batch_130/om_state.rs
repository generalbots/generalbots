//! OM state, selection and history methods mirroring 46_om_state.js.

use super::om_model::{by_id, blank_slide, ensure_slide, fresh, top_level, LIMIT};
use serde_json::Value;

pub struct Om {
    pub state: Value,
    pub selection: Vec<String>,
    pub undo_stack: Vec<(String, Value)>,
    pub redo_stack: Vec<(String, Value)>,
    pub last_label: String,
    pub uid_seq: u32,
    pub current_slide: String,
}

impl Om {
    pub fn new() -> Self {
        Om {
            state: fresh(),
            selection: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_label: String::new(),
            uid_seq: 0,
            current_slide: "0".to_string(),
        }
    }

    pub fn reset(&mut self) {
        self.state = fresh();
        self.selection.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_label.clear();
        self.uid_seq = 0;
        self.current_slide = "0".to_string();
    }

    pub fn slide_key(&self, idx: Option<i64>) -> String {
        match idx {
            Some(value) => value.to_string(),
            None => self.current_slide.clone(),
        }
    }

    pub fn slide_mut(&mut self, idx: Option<i64>) -> &mut Value {
        let key = self.slide_key(idx);
        ensure_slide(&mut self.state, &key)
    }

    pub fn slide(&self, idx: Option<i64>) -> Option<Value> {
        let key = self.slide_key(idx);
        match self.state.get("slides").and_then(|s| s.get(&key)) {
            Some(slide) => Some(slide.clone()),
            None => Some(blank_slide()),
        }
    }

    pub fn next_uid(&mut self, prefix: &str) -> String {
        self.uid_seq += 1;
        format!("{prefix}_{}", self.uid_seq)
    }

    pub fn checkpoint(&mut self, label: &str) {
        let snapshot = self.state.clone();
        self.undo_stack.push((label.to_string(), snapshot));
        if self.undo_stack.len() > LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.last_label = label.to_string();
    }

    pub fn mutate<R, F: FnOnce(&mut Value) -> R>(&mut self, label: &str, f: F) -> R {
        self.checkpoint(label);
        let result = f(&mut self.state);
        result
    }

    fn find_in(state: &Value, id: &str) -> bool {
        match state.get("slides").and_then(|s| s.as_object()) {
            Some(slides) => slides.values().any(|slide| {
                ["objects", "groups"].iter().any(|field| {
                    slide
                        .get(*field)
                        .and_then(|v| v.as_array())
                        .map(|items| items.iter().any(|item| item.get("id").and_then(|v| v.as_str()) == Some(id)))
                        .unwrap_or(false)
                })
            }),
            None => false,
        }
    }

    pub fn undo(&mut self) -> bool {
        let entry = match self.undo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        let current = self.state.clone();
        self.redo_stack.push((entry.0, current));
        self.state = entry.1;
        let state = self.state.clone();
        self.selection.retain(|id| Om::find_in(&state, id));
        true
    }

    pub fn redo(&mut self) -> bool {
        let entry = match self.redo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        let current = self.state.clone();
        self.undo_stack.push((entry.0, current));
        self.state = entry.1;
        let state = self.state.clone();
        self.selection.retain(|id| Om::find_in(&state, id));
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn last_label(&self) -> &str {
        &self.last_label
    }

    pub fn set_selection(&mut self, ids: &[String]) {
        self.selection = ids.to_vec();
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    pub fn add_selected(&mut self, id: &str) {
        if !id.is_empty() && !self.selection.iter().any(|item| item == id) {
            self.selection.push(id.to_string());
        }
    }

    pub fn toggle_selected(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        match self.selection.iter().position(|item| item == id) {
            Some(at) => {
                self.selection.remove(at);
            }
            None => self.selection.push(id.to_string()),
        }
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selection.iter().any(|item| item == id)
    }

    pub fn select_all(&mut self, idx: i64) {
        let slide = self.slide(Some(idx)).unwrap_or_else(fresh);
        let ids: Vec<String> = top_level(&slide)
            .into_iter()
            .filter_map(|node| node.get("id").and_then(|v| v.as_str()).map(str::to_string))
            .collect();
        self.set_selection(&ids);
    }

    pub fn selected(&self, idx: i64) -> Vec<Value> {
        let slide = self.slide(Some(idx)).unwrap_or_else(fresh);
        self.selection
            .iter()
            .filter_map(|id| by_id(&slide, id).cloned())
            .collect()
    }
}
