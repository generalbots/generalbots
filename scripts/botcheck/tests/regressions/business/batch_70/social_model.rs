use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub audience: String,
    pub revision: String,
    pub token: u32,
}

#[derive(Clone, Debug)]
struct Guard {
    token: u32,
}

#[derive(Clone, Debug)]
struct PendingRequest {
    destination: String,
    sent: Draft,
    view_revision: u32,
}

fn map_text(map: &serde_json::Map<String, Value>, key: &str, fallback: &str) -> String {
    match map.get(key).and_then(Value::as_str) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => fallback.to_string(),
    }
}

pub struct SocialApp {
    pub storage: BTreeMap<String, String>,
    pub current: String,
    pub content: String,
    pub audience: String,
    pub busy: bool,
    pub draft: Option<Draft>,
    pub view_revision: u32,
    revision_counter: u32,
    token_counter: u32,
    pub requests: Vec<BTreeMap<String, String>>,
    pending: Vec<PendingRequest>,
    feed_refreshes: Vec<Guard>,
    timers: Vec<u32>,
    pub scrolls: Vec<(i32, i32)>,
    pub status: String,
    pub draft_state: String,
    pub active_element: String,
    pub active_tab: String,
}

impl SocialApp {
    pub fn boot(storage: BTreeMap<String, String>) -> Self {
        let mut app = Self {
            storage,
            current: String::new(),
            content: String::new(),
            audience: "community".to_string(),
            busy: false,
            draft: None,
            view_revision: 0,
            revision_counter: 0,
            token_counter: 0,
            requests: Vec::new(),
            pending: Vec::new(),
            feed_refreshes: Vec::new(),
            timers: Vec::new(),
            scrolls: Vec::new(),
            status: String::new(),
            draft_state: String::new(),
            active_element: String::new(),
            active_tab: "feed".to_string(),
        };
        app.current = "A".to_string();
        app.restore_draft("A");
        app
    }

    fn next_token(&mut self) -> u32 {
        self.token_counter += 1;
        self.token_counter
    }

    fn draft_key(id: &str) -> String {
        format!(
            "gb-social-draft:{}",
            if id.is_empty() { "organization" } else { id }
        )
    }

    fn read_draft(&self, id: &str) -> Draft {
        let raw = match self.storage.get(&Self::draft_key(id)) {
            Some(value) if !value.is_empty() => value.clone(),
            _ => String::new(),
        };
        if raw.is_empty() {
            return Draft {
                text: String::new(),
                audience: "community".to_string(),
                revision: String::new(),
                token: 0,
            };
        }
        if raw.starts_with('{') {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
                return Draft {
                    text: map_text(&map, "text", ""),
                    audience: map_text(&map, "audience", "community"),
                    revision: map_text(&map, "revision", ""),
                    token: 0,
                };
            }
        }
        Draft {
            text: raw,
            audience: "community".to_string(),
            revision: String::new(),
            token: 0,
        }
    }

    fn store_set(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.storage.remove(key);
        } else {
            self.storage
                .insert(key.to_string(), value.to_string());
        }
    }

    fn save_current(&mut self, force_revision: bool) -> Draft {
        let audience = if self.audience.is_empty() {
            "community".to_string()
        } else {
            self.audience.clone()
        };
        let reusable = match &self.draft {
            Some(draft) => {
                draft.text == self.content
                    && draft.audience == audience
                    && (!force_revision || !draft.revision.is_empty())
            }
            None => false,
        };
        if reusable {
            if let Some(draft) = &self.draft {
                return draft.clone();
            }
        }
        self.revision_counter += 1;
        let token = self.next_token();
        let draft = Draft {
            text: self.content.clone(),
            audience,
            revision: format!("rev-{}", self.revision_counter),
            token,
        };
        self.draft = Some(draft.clone());
        let encoded = format!(
            "{{\"text\":{},\"audience\":{},\"revision\":{}}}",
            Value::String(draft.text.clone()),
            Value::String(draft.audience.clone()),
            Value::String(draft.revision.clone()),
        );
        let current = self.current.clone();
        self.store_set(&Self::draft_key(&current), &encoded);
        draft
    }

    fn restore_draft(&mut self, id: &str) {
        let mut saved = self.read_draft(id);
        saved.token = self.next_token();
        let text = saved.text.clone();
        let audience = saved.audience.clone();
        self.draft = Some(saved);
        self.view_revision += 1;
        self.status.clear();
        self.content = text.clone();
        self.audience = if matches!(audience.as_str(), "community" | "organization" | "public") {
            audience
        } else {
            "community".to_string()
        };
        self.draft_state = if text.is_empty() {
            "No draft yet".to_string()
        } else {
            "Draft restored".to_string()
        };
    }

    pub fn community_name(&self) -> String {
        match self.current.as_str() {
            "A" => "Community A".to_string(),
            "B" => "Community B".to_string(),
            _ => "No community".to_string(),
        }
    }

    fn update_destination(&mut self) {
        if self.current != "A" && self.current != "B" && !self.current.is_empty() {
            self.status = "You no longer have permission to publish here.".to_string();
        }
    }

    pub fn destination(&mut self, value: &str) {
        self.save_current(false);
        self.current = value.to_string();
        self.restore_draft(value);
    }

    pub fn audience(&mut self, value: &str) {
        self.audience = value.to_string();
        self.save_current(false);
        self.status.clear();
    }

    pub fn text(&mut self, value: &str) {
        self.content = value.to_string();
        self.save_current(false);
        self.draft_state = "Saved locally".to_string();
        self.status.clear();
    }

    pub fn focus(&mut self, id: &str) {
        self.active_element = id.to_string();
    }

    pub fn publish(&mut self) {
        if self.busy {
            return;
        }
        let text = self.content.trim().to_string();
        if text.is_empty() {
            self.status = "Write something before publishing.".to_string();
            self.active_element = "Content".to_string();
            return;
        }
        if self.current != "A" && self.current != "B" && !self.current.is_empty() {
            self.status = "You no longer have permission to publish here.".to_string();
            return;
        }
        self.busy = true;
        self.status = "Publishing…".to_string();
        let sent = self.save_current(true);
        let destination = self.current.clone();
        let mut data = BTreeMap::new();
        data.insert("content".to_string(), text);
        data.insert("visibility".to_string(), sent.audience.clone());
        if !destination.is_empty() {
            data.insert("community_id".to_string(), destination.clone());
        }
        self.requests.push(data);
        self.pending.push(PendingRequest {
            destination,
            sent,
            view_revision: self.view_revision,
        });
    }

    fn owns_draft(&self, sent: &Draft, destination: &str) -> bool {
        match &self.draft {
            Some(draft) => {
                self.current == destination
                    && draft.token == sent.token
                    && draft.revision == sent.revision
                    && self.content == sent.text
                    && self.audience == sent.audience
            }
            None => false,
        }
    }

    pub fn finish(&mut self, index: usize, ok: bool) {
        if index >= self.pending.len() {
            return;
        }
        let request = self.pending.remove(index);
        if ok {
            let stored = self.read_draft(&request.destination);
            if stored.revision != request.sent.revision {
                self.busy = false;
                self.update_destination();
                return;
            }
            let key = Self::draft_key(&request.destination);
            self.store_set(&key, "");
            if !self.owns_draft(&request.sent, &request.destination) {
                if self.view_revision == request.view_revision
                    && self.current == request.destination
                {
                    self.status = "Published.".to_string();
                }
                self.busy = false;
                self.update_destination();
                return;
            }
            self.content.clear();
            let token = self.next_token();
            self.draft = Some(Draft {
                text: String::new(),
                audience: request.sent.audience.clone(),
                revision: String::new(),
                token,
            });
            self.draft_state = "No draft yet".to_string();
            if self.view_revision != request.view_revision {
                self.busy = false;
                self.update_destination();
                return;
            }
            self.status = "Published.".to_string();
            let cleared_token = match &self.draft {
                Some(draft) => draft.token,
                None => 0,
            };
            if self.still_on_feed(cleared_token) {
                self.feed_refreshes.push(Guard {
                    token: cleared_token,
                });
                self.timers.push(cleared_token);
            }
        } else if self.owns_draft(&request.sent, &request.destination)
            && self.view_revision == request.view_revision
        {
            self.status = "Could not publish. Your text is still here.".to_string();
        }
        self.busy = false;
        self.update_destination();
    }

    fn still_on_feed(&self, cleared_token: u32) -> bool {
        let tab_ok = self.active_tab.is_empty() || self.active_tab == "feed";
        let draft_ok = match &self.draft {
            Some(draft) => draft.token == cleared_token,
            None => false,
        };
        tab_ok && draft_ok
    }

    pub fn feed_refresh_count(&self) -> usize {
        self.feed_refreshes.len()
    }

    pub fn feed_guard_value(&self, index: usize) -> bool {
        match self.feed_refreshes.get(index) {
            Some(guard) => self.still_on_feed(guard.token),
            None => false,
        }
    }

    pub fn run_timers(&mut self) {
        let timers = std::mem::take(&mut self.timers);
        for token in timers {
            if self.still_on_feed(token) {
                self.scrolls.push((0, 0));
            }
        }
    }

    pub fn draft_value(&self, id: &str) -> Option<Value> {
        let raw = self.storage.get(&Self::draft_key(id))?;
        serde_json::from_str(raw).ok()
    }
}
