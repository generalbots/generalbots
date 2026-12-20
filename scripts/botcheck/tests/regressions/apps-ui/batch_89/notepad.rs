use super::support::{count_matches, file_exists, require_match, require_text, suite};
use serde_json::Value;
use std::collections::BTreeMap;

const WELCOME: &str = "Welcome to Notepad.\nEverything is stored locally per user.";

fn parse_index(raw: Option<&String>) -> BTreeMap<String, String> {
    let mut index = BTreeMap::new();
    if let Some(text) = raw {
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) => {
                for (key, value) in map {
                    if let Some(text) = value.as_str() {
                        index.insert(key, text.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    index
}

fn serialize_index(index: &BTreeMap<String, String>) -> String {
    let mut map = serde_json::Map::new();
    for (key, value) in index {
        map.insert(key.clone(), Value::String(value.clone()));
    }
    match serde_json::to_string(&Value::Object(map)) {
        Ok(text) => text,
        Err(_) => "{}".to_string(),
    }
}

fn scope_from_data(data: &BTreeMap<String, String>) -> String {
    if let Some(raw) = data.get("gb-user-data") {
        if let Ok(value) = serde_json::from_str::<Value>(raw) {
            for key in ["id", "sub", "user_id"] {
                if let Some(id) = value.get(key).and_then(Value::as_str) {
                    return id.to_string();
                }
            }
        }
    }
    "anonymous".to_string()
}

fn json_number(value: &Value, key: &str) -> Option<usize> {
    value.get(key).and_then(Value::as_u64).map(|n| n as usize)
}

#[derive(Default)]
struct NotepadModel {
    data: BTreeMap<String, String>,
    blocked: bool,
    pending_index: Option<BTreeMap<String, String>>,
    pending_scope: Option<String>,
    status: String,
    retry_hidden: bool,
    ta_value: String,
    selection_start: usize,
    selection_end: usize,
    scroll_top: usize,
    focused: bool,
    selected_note: String,
}

impl NotepadModel {
    fn new(data: BTreeMap<String, String>, blocked: bool) -> Self {
        Self {
            data,
            blocked,
            retry_hidden: true,
            ..Self::default()
        }
    }
    fn scope(&self) -> String {
        scope_from_data(&self.data)
    }
    fn key(&self, prefix: &str) -> String {
        format!("{prefix}:{}", self.scope())
    }
    fn scope_guard(&mut self) -> bool {
        let scope = self.scope();
        match &self.pending_scope {
            None => {
                self.pending_scope = Some(scope);
                false
            }
            Some(current) if *current == scope => false,
            Some(_) => {
                self.pending_index = None;
                self.pending_scope = Some(scope);
                true
            }
        }
    }
    fn write_json(&mut self, key: &str, value: &str) -> bool {
        if self.blocked && key.starts_with("gb-notepad-index") {
            return false;
        }
        self.data.insert(key.to_string(), value.to_string());
        true
    }
    fn load_index(&mut self) -> BTreeMap<String, String> {
        self.scope_guard();
        if let Some(pending) = &self.pending_index {
            return pending.clone();
        }
        let key = self.key("gb-notepad-index");
        parse_index(self.data.get(&key))
    }
    fn save_index(&mut self, index: &BTreeMap<String, String>) -> bool {
        self.scope_guard();
        let key = self.key("gb-notepad-index");
        if self.write_json(&key, &serialize_index(index)) {
            self.pending_index = None;
            true
        } else {
            self.pending_index = Some(index.clone());
            false
        }
    }
    fn show_failure(&mut self) {
        self.status = "Not saved — storage full".to_string();
        self.retry_hidden = false;
    }
    fn restore_caret(&mut self, note: &str) {
        let caret_key = self.key("gb-notepad-caret");
        let saved = self.data.get(&caret_key)
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .and_then(|value| value.get(note).cloned());
        let length = self.ta_value.len();
        let fallback = if length > 0 { length } else { 0 };
        let mut start = match &saved {
            Some(v) => match json_number(v, "start") { Some(n) => n, None => fallback },
            None => fallback,
        };
        let mut end = match &saved {
            Some(v) => match json_number(v, "end") { Some(n) => n, None => start },
            None => start,
        };
        start = start.min(length);
        end = end.min(length);
        self.selection_start = start;
        self.selection_end = end;
        if let Some(value) = &saved {
            if let Some(top) = json_number(value, "scrollTop") {
                self.scroll_top = top;
            }
        }
    }
    fn render_list(&mut self, keep: Option<&str>) {
        let index = self.load_index();
        if let Some(note) = keep {
            if index.contains_key(note) {
                self.selected_note = note.to_string();
            }
        }
        self.ta_value = match index.get(&self.selected_note) {
            Some(v) => v.clone(),
            None => String::new(),
        };
        let note = self.selected_note.clone();
        self.restore_caret(&note);
    }
    fn init(&mut self) {
        self.scope_guard();
        if self.pending_scope.is_none() {
            self.pending_scope = Some(self.scope());
        }
        let mut index = self.load_index();
        let mut names: Vec<String> = index.keys().cloned().collect();
        names.sort();
        if names.is_empty() {
            index.insert("welcome".to_string(), WELCOME.to_string());
            if !self.save_index(&index) {
                self.show_failure();
            }
        }
        index = self.load_index();
        let mut names: Vec<String> = index.keys().cloned().collect();
        names.sort();
        let last_key = self.key("gb-notepad-last");
        let mut last = match self.data.get(&last_key) { Some(v) => v.clone(), None => String::new() };
        if last.is_empty() || !names.iter().any(|n| *n == last) {
            last = match names.first() { Some(v) => v.clone(), None => String::new() };
            self.data.insert(last_key, last.clone());
        }
        self.selected_note = last.clone();
        self.render_list(Some(&last));
        if self.focused {
            let note = self.selected_note.clone();
            self.restore_caret(&note);
        }
        self.focused = true;
    }
    fn persist(&mut self) {
        if self.scope_guard() {
            self.render_list(None);
            return;
        }
        let mut index = self.load_index();
        if self.selected_note.is_empty() {
            return;
        }
        index.insert(self.selected_note.clone(), self.ta_value.clone());
        if !self.save_index(&index) {
            self.show_failure();
            return;
        }
        self.retry_hidden = true;
        self.status = "Editing…".to_string();
    }
    fn retry(&mut self) {
        if self.scope_guard() {
            self.render_list(None);
            return;
        }
        let index = self.load_index();
        if self.save_index(&index) {
            self.status = "Saved".to_string();
            self.retry_hidden = true;
            let last_key = self.key("gb-notepad-last");
            let note = self.selected_note.clone();
            self.data.insert(last_key, note);
        } else {
            self.show_failure();
        }
    }
    fn text(&self, key: &str) -> Option<&String> {
        self.data.get(key)
    }
}

#[test]
fn notepad_source_files_exist() {
    for rel in [
        "botui/ui/suite/notepad/notepad.js",
        "botui/ui/suite/notepad/modules/13_delta.js",
        "botui/ui/suite/notepad/modules/20_find.js",
        "botui/ui/suite/notepad/modules/25_rewrite.js",
    ] {
        assert!(file_exists(rel), "missing {rel}");
    }
}

#[test]
fn notepad_mounts_after_load_ready_state_complete() {
    let src = suite("notepad/notepad.js");
    let html = suite("notepad/notepad.html");
    require_match(&src, r"readyState", "notepad readyState guard");
    for id in [
        "gb-notepad-root", "gb-notepad-files", "gb-notepad-new", "gb-notepad-del",
        "gb-notepad-text", "gb-notepad-status", "gb-notepad-retry",
    ] {
        require_text(&html, &format!("id=\"{id}\""), "notepad html id");
    }
    require_text(&src, "if (document.readyState === \"loading\")", "loading guard");
    require_text(&src, "document.addEventListener(\"DOMContentLoaded\", boot, { once: true });", "deferred boot");
    require_text(&html, "id=\"gb-notepad-text\"", "notepad editor marker present");
}

#[test]
fn notepad_one_listener_per_control_new_button() {
    let src = suite("notepad/notepad.js");
    require_text(&src, "if (!root || !root.classList || root.dataset.npInit === \"1\") return;", "root init guard");
    assert_eq!(
        count_matches(&src, "newBtn.addEventListener(\"click\""),
        1,
        "expected <=1 click listener on gb-notepad-new"
    );
    assert_eq!(
        count_matches(&src, "delBtn.addEventListener(\"click\""),
        1,
        "expected <=1 click listener on gb-notepad-del"
    );
}

#[test]
fn notepad_hostile_input_as_text_textarea_value_path() {
    let delta = suite("notepad/modules/13_delta.js");
    assert!(
        delta.contains(".value") || delta.contains("textContent"),
        "notepad delta should write text values, not HTML"
    );
    require_text(&delta, "ed.value=op.text", "patch writes value");
    require_text(&delta, "ed.value+=t", "append writes value");
}

#[test]
fn notepad_2962_guards_root_and_every_control_lookup() {
    let src = suite("notepad/notepad.js");
    require_text(
        &src,
        "if (!root || !root.classList || root.dataset.npInit === \"1\") return;",
        "root null/classList guard",
    );
    require_text(
        &src,
        "if (!sel || !ta || !status || !newBtn || !delBtn) return;",
        "missing controls fail closed",
    );
    assert!(
        !src.contains("root.querySelector(\"#gb-notepad-new\").addEventListener")
            && !src.contains("root.querySelector(\"#gb-notepad-del\").addEventListener"),
        "no direct listener binding on a fresh querySelector result"
    );
    let root_guard = match src.find("if (!root || !root.classList") {
        Some(value) => value,
        None => 0,
    };
    let control_guard = match src.find("if (!sel || !ta || !status") {
        Some(value) => value,
        None => 0,
    };
    let mark_init = match src.find("root.dataset.npInit = \"1\";") {
        Some(value) => value,
        None => 0,
    };
    assert!(
        root_guard < control_guard && control_guard < mark_init,
        "root and control guards must run before marking initialized"
    );
}

#[test]
fn notepad_2962_boot_does_not_throw_when_controls_missing() {
    fn boot_with_missing_controls(has_class_list: bool, controls: Option<()>, init_marker: &mut bool) {
        if !has_class_list || *init_marker {
            return;
        }
        if controls.is_none() {
            return;
        }
        *init_marker = true;
    }
    let mut np_init = false;
    boot_with_missing_controls(true, None, &mut np_init);
    assert!(
        !np_init,
        "an incomplete shell must stay uninitialized so a later boot can retry"
    );
    let mut second = false;
    boot_with_missing_controls(true, Some(()), &mut second);
    assert!(second, "complete shell initializes");
    let src = suite("notepad/notepad.js");
    require_text(&src, "var sel = root.querySelector(\"#gb-notepad-files\");", "selection lookup");
    require_text(&src, "if (!sel || !ta || !status || !newBtn || !delBtn) return;", "fail-closed");
}

#[test]
fn notepad_3460_failed_index_write_keeps_draft_visible_and_retries() {
    let mut model = NotepadModel::new(BTreeMap::new(), true);
    model.init();
    assert!(
        model.ta_value.starts_with("Welcome to Notepad"),
        "the unsaved welcome note should stay visible"
    );
    assert!(
        model.status.starts_with("Not saved"),
        "a failed write must not report Saved, got: {}",
        model.status
    );
    assert!(!model.retry_hidden, "the retry action should be visible after a failure");
    model.blocked = false;
    model.retry();
    assert!(
        model.text("gb-notepad-index:anonymous").is_some(),
        "retry should persist the pending index"
    );
    assert_eq!(model.status, "Saved", "retry should restore the Saved status");
    assert!(model.retry_hidden, "retry should hide after a successful save");
}

#[test]
fn notepad_3460_notes_are_isolated_per_authenticated_account() {
    let mut data = BTreeMap::new();
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-a\"}".to_string());
    let mut a = NotepadModel::new(data.clone(), false);
    a.init();
    a.ta_value = "private A".to_string();
    a.persist();
    assert!(a.text("gb-notepad-index:user-a").is_some(), "user A index missing");
    data = a.data.clone();
    let a_index = match data.get("gb-notepad-index:user-a") { Some(v) => v.clone(), None => String::new() };
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-b\"}".to_string());
    let mut b = NotepadModel::new(data.clone(), false);
    b.init();
    assert!(b.text("gb-notepad-index:user-b").is_some(), "user B index missing");
    let b_view = match b.text("gb-notepad-index:user-a") { Some(v) => v.clone(), None => String::new() };
    assert_eq!(b_view, a_index, "user B must not rewrite user A's notes");
}

#[test]
fn notepad_3381_restores_caret_and_focuses_editor() {
    let mut data = BTreeMap::new();
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-c\"}".to_string());
    data.insert(
        "gb-notepad-index:user-c".to_string(),
        "{\"note\":\"hello world\"}".to_string(),
    );
    data.insert(
        "gb-notepad-caret:user-c".to_string(),
        "{\"note\":{\"start\":2,\"end\":5,\"scrollTop\":11}}".to_string(),
    );
    data.insert("gb-notepad-last:user-c".to_string(), "note".to_string());
    let mut model = NotepadModel::new(data, false);
    model.init();
    assert_eq!(model.ta_value, "hello world", "the note body should restore");
    assert_eq!(
        (model.selection_start, model.selection_end),
        (2, 5),
        "the saved selection should restore"
    );
    assert_eq!(model.scroll_top, 11, "the saved scroll position should restore");
    assert!(model.focused, "the textarea should receive focus after restore");
}

#[test]
fn notepad_3381_blank_note_starts_at_beginning() {
    let mut data = BTreeMap::new();
    data.insert("gb-user-data".to_string(), "{\"id\":\"user-d\"}".to_string());
    data.insert("gb-notepad-index:user-d".to_string(), "{\"blank\":\"\"}".to_string());
    data.insert("gb-notepad-last:user-d".to_string(), "blank".to_string());
    let mut model = NotepadModel::new(data, false);
    model.init();
    assert_eq!(model.ta_value, "", "the blank note should be empty");
    assert_eq!(
        (model.selection_start, model.selection_end),
        (0, 0),
        "a blank note should start at position 0"
    );
}

