use serde_json::{json, Value};
use std::collections::HashMap;

pub const MAX_LENGTH: usize = 4000;

#[derive(Clone, Debug)]
pub struct Community {
    pub id: String,
    pub name: String,
    pub can_post: bool,
}

#[derive(Clone, Debug)]
pub struct Post {
    pub id: String,
    pub content: String,
    pub visibility: String,
    pub community_id: String,
    pub author: String,
}

#[derive(Clone, Debug)]
pub struct SelectOption {
    pub value: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Select {
    pub options: Vec<SelectOption>,
    pub selected_index: usize,
    pub value: String,
}

impl Select {
    pub fn set_index(&mut self, index: usize) {
        self.selected_index = index.min(self.options.len().saturating_sub(1));
        if let Some(option) = self.options.get(self.selected_index) {
            self.value = option.value.clone();
        }
    }

    pub fn label(&self) -> String {
        self.options
            .get(self.selected_index)
            .map(|option| option.text.clone())
            .unwrap_or_default()
    }

    pub fn texts(&self) -> String {
        self.options
            .iter()
            .map(|option| option.text.clone())
            .collect::<Vec<_>>()
            .join("|")
    }
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub text: String,
    pub audience: String,
    pub revision: String,
}

struct PendingPublish {
    destination: String,
    sent: Draft,
    revision: u32,
    result: Result<Post, u16>,
}

pub struct SocialApp {
    pub communities: Vec<Community>,
    pub fail_posts: u32,
    pub posts: Vec<Post>,
    pub post_attempts: u32,
    pub community_calls: u32,
    pub feed_calls: u32,
    pub store: HashMap<String, String>,
    pub calls: Vec<(String, String)>,
    pub alerts: Vec<(String, String)>,
    pub chat_input: String,
    pub chat_mentions: Vec<(String, String)>,
    pub send_calls: u32,
    pub composer_mounted: bool,
    pub composer_title: String,
    pub attach_disabled: bool,
    pub attach_note: String,
    pub content_value: String,
    pub selection_start: usize,
    pub selection_end: usize,
    pub maxlength: String,
    pub placeholder: String,
    pub community_select: Select,
    pub audience_select: Select,
    pub current: String,
    pub loaded: bool,
    pub busy: bool,
    pub draft: Option<Draft>,
    pub revision_seq: u32,
    pub view_revision: u32,
    pub draft_state: String,
    pub status: String,
    pub count_text: String,
    pub preview_hidden: bool,
    pub preview_body: String,
    pub refine_disabled: bool,
    pub refine_expanded: String,
    pub refine_title: String,
    pub publish_disabled: bool,
    pub publish_title: String,
    pub receipt_hidden: bool,
    pub receipt_text: String,
    pub assist_visible: bool,
    pub assist_question: String,
    pub assist_chip: String,
    pub assist_status: String,
    pub assist_context: String,
    pub assist_entity_name: String,
    pub assist_ask_disabled: bool,
    pub assist_question_focus: bool,
    pub modal_active: bool,
    pub modal_textarea: String,
    pub schedule_value: String,
    pub schedule_name: String,
    pub schedule_type: String,
    pub schedule_title: String,
    pub active_element: String,
    pub feed_content_text: String,
    pub feed_posts_rendered: usize,
    pending: Option<PendingPublish>,
}

pub(super) fn char_slice(value: &str, start: usize, end: usize) -> String {
    value
        .chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

pub(super) fn excerpt(value: &str, limit: usize) -> String {
    let text = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = text.chars().count();
    if count > limit {
        let mut out = text.chars().take(limit.saturating_sub(1)).collect::<String>();
        out.push('…');
        out
    } else {
        text
    }
}

pub(super) fn context_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl SocialApp {
    pub fn boot() -> Self {
        let communities = vec![
            Community { id: "c-1".into(), name: "General".into(), can_post: true },
            Community { id: "c-2".into(), name: "Design".into(), can_post: true },
        ];
        let mut app = Self {
            communities,
            fail_posts: 0,
            posts: Vec::new(),
            post_attempts: 0,
            community_calls: 0,
            feed_calls: 0,
            store: HashMap::new(),
            calls: Vec::new(),
            alerts: Vec::new(),
            chat_input: "existing chat draft".into(),
            chat_mentions: Vec::new(),
            send_calls: 0,
            composer_mounted: true,
            composer_title: "Write in this community".into(),
            attach_disabled: true,
            attach_note: "Attachments are not supported by this server.".into(),
            content_value: String::new(),
            selection_start: 0,
            selection_end: 0,
            maxlength: MAX_LENGTH.to_string(),
            placeholder: "What is on your mind?".into(),
            community_select: Select { options: Vec::new(), selected_index: 0, value: String::new() },
            audience_select: Select {
                options: vec![
                    SelectOption { value: "community".into(), text: "Community only".into() },
                    SelectOption { value: "organization".into(), text: "Organization".into() },
                    SelectOption { value: "public".into(), text: "Public".into() },
                ],
                selected_index: 0,
                value: "community".into(),
            },
            current: String::new(),
            loaded: false,
            busy: false,
            draft: None,
            revision_seq: 0,
            view_revision: 0,
            draft_state: String::new(),
            status: String::new(),
            count_text: String::new(),
            preview_hidden: true,
            preview_body: String::new(),
            refine_disabled: true,
            refine_expanded: "false".into(),
            refine_title: String::new(),
            publish_disabled: true,
            publish_title: String::new(),
            receipt_hidden: true,
            receipt_text: String::new(),
            assist_visible: false,
            assist_question: String::new(),
            assist_chip: String::new(),
            assist_status: String::new(),
            assist_context: String::new(),
            assist_entity_name: String::new(),
            assist_ask_disabled: true,
            assist_question_focus: false,
            modal_active: false,
            modal_textarea: String::new(),
            schedule_value: String::new(),
            schedule_name: "scheduled_at".into(),
            schedule_type: "datetime-local".into(),
            schedule_title: "Schedule for later".into(),
            active_element: String::new(),
            feed_content_text: String::new(),
            feed_posts_rendered: 0,
            pending: None,
        };
        app.load_communities();
        app
    }

    fn draft_key(&self, id: &str) -> String {
        format!("gb-social-draft:{}", if id.is_empty() { "organization" } else { id })
    }

    fn store_get(&self, key: &str) -> String {
        self.store.get(key).cloned().unwrap_or_default()
    }

    fn store_set(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.store.remove(key);
        } else {
            self.store.insert(key.to_string(), value.to_string());
        }
    }

    fn read_draft(&self, id: &str) -> Draft {
        let raw = self.store_get(&self.draft_key(id));
        if raw.is_empty() {
            return Draft { text: String::new(), audience: "community".into(), revision: String::new() };
        }
        if raw.starts_with('{') {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
                let text = map.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                let audience = map
                    .get("audience")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty())
                    .unwrap_or("community")
                    .to_string();
                let revision = map.get("revision").and_then(Value::as_str).unwrap_or("").to_string();
                return Draft { text, audience, revision };
            }
        }
        Draft { text: raw, audience: "community".into(), revision: String::new() }
    }

    fn save_current(&mut self, force_revision: bool) -> Draft {
        let audience = if self.audience_select.value.is_empty() {
            "community".to_string()
        } else {
            self.audience_select.value.clone()
        };
        if let Some(draft) = &self.draft {
            if draft.text == self.content_value
                && draft.audience == audience
                && (!force_revision || !draft.revision.is_empty())
            {
                return draft.clone();
            }
        }
        self.revision_seq += 1;
        let draft = Draft {
            text: self.content_value.clone(),
            audience,
            revision: format!("rev-{}", self.revision_seq),
        };
        let payload = json!({
            "text": draft.text.clone(),
            "audience": draft.audience.clone(),
            "revision": draft.revision.clone(),
        })
        .to_string();
        let current = self.current.clone();
        let key = self.draft_key(&current);
        self.store_set(&key, &payload);
        self.draft = Some(draft.clone());
        draft
    }

    fn set_audience(&mut self, value: &str) {
        let wanted = if value.is_empty() { "community" } else { value };
        if let Some(index) = self
            .audience_select
            .options
            .iter()
            .position(|option| option.value == wanted)
        {
            self.audience_select.set_index(index);
        } else {
            self.audience_select.set_index(0);
        }
    }
}

#[path = "social_feed_model_part2.rs"]
mod social_feed_model_part2;
