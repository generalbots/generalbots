use super::{Group, GroupState};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

impl super::Env {
    pub fn group_create(&mut self, name: &str) -> Option<Group> {
        let clean: String = name.trim().chars().take(40).collect();
        if clean.is_empty() {
            self.groups_status_text = "Give the group a name.".to_string();
            return None;
        }
        let mut state = self.read_groups_state();
        let wanted = clean.to_lowercase();
        if state
            .groups
            .iter()
            .any(|group| !group.id.is_empty() && group.name.to_lowercase() == wanted)
        {
            self.groups_status_text = "A group with that name already exists.".to_string();
            return None;
        }
        let id = self.next_group_id(&state);
        let group = Group {
            id: id.clone(),
            name: clean,
        };
        state.groups.push(group.clone());
        state.selected = id;
        if !self.persist_groups(&state) {
            return None;
        }
        self.groups_status_text = "Group created.".to_string();
        self.editor_refresh();
        self.render();
        Some(group)
    }

    pub fn group_rename(&mut self, id: &str, name: &str) -> bool {
        let clean: String = name.trim().chars().take(40).collect();
        let mut state = self.read_groups_state();
        let index = match state.groups.iter().position(|group| group.id == id) {
            Some(index) => index,
            None => return false,
        };
        if clean.is_empty() {
            self.groups_status_text = "Give the group a name.".to_string();
            return false;
        }
        let wanted = clean.to_lowercase();
        if state
            .groups
            .iter()
            .any(|group| group.id != id && group.name.to_lowercase() == wanted)
        {
            self.groups_status_text = "A group with that name already exists.".to_string();
            return false;
        }
        let before = state.clone();
        if let Some(group) = state.groups.get_mut(index) {
            group.name = clean;
        }
        if !self.persist_groups(&state) {
            return false;
        }
        self.record_undo(before);
        self.groups_status_text = "Group renamed.".to_string();
        self.editor_refresh();
        self.render();
        true
    }

    pub fn group_dissolve(&mut self, id: &str) -> bool {
        let mut state = self.read_groups_state();
        if !state.groups.iter().any(|group| group.id == id) {
            return false;
        }
        let before = state.clone();
        state.groups.retain(|group| group.id != id);
        state.members.retain(|_, value| value != id);
        if state.selected == id {
            state.selected = "ungrouped".to_string();
        }
        if !self.persist_groups(&state) {
            return false;
        }
        self.record_undo(before);
        self.groups_status_text = "Group dissolved. Its notes are Ungrouped.".to_string();
        self.editor_refresh();
        self.render();
        true
    }

    pub fn group_set_selected(&mut self, key: &str) -> bool {
        let mut state = self.read_groups_state();
        let mut next = key.to_string();
        if next != "all"
            && next != "ungrouped"
            && !state.groups.iter().any(|group| group.id == next)
        {
            next = "all".to_string();
        }
        if state.selected == next {
            return true;
        }
        state.selected = next;
        if !self.persist_groups(&state) {
            return false;
        }
        self.editor_refresh();
        self.render();
        true
    }

    pub fn group_move(&mut self, key: &str, group_id: Option<&str>) -> bool {
        if key.is_empty() {
            return false;
        }
        let mut state = self.read_groups_state();
        let notes = self.notes_list();
        let ts = notes
            .iter()
            .find(|note| Self::key_of(note) == key)
            .and_then(Self::ts_string);
        let next = match group_id {
            Some(value) => value.to_string(),
            None => String::new(),
        };
        if !next.is_empty() && !state.groups.iter().any(|group| group.id == next) {
            return false;
        }
        let current = Self::member_of(&state, key, ts.as_deref());
        match &current {
            Some(id) if id == &next => return true,
            None if next.is_empty() => return true,
            _ => {}
        }
        let before = state.clone();
        let mut members = state.members.clone();
        members.remove(key);
        if let Some(ts) = ts.as_deref() {
            members.remove(ts);
        }
        let bare = match key.strip_prefix("pending-") {
            Some(rest) => rest,
            None => key,
        };
        members.remove(bare);
        members.remove(&format!("pending-{bare}"));
        if !next.is_empty() {
            members.insert(key.to_string(), next);
        }
        state.members = members;
        if !self.persist_groups(&state) {
            return false;
        }
        self.record_undo(before);
        self.editor_refresh();
        self.render();
        true
    }

    pub fn record_undo(&mut self, before: GroupState) {
        self.undo_stack.push(before);
        if self.undo_stack.len() > 20 {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self) -> bool {
        let before = match self.undo_stack.pop() {
            Some(value) => value,
            None => return false,
        };
        let normalized =
            Self::normalize_groups(Some(Self::state_to_value(&before)));
        if !self.persist_groups(&normalized) {
            self.undo_stack.push(before);
            return false;
        }
        self.groups_status_text = "Change undone.".to_string();
        self.editor_refresh();
        self.render();
        true
    }

    pub fn group_retry(&mut self) -> bool {
        let state = match self.last_failed.clone() {
            Some(value) => value,
            None => return false,
        };
        self.last_failed = None;
        if !self.persist_groups(&state) {
            return false;
        }
        self.groups_status_text = "Group preference saved.".to_string();
        self.editor_refresh();
        self.render();
        true
    }

    pub fn notes_add(&mut self, text: &str) -> Option<i64> {
        let mut notes = self.notes_list();
        let mut newest = 0i64;
        for note in &notes {
            if let Some(ts) = note.get("ts").and_then(Value::as_i64) {
                if ts > newest {
                    newest = ts;
                }
            }
        }
        let now = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_millis() as i64,
            Err(_) => 1_800_000_000_000,
        };
        let ts = if now > newest + 1 { now } else { newest + 1 };
        let note = json!({
            "text": text,
            "color": "#fef3c7",
            "ts": ts,
            "pending": true,
            "x": 248,
            "y": 16
        });
        notes.insert(0, note);
        self.write_notes(&notes);
        let selected = self.groups_selected();
        if selected != "all" && selected != "ungrouped" && !selected.is_empty() {
            let key = ts.to_string();
            self.group_move(&key, Some(&selected));
        }
        self.render();
        Some(ts)
    }

    pub fn filter_notes_with(&self, state: &GroupState, notes: &[Value]) -> Vec<Value> {
        notes
            .iter()
            .filter(|note| {
                let key = Self::key_of(note);
                let ts = Self::ts_string(note);
                let group = match state.members.get(&key) {
                    Some(value) => Some(value.clone()),
                    None => match ts {
                        Some(ts) => state.members.get(&ts).cloned(),
                        None => None,
                    },
                };
                if state.selected == "all" {
                    true
                } else if state.selected == "ungrouped" {
                    group.is_none()
                } else {
                    group.as_deref() == Some(state.selected.as_str())
                }
            })
            .cloned()
            .collect()
    }

    pub fn filtered_keys(&self) -> Vec<String> {
        let state = self.read_groups_state();
        let all = self.notes_list();
        self.filter_notes_with(&state, &all)
            .iter()
            .map(Self::key_of)
            .collect()
    }
}
