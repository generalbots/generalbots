use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
struct QueueItem {
    id: String,
    channel: String,
    owned_by_me: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Draft {
    revision: usize,
    text: String,
}

#[derive(Clone, Debug)]
struct Binding {
    id: String,
}

#[derive(Clone, Debug)]
struct PendingPost {
    conv_id: String,
    draft: Draft,
    url: String,
    body: Value,
    scope: String,
    resolved: bool,
}

struct DraftModel {
    queue: Vec<QueueItem>,
    current: Option<String>,
    panel_hidden: bool,
    form_hidden: bool,
    input_value: String,
    dataset_conversation: Option<String>,
    binding: Option<Binding>,
    drafts: BTreeMap<String, Draft>,
    pending: BTreeMap<String, Draft>,
    posts: Vec<PendingPost>,
    status: String,
    revision: usize,
    scope: String,
    feedback: Option<String>,
}

impl DraftModel {
    fn boot() -> Self {
        Self {
            queue: vec![
                QueueItem {
                    id: "a".to_string(),
                    channel: "chat".to_string(),
                    owned_by_me: true,
                },
                QueueItem {
                    id: "b".to_string(),
                    channel: "mail".to_string(),
                    owned_by_me: true,
                },
            ],
            current: None,
            panel_hidden: true,
            form_hidden: false,
            input_value: String::new(),
            dataset_conversation: None,
            binding: None,
            drafts: BTreeMap::new(),
            pending: BTreeMap::new(),
            posts: Vec::new(),
            status: String::new(),
            revision: 0,
            scope: "user|session||bot".to_string(),
            feedback: None,
        }
    }

    fn item(&self, id: &str) -> Option<QueueItem> {
        self.queue.iter().find(|item| item.id == id).cloned()
    }

    fn is_current(&self, id: &str) -> bool {
        !self.panel_hidden && self.current.as_deref() == Some(id)
    }

    fn capture(&mut self, changed: bool) -> Option<Draft> {
        let key = match &self.binding {
            Some(binding) => binding.id.clone(),
            None => return None,
        };
        if self.form_hidden {
            return None;
        }
        if let Some(previous) = self.drafts.get(&key) {
            if !changed && previous.text == self.input_value {
                return Some(previous.clone());
            }
        }
        self.revision += 1;
        let draft = Draft {
            revision: self.revision,
            text: self.input_value.clone(),
        };
        self.drafts.insert(key, draft.clone());
        Some(draft)
    }

    fn active_selection(&self) -> Option<String> {
        self.current.clone()
    }

    fn restore(&mut self) {
        let selection = self.active_selection();
        if selection.is_none() || self.form_hidden {
            self.input_value.clear();
            self.dataset_conversation = None;
            self.binding = None;
            return;
        }
        let id = match selection {
            Some(value) => value,
            None => return,
        };
        if let Some(binding) = &self.binding {
            if binding.id == id {
                return;
            }
        }
        self.binding = Some(Binding { id: id.clone() });
        self.dataset_conversation = Some(id.clone());
        self.input_value = match self.drafts.get(&id) {
            Some(draft) => draft.text.clone(),
            None => String::new(),
        };
    }

    fn sync_scope(&mut self, next_scope: &str) {
        if self.scope == next_scope {
            return;
        }
        self.scope = next_scope.to_string();
        self.drafts.clear();
        self.pending.clear();
        if self.binding.is_some() {
            self.input_value.clear();
            self.dataset_conversation = None;
        }
        self.binding = None;
        if self.current.is_some() {
            self.panel_hidden = true;
            self.current = None;
            self.form_hidden = true;
        }
    }

    fn open_conversation(&mut self, id: &str) {
        if self.binding.is_some() {
            let _ = self.capture(false);
        }
        self.binding = None;
        let item = match self.item(id) {
            Some(value) => value,
            None => {
                self.restore();
                return;
            }
        };
        self.panel_hidden = false;
        self.current = Some(item.id.clone());
        self.status.clear();
        self.render_context_current();
        self.restore();
    }

    fn render_context_current(&mut self) {
        if self.binding.is_some() {
            let _ = self.capture(false);
        }
        self.form_hidden = match &self.current {
            Some(id) => match self.item(id) {
                Some(item) => !item.owned_by_me,
                None => true,
            },
            None => true,
        };
        self.restore();
    }

    fn close_conversation(&mut self) {
        if self.binding.is_some() {
            let _ = self.capture(false);
        }
        self.current = None;
        self.panel_hidden = true;
        self.form_hidden = true;
        self.restore();
    }

    fn send_reply(&mut self) -> Option<usize> {
        let binding = self.binding.clone()?;
        if self.form_hidden || !self.is_current(&binding.id) {
            return None;
        }
        if self.dataset_conversation.as_deref() != Some(binding.id.as_str())
            || self.pending.contains_key(&binding.id)
        {
            return None;
        }
        let draft = self.capture(false)?;
        let text = draft.text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        self.pending.insert(binding.id.clone(), draft.clone());
        let url = format!("/api/handoff/queue/{}/messages", binding.id);
        let scope = self.scope.clone();
        self.posts.push(PendingPost {
            conv_id: binding.id.clone(),
            draft,
            url: url.clone(),
            body: json!({"text": text}),
            scope,
            resolved: false,
        });
        Some(self.posts.len() - 1)
    }

    fn posts_for(&self, id: &str) -> Vec<usize> {
        self.posts
            .iter()
            .enumerate()
            .filter(|(_, post)| post.conv_id == id)
            .map(|(index, _)| index)
            .collect()
    }

    fn resolve_post(&mut self, index: usize) {
        if index >= self.posts.len() || self.posts[index].resolved {
            return;
        }
        let post = self.posts[index].clone();
        self.posts[index].resolved = true;
        if post.scope != self.scope {
            return;
        }
        let visible = match &self.binding {
            Some(binding) => {
                binding.id == post.conv_id && !self.form_hidden && self.is_current(&binding.id)
            }
            None => false,
        };
        if visible {
            let _ = self.capture(false);
        }
        let matches = match self.drafts.get(&post.conv_id) {
            Some(current) => current.revision == post.draft.revision,
            None => false,
        };
        if matches {
            self.drafts.remove(&post.conv_id);
            if visible {
                self.input_value.clear();
            }
        }
        if let Some(binding) = &self.binding {
            if self.pending.get(&post.conv_id).map(|item| item.revision)
                == Some(post.draft.revision)
            {
                self.pending.remove(&post.conv_id);
                if binding.id != post.conv_id {
                    self.pending.remove(&post.conv_id);
                }
            }
        }
        self.pending.remove(&post.conv_id);
        if !visible {
            return;
        }
        self.status = "Reply stored in the conversation".to_string();
    }

    fn resolve_all_remaining(&mut self) {
        let count = self.posts.len();
        for index in 0..count {
            if !self.posts[index].resolved {
                self.resolve_post(index);
            }
        }
    }
}

#[test]
fn drafts_follow_their_conversation() {
    let mut model = DraftModel::boot();
    model.open_conversation("a");
    assert!(!model.panel_hidden);
    model.input_value = "Ana draft".to_string();
    model.open_conversation("b");
    assert_eq!(model.input_value, "");
    assert_eq!(model.dataset_conversation.as_deref(), Some("b"));
    model.input_value = "Ben draft".to_string();
    model.open_conversation("a");
    assert_eq!(model.input_value, "Ana draft");
    assert_eq!(model.dataset_conversation.as_deref(), Some("a"));
    model.open_conversation("b");
    assert_eq!(model.input_value, "Ben draft");
    model.resolve_all_remaining();
}

#[test]
fn payload_uses_visible_conversation() {
    let mut model = DraftModel::boot();
    model.open_conversation("a");
    model.input_value = "Ana first".to_string();
    let first_send = model.send_reply();
    let a_posts = model.posts_for("a");
    assert_eq!(a_posts.len(), 1);
    let first = a_posts[0];
    assert_eq!(model.posts[first].url, "/api/handoff/queue/a/messages");
    assert_eq!(model.posts[first].body, json!({"text": "Ana first"}));

    model.open_conversation("b");
    assert_eq!(model.input_value, "");
    model.input_value = "Ben draft".to_string();
    model.resolve_post(first);
    assert_eq!(model.input_value, "Ben draft");
    assert_eq!(model.status, "");

    model.open_conversation("a");
    assert_eq!(model.input_value, "");
    model.input_value = "Ana older".to_string();
    let second_send = model.send_reply();
    let a_posts = model.posts_for("a");
    let second = a_posts[1];
    model.open_conversation("b");
    assert_eq!(model.input_value, "Ben draft");
    model.open_conversation("a");
    assert_eq!(model.input_value, "Ana older");
    model.input_value = "Ana newer".to_string();
    model.resolve_post(second);
    assert_eq!(model.input_value, "Ana newer");
    assert_eq!(model.status, "Reply stored in the conversation");

    model.open_conversation("b");
    assert_eq!(model.input_value, "Ben draft");
    let send_b = model.send_reply();
    let b_posts = model.posts_for("b");
    let ben = b_posts[0];
    let duplicate = model.send_reply();
    assert!(duplicate.is_none());
    assert_eq!(model.posts_for("a").len(), 2);
    assert_eq!(model.posts_for("b").len(), 1);
    model.resolve_post(ben);
    assert_eq!(model.input_value, "");
    assert_eq!(model.status, "Reply stored in the conversation");
    assert!(first_send.is_some() && second_send.is_some() && send_b.is_some());
    model.resolve_all_remaining();
}

#[test]
fn hidden_composer_keeps_draft_private() {
    let mut model = DraftModel::boot();
    model.queue[1].owned_by_me = false;
    model.open_conversation("a");
    assert!(!model.form_hidden);
    model.input_value = "Ana only".to_string();
    model.open_conversation("b");
    model.render_context_current();
    assert!(model.form_hidden);
    assert_eq!(model.input_value, "");
    model.open_conversation("a");
    model.render_context_current();
    assert!(!model.form_hidden);
    assert_eq!(model.input_value, "Ana only");
    model.queue[1].owned_by_me = true;
    model.open_conversation("b");
    model.render_context_current();
    assert!(!model.form_hidden);
    assert_eq!(model.input_value, "");
    model.open_conversation("a");
    model.render_context_current();
    assert_eq!(model.input_value, "Ana only");
    model.resolve_all_remaining();
}

#[test]
fn close_reopen_keeps_draft() {
    let mut model = DraftModel::boot();
    model.open_conversation("a");
    model.input_value = "keep me".to_string();
    model.close_conversation();
    assert!(model.panel_hidden);
    assert_eq!(model.input_value, "");
    model.open_conversation("a");
    assert_eq!(model.input_value, "keep me");
    model.resolve_all_remaining();
}

#[test]
fn session_end_clears_drafts() {
    let mut model = DraftModel::boot();
    model.open_conversation("a");
    model.input_value = "Ana secret".to_string();
    let next_scope = "another-agent|s2||bot";
    if model.binding.is_some() {
        let _ = model.capture(false);
    }
    model.sync_scope(next_scope);
    model.open_conversation("b");
    assert_eq!(model.input_value, "");
    model.open_conversation("a");
    assert_eq!(model.input_value, "");
    model.resolve_all_remaining();
    let source = suite("handoff/modules/06a_reply_drafts.js");
    require_text(&source, "const drafts = new Map();", "drafts map");
    require_text(&source, "input.dataset.handoffConversation = String(selection.id);", "draft follows selection");
    require_text(&source, "pending.has(id)", "duplicate submit guard");
    require_text(&source, "Reply stored in the conversation", "stored confirmation");
    require_match(&source, r#"window\.addEventListener\?\.\(\"gb:session:ready\", syncScope\)"#, "session scope reset");
}
