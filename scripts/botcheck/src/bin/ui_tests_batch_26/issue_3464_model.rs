use serde_json::{json, Value};
use std::collections::HashMap;

use super::common::translate;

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

fn char_slice(value: &str, start: usize, end: usize) -> String {
    value
        .chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

fn excerpt(value: &str, limit: usize) -> String {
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

fn context_line(value: &str) -> String {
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

    fn community_name(&self) -> String {
        self.communities
            .iter()
            .find(|item| item.id == self.current)
            .map(|item| item.name.clone())
            .unwrap_or_else(|| translate("social-no-community", Some("No community"), &[]))
    }

    fn can_publish(&self) -> bool {
        self.communities
            .iter()
            .find(|item| item.id == self.current)
            .map(|item| item.can_post)
            .unwrap_or(true)
    }

    fn update_destination(&mut self) {
        let allowed = self.can_publish();
        self.publish_disabled = self.busy || !self.loaded || !allowed;
        self.publish_title = if allowed {
            translate("social-publish-hint", Some("Publish (Ctrl+Enter)"), &[])
        } else {
            translate(
                "social-publish-denied",
                Some("You no longer have permission to publish here."),
                &[],
            )
        };
        if !allowed {
            self.draft_state = self.publish_title.clone();
        }
    }

    fn update_preview(&mut self) {
        let text = self.content_value.trim().to_string();
        self.count_text = format!("{} / {}", self.content_value.chars().count(), MAX_LENGTH);
        self.refine_disabled = self.busy || !self.loaded || text.is_empty();
        self.refine_title = if self.refine_disabled {
            translate(
                "social-refine-empty",
                Some("Write a draft before asking Chat to refine it."),
                &[],
            )
        } else {
            translate(
                "social-refine-hint",
                Some("Select part of the draft, or use all of it, to ask Chat for a private revision."),
                &[],
            )
        };
        if text.is_empty() {
            self.preview_hidden = true;
            self.preview_body.clear();
            return;
        }
        self.preview_hidden = false;
        let count = text.chars().count();
        let shown = if count > 280 {
            format!("{}…", char_slice(&text, 0, 280))
        } else {
            text
        };
        self.preview_body = format!(
            "<div class=\"social-inline-preview-meta\"><span class=\"social-inline-preview-community\">{}</span><span class=\"social-inline-preview-audience\">{}</span></div><p>{}</p>",
            self.community_name(),
            self.audience_select.label(),
            shown
        );
    }

    fn restore_draft(&mut self, id: &str) {
        let saved = self.read_draft(id);
        self.draft = Some(saved.clone());
        self.view_revision += 1;
        self.status.clear();
        self.content_value = saved.text.clone();
        self.selection_start = 0;
        self.selection_end = 0;
        self.set_audience(&saved.audience);
        self.update_preview();
        self.draft_state = if saved.text.is_empty() {
            translate("social-draft-empty", Some("No draft yet"), &[])
        } else {
            translate("social-draft-restored", Some("Draft restored"), &[])
        };
    }

    fn selected_text(&self) -> String {
        let value = &self.content_value;
        if self.selection_end > self.selection_start {
            let picked = char_slice(value, self.selection_start, self.selection_end);
            if !picked.trim().is_empty() {
                return picked.trim().to_string();
            }
        }
        value.trim().to_string()
    }

    fn load_communities(&mut self) {
        self.community_calls += 1;
        self.calls.push(("GET".into(), "/api/social/my-communities".into()));
        let list = self.communities.clone();
        self.community_select.options = list
            .iter()
            .map(|item| SelectOption { value: item.id.clone(), text: item.name.clone() })
            .collect();
        if let Some(first) = list.first() {
            self.community_select.value = first.id.clone();
            self.community_select.selected_index = 0;
            self.current = first.id.clone();
        }
        self.loaded = true;
        let current = self.current.clone();
        self.restore_draft(&current);
        self.update_destination();
        self.update_preview();
    }

    pub fn dispatch_input(&mut self) {
        self.save_current(false);
        self.draft_state = translate("social-draft-saving", Some("Saved locally"), &[]);
        self.status.clear();
        self.update_preview();
    }

    pub fn dispatch_community_change(&mut self) {
        self.save_current(false);
        self.hide_assist();
        self.receipt_hidden = true;
        self.receipt_text.clear();
        self.current = self.community_select.value.clone();
        let current = self.current.clone();
        self.restore_draft(&current);
        self.update_destination();
        self.update_preview();
    }

    pub fn dispatch_audience_change(&mut self) {
        self.save_current(false);
        self.status.clear();
        self.update_preview();
    }

    fn hide_assist(&mut self) {
        self.assist_visible = false;
        self.assist_question.clear();
        self.assist_chip.clear();
        self.assist_status.clear();
        self.refine_expanded = "false".into();
        self.assist_ask_disabled = true;
    }

    pub fn refine_click(&mut self) {
        let text = self.selected_text();
        if text.is_empty() {
            self.status = translate(
                "social-refine-empty",
                Some("Write a draft before asking Chat to refine it."),
                &[],
            );
            return;
        }
        let community = self.community_name();
        let audience = self.audience_select.label();
        let excerpt_text = excerpt(&text, 160);
        let context = translate(
            "social-refine-context",
            Some("Post draft for {community} ({audience}): {excerpt}"),
            &[
                ("community", community.as_str()),
                ("audience", audience.as_str()),
                ("excerpt", excerpt_text.as_str()),
            ],
        );
        let entity_name = {
            let name = excerpt(&text, 60);
            if name.is_empty() { self.community_name() } else { name }
        };
        self.assist_visible = true;
        self.refine_expanded = "true".into();
        self.assist_question = translate(
            "social-assistant-question",
            Some("Help refine this post"),
            &[],
        );
        self.assist_chip = translate(
            "entity-chat-context-chip",
            Some("{type}: {name}"),
            &[("type", "app"), ("name", entity_name.as_str())],
        );
        self.assist_ask_disabled = false;
        self.assist_context = context;
        self.assist_entity_name = entity_name;
        self.assist_status.clear();
        self.assist_question_focus = true;
        self.status = translate(
            "social-refine-private",
            Some("Chat keeps this revision private. Nothing is posted until you publish."),
            &[],
        );
    }

    fn recheck_posting(&mut self) -> bool {
        if self.current.is_empty() {
            return true;
        }
        self.community_calls += 1;
        self.calls.push(("GET".into(), "/api/social/my-communities".into()));
        match self.communities.iter().find(|item| item.id == self.current) {
            Some(item) if item.can_post => true,
            _ => false,
        }
    }

    pub fn ask_click(&mut self) {
        if self.assist_ask_disabled {
            return;
        }
        let question = self.assist_question.trim().to_string();
        if question.is_empty() {
            self.assist_status = translate(
                "entity-chat-question-required",
                Some("Write a question first."),
                &[],
            );
            return;
        }
        if !self.recheck_posting() {
            self.assist_status = translate(
                "social-publish-denied",
                Some("You no longer have permission to publish here."),
                &[],
            );
            return;
        }
        let context = self.assist_context.clone();
        let entity_name = self.assist_entity_name.clone();
        let context_text_value = context_line(&context);
        let marker = format!("@app:{entity_name}");
        let mut prompt = question;
        if !context_text_value.is_empty() {
            let context_text = translate(
                "entity-chat-context",
                Some("Context: {context}"),
                &[("context", context_text_value.as_str())],
            );
            prompt = format!("{prompt}\n{context_text}");
        }
        let previous = self.chat_input.clone();
        let same = self
            .chat_mentions
            .iter()
            .any(|(kind, id)| kind.as_str() == "app" && id.as_str() == "social")
            && previous.contains(&marker);
        if !same {
            let draft = if previous.trim().is_empty() {
                format!("{marker} {prompt}")
            } else {
                let separator = if previous.chars().last().map(char::is_whitespace) == Some(false) {
                    "\n"
                } else {
                    ""
                };
                format!("{previous}{separator}{marker} {prompt}")
            };
            self.chat_input = draft;
            self.chat_mentions.push(("app".into(), "social".into()));
        }
        self.assist_status = translate(
            "entity-chat-handed-off",
            Some("Added to Chat as a draft. Nothing is sent from here."),
            &[],
        );
    }

    fn hide_receipt(&mut self) {
        self.receipt_hidden = true;
        self.receipt_text.clear();
    }

    fn show_receipt(&mut self, ok: bool, label: &str) {
        self.receipt_hidden = false;
        self.receipt_text = format!(
            "{}{}",
            if ok { "✓ " } else { "✗ " },
            label
        );
        if !ok {
            self.receipt_text.push_str(&translate(
                "social-retry-failed",
                Some("Retry this destination"),
                &[],
            ));
        }
    }

    fn owns_draft(&self, sent: &Draft, destination: &str) -> bool {
        self.current == destination
            && self.draft.as_ref().map(|draft| draft.revision.as_str())
                == Some(sent.revision.as_str())
            && self.content_value == sent.text
            && self.audience_select.value == sent.audience
    }

    pub fn begin_publish(&mut self) {
        if self.busy {
            return;
        }
        let text = self.content_value.trim().to_string();
        if text.is_empty() {
            self.status = translate(
                "social-content-required",
                Some("Write something before publishing."),
                &[],
            );
            return;
        }
        if !self.can_publish() {
            self.status = translate(
                "social-publish-denied",
                Some("You no longer have permission to publish here."),
                &[],
            );
            return;
        }
        self.busy = true;
        self.publish_disabled = true;
        self.status = translate("social-publishing", Some("Publishing…"), &[]);
        self.hide_receipt();
        let sent = self.save_current(true);
        let destination = self.current.clone();
        let revision = self.view_revision;
        self.post_attempts += 1;
        self.calls.push(("POST".into(), "/api/social/posts".into()));
        let result = if self.fail_posts > 0 {
            self.fail_posts -= 1;
            Err(503)
        } else {
            let post = Post {
                id: format!("post-{}", self.posts.len() + 1),
                content: text,
                visibility: sent.audience.clone(),
                community_id: destination.clone(),
                author: "Ana".into(),
            };
            self.posts.push(post.clone());
            Ok(post)
        };
        self.pending = Some(PendingPublish { destination, sent, revision, result });
    }

    pub fn settle_publish(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        match pending.result {
            Ok(_) => {
                if self.read_draft(&pending.destination).revision == pending.sent.revision {
                    let key = self.draft_key(&pending.destination);
                    self.store_set(&key, "");
                    if self.owns_draft(&pending.sent, &pending.destination) {
                        self.content_value.clear();
                        self.selection_start = 0;
                        self.selection_end = 0;
                        self.draft = Some(Draft {
                            text: String::new(),
                            audience: pending.sent.audience.clone(),
                            revision: String::new(),
                        });
                        self.draft_state = translate("social-draft-empty", Some("No draft yet"), &[]);
                        self.hide_assist();
                        self.status = translate("social-published", Some("Published."), &[]);
                        let name = self.community_name();
                        self.show_receipt(true, &name);
                        if pending.revision == self.view_revision && self.current == pending.destination {
                            self.feed_calls += 1;
                            self.calls.push(("GET".into(), "/api/social/feed".into()));
                            self.feed_posts_rendered = self.posts.len();
                            self.feed_content_text = self
                                .posts
                                .iter()
                                .map(|post| format!("<div class=\"social-post\"><div class=\"post-body\">{}</div></div>", post.content))
                                .collect::<Vec<_>>()
                                .join("");
                        }
                    } else if pending.revision == self.view_revision && self.current == pending.destination {
                        self.status = translate("social-published", Some("Published."), &[]);
                        let name = self.community_name();
                        self.show_receipt(true, &name);
                    }
                }
            }
            Err(_) => {
                if self.owns_draft(&pending.sent, &pending.destination)
                    && pending.revision == self.view_revision
                {
                    self.status = translate(
                        "social-publish-failed",
                        Some("Could not publish. Your text is still here."),
                        &[],
                    );
                    let name = self.community_name();
                    self.show_receipt(false, &name);
                }
            }
        }
        self.busy = false;
        self.update_destination();
        self.update_preview();
    }

    pub fn show_new_post_modal(&mut self) {
        self.modal_active = true;
        self.active_element = "post-textarea".into();
    }

    pub fn close_new_post_modal(&mut self) {
        self.modal_active = false;
        self.modal_textarea.clear();
    }

    pub fn schedule_post(&mut self) {
        self.active_element = "schedule-input".into();
        self.alerts.push((
            "Social".into(),
            "Pick a date and time to schedule your post".into(),
        ));
    }
}
