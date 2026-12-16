use super::{Counts, Group, GroupState};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

impl super::Env {
    pub fn storage_fail(&mut self, on: bool) {
        self.store.borrow_mut().fail = on;
    }

    pub fn get_store(&self, key: &str) -> Option<String> {
        self.store.borrow().map.get(key).cloned()
    }

    pub fn set_store(&self, key: &str, value: String) -> bool {
        let mut data = self.store.borrow_mut();
        if data.fail {
            return false;
        }
        data.map.insert(key.to_string(), value);
        true
    }

    pub fn stored_notes_value(&self) -> Option<Value> {
        let raw = self.get_store(super::NOTES_KEY)?;
        match serde_json::from_str::<Value>(&raw) {
            Ok(value) => Some(value),
            Err(_) => None,
        }
    }

    pub fn stored_groups_value(&self) -> Option<Value> {
        let raw = self.get_store(super::GROUPS_KEY)?;
        match serde_json::from_str::<Value>(&raw) {
            Ok(value) => Some(value),
            Err(_) => None,
        }
    }

    pub fn notes_list(&self) -> Vec<Value> {
        match self.stored_notes_value() {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        }
    }

    pub fn write_notes(&self, notes: &[Value]) {
        if let Ok(text) = serde_json::to_string(notes) {
            self.set_store(super::NOTES_KEY, text);
        }
    }

    pub fn key_of(note: &Value) -> String {
        if let Some(id) = note.get("id").and_then(Value::as_str) {
            if !id.is_empty() {
                return id.to_string();
            }
        }
        match note.get("ts") {
            Some(value) => value_key(value),
            None => String::new(),
        }
    }

    pub fn ts_string(note: &Value) -> Option<String> {
        note.get("ts").map(value_key)
    }

    pub fn normalize_groups(raw: Option<Value>) -> GroupState {
        let mut out = GroupState {
            groups: Vec::new(),
            members: BTreeMap::new(),
            selected: "all".to_string(),
        };
        let value = match raw {
            Some(value) => value,
            None => return out,
        };
        let object = match value.as_object() {
            Some(object) => object,
            None => return out,
        };
        let mut seen = BTreeSet::new();
        if let Some(items) = object.get("groups").and_then(Value::as_array) {
            for item in items {
                let id = match item.get("id").and_then(Value::as_str) {
                    Some(text) if !text.is_empty() => text.to_string(),
                    _ => continue,
                };
                let name_raw = match item.get("name").and_then(Value::as_str) {
                    Some(text) => text,
                    None => continue,
                };
                let name: String = name_raw.trim().chars().take(40).collect();
                if name.is_empty() || !seen.insert(id.clone()) {
                    continue;
                }
                out.groups.push(Group { id, name });
            }
        }
        if let Some(members) = object.get("members").and_then(Value::as_object) {
            for (key, value) in members {
                if let Some(id) = value.as_str() {
                    if seen.contains(id) {
                        out.members.insert(key.clone(), id.to_string());
                    }
                }
            }
        }
        if let Some(selected) = object.get("selected").and_then(Value::as_str) {
            if selected == "all" || selected == "ungrouped" || seen.contains(selected) {
                out.selected = selected.to_string();
            }
        }
        out
    }

    pub fn state_to_value(state: &GroupState) -> Value {
        let groups = state
            .groups
            .iter()
            .map(|group| serde_json::json!({"id": group.id, "name": group.name}))
            .collect::<Vec<_>>();
        let mut members = Map::new();
        for (key, value) in &state.members {
            members.insert(key.clone(), Value::String(value.clone()));
        }
        serde_json::json!({
            "groups": groups,
            "members": Value::Object(members),
            "selected": state.selected
        })
    }

    pub fn read_groups_state(&self) -> GroupState {
        let raw = match self.get_store(super::GROUPS_KEY) {
            Some(text) => match serde_json::from_str::<Value>(&text) {
                Ok(value) => Some(value),
                Err(_) => None,
            },
            None => None,
        };
        Self::normalize_groups(raw)
    }

    pub fn persist_groups(&mut self, state: &GroupState) -> bool {
        let saved = match serde_json::to_string(&Self::state_to_value(state)) {
            Ok(text) => self.set_store(super::GROUPS_KEY, text),
            Err(_) => false,
        };
        if !saved {
            self.last_failed = Some(state.clone());
            self.retry_hidden = false;
            self.groups_status_text =
                "Could not save the group in this browser.".to_string();
            return false;
        }
        self.last_failed = None;
        self.retry_hidden = true;
        true
    }

    pub fn member_of(state: &GroupState, key: &str, ts: Option<&str>) -> Option<String> {
        if let Some(id) = state.members.get(key) {
            if !id.is_empty() {
                return Some(id.clone());
            }
        }
        let bare = match key.strip_prefix("pending-") {
            Some(rest) => rest,
            None => key,
        };
        if let Some(id) = state.members.get(bare) {
            if !id.is_empty() {
                return Some(id.clone());
            }
        }
        let pending = format!("pending-{bare}");
        if let Some(id) = state.members.get(&pending) {
            if !id.is_empty() {
                return Some(id.clone());
            }
        }
        if let Some(ts) = ts {
            if let Some(id) = state.members.get(ts) {
                if !id.is_empty() {
                    return Some(id.clone());
                }
            }
        }
        None
    }

    pub fn group_of_with(&self, state: &GroupState, key: &str) -> Option<String> {
        let notes = self.notes_list();
        let note = notes.iter().find(|note| Self::key_of(note) == key);
        let ts = match note {
            Some(note) => Self::ts_string(note),
            None => None,
        };
        Self::member_of(state, key, ts.as_deref())
    }

    pub fn group_of(&self, key: &str) -> Option<String> {
        let state = self.read_groups_state();
        self.group_of_with(&state, key)
    }

    pub fn groups_list(&self) -> Vec<Group> {
        self.read_groups_state().groups
    }

    pub fn groups_selected(&self) -> String {
        self.read_groups_state().selected
    }

    pub fn groups_count(&self, notes: &[Value]) -> Counts {
        let state = self.read_groups_state();
        let mut out = Counts {
            all: notes.len(),
            ungrouped: 0,
            groups: BTreeMap::new(),
        };
        for group in &state.groups {
            out.groups.insert(group.id.clone(), 0);
        }
        for note in notes {
            let key = Self::key_of(note);
            let ts = Self::ts_string(note);
            let member = Self::member_of(&state, &key, ts.as_deref());
            match member {
                Some(id) if out.groups.contains_key(&id) => {
                    if let Some(slot) = out.groups.get_mut(&id) {
                        *slot += 1;
                    }
                }
                _ => out.ungrouped += 1,
            }
        }
        out
    }

    pub fn next_group_id(&mut self, state: &GroupState) -> String {
        loop {
            self.group_seq += 1;
            let id = format!("g:{}", self.group_seq);
            if !state.groups.iter().any(|group| group.id == id) {
                return id;
            }
        }
    }
}

fn value_key(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    if let Some(number) = value.as_i64() {
        return number.to_string();
    }
    if let Some(number) = value.as_f64() {
        return number.to_string();
    }
    value.to_string()
}
