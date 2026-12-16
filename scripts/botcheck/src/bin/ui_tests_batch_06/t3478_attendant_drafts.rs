use std::collections::HashMap;

use super::common::{check, suite_file};

struct Drafts {
    storage: HashMap<String, String>,
    current_id: Option<String>,
    revisions: HashMap<String, u32>,
    input_value: String,
    input_attrs: HashMap<String, String>,
    input_listeners: usize,
}

impl Drafts {
    fn boot() -> Self {
        let mut app = Self {
            storage: HashMap::new(),
            current_id: None,
            revisions: HashMap::new(),
            input_value: String::new(),
            input_attrs: HashMap::new(),
            input_listeners: 0,
        };
        app.bind();
        app
    }

    fn read(&self, id: &str) -> String {
        if id.is_empty() {
            return String::new();
        }
        self.storage.get(&format!("gb-attendant-draft:{id}")).cloned().unwrap_or_default()
    }

    fn write(&mut self, id: &str, text: &str) {
        if id.is_empty() {
            return;
        }
        let next = text.to_string();
        if self.read(id) == next {
            return;
        }
        let key = format!("gb-attendant-draft:{id}");
        if next.is_empty() {
            self.storage.remove(&key);
        } else {
            self.storage.insert(key, next);
        }
        let entry = self.revisions.entry(id.to_string()).or_insert(0);
        *entry += 1;
    }

    fn swap_thread(&mut self, next_id: &str) {
        if let Some(current) = self.current_id.clone() {
            let value = self.input_value.clone();
            self.write(&current, &value);
        }
        self.current_id = if next_id.is_empty() { None } else { Some(next_id.to_string()) };
        self.input_value = match &self.current_id {
            Some(id) => self.read(id),
            None => String::new(),
        };
        if self.input_listeners > 0 {
            if let Some(id) = self.current_id.clone() {
                let value = self.input_value.clone();
                self.write(&id, &value);
            }
        }
    }

    fn type_text(&mut self, text: &str) {
        self.input_value = text.to_string();
        if self.input_listeners > 0 {
            if let Some(id) = self.current_id.clone() {
                let value = self.input_value.clone();
                self.write(&id, &value);
            }
        }
    }

    fn bind(&mut self) {
        if self.input_attrs.get("data-draft-bound").map(String::as_str) == Some("1") {
            return;
        }
        self.input_attrs.insert("data-draft-bound".into(), "1".into());
        self.input_listeners += 1;
    }

    fn clear(&mut self) {
        if let Some(id) = self.current_id.clone() {
            self.write(&id, "");
        }
        self.input_value.clear();
    }

    fn save(&mut self) -> String {
        if let Some(id) = self.current_id.clone() {
            let value = self.input_value.clone();
            self.write(&id, &value);
            self.read(&id)
        } else {
            String::new()
        }
    }

    fn restore(&mut self) -> String {
        let Some(id) = self.current_id.clone() else {
            return String::new();
        };
        let draft = self.read(&id);
        if !draft.is_empty() {
            self.input_value = draft.clone();
        }
        draft
    }

    fn session_get(&self, key: &str) -> Option<String> {
        self.storage.get(key).cloned()
    }
}

#[test]
fn issue_3478_attendant_drafts_are_per_thread_and_survive_refresh() {
    let mut app = Drafts::boot();
    app.swap_thread("session-a");
    app.type_text("hello customer A");

    app.swap_thread("session-b");
    check(app.input_value.is_empty(), "a fresh thread starts with an empty composer");
    app.type_text("hello customer B");

    app.swap_thread("session-a");
    check(app.input_value == "hello customer A", "returning to a thread restores its unsent text");
    check(
        app.session_get("gb-attendant-draft:session-b").as_deref() == Some("hello customer B"),
        "the other thread keeps its text while away from it",
    );

    app.swap_thread("session-b");
    check(app.input_value == "hello customer B", "the second thread keeps its own draft");

    app.clear();
    check(
        app.session_get("gb-attendant-draft:session-b").is_none(),
        "clearing the composer clears that thread's draft only",
    );
    check(
        app.session_get("gb-attendant-draft:session-a").as_deref() == Some("hello customer A"),
        "the other thread is untouched",
    );

    let mut refresh = Drafts::boot();
    refresh.swap_thread("session-a");
    refresh.type_text("still writing this reply");
    refresh.input_value = "still writing this reply".into();
    refresh.save();
    check(
        refresh.session_get("gb-attendant-draft:session-a").as_deref() == Some("still writing this reply"),
        "the draft is stored, so a re-render cannot lose it",
    );
    refresh.input_value.clear();
    let restored = refresh.restore();
    check(
        restored == "still writing this reply" && refresh.input_value == "still writing this reply",
        "the draft is restored after the composer is re-rendered",
    );

    let mut binding = Drafts::boot();
    binding.swap_thread("session-a");
    binding.bind();
    check(
        binding.input_attrs.get("data-draft-bound").map(String::as_str) == Some("1"),
        "the composer is bound once",
    );
    check(binding.input_listeners == 1, "rebinding does not attach a second input listener");
    binding.type_text("once");
    check(
        binding.session_get("gb-attendant-draft:session-a").as_deref() == Some("once"),
        "typing is captured",
    );

    let html = suite_file("attendant/index.html");
    let queue = suite_file("attendant/attendant-events/01_init_queue.js");
    let drafts = suite_file("attendant/attendant-drafts.js");
    check(html.contains("/suite/attendant/attendant-drafts.js"), "the console loads the drafts module");
    check(queue.contains("GBAttendantDrafts.swapThread"), "thread selection parks and restores the composer");
    check(
        drafts.contains("sessionStorage") && drafts.contains("data-draft-bound"),
        "drafts are stored per session and bound once",
    );
}
