use super::super::common::translate;
use super::{
    char_slice, context_line, excerpt, Draft, PendingPublish, Post, SelectOption, SocialApp,
    MAX_LENGTH,
};

impl SocialApp {
    pub(super) fn community_name(&self) -> String {
        self.communities
            .iter()
            .find(|item| item.id == self.current)
            .map(|item| item.name.clone())
            .unwrap_or_else(|| translate("social-no-community", Some("No community"), &[]))
    }

    pub(super) fn can_publish(&self) -> bool {
        self.communities
            .iter()
            .find(|item| item.id == self.current)
            .map(|item| item.can_post)
            .unwrap_or(true)
    }

    pub(super) fn update_destination(&mut self) {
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

    pub(super) fn update_preview(&mut self) {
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

    pub(super) fn restore_draft(&mut self, id: &str) {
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

    pub(super) fn selected_text(&self) -> String {
        let value = &self.content_value;
        if self.selection_end > self.selection_start {
            let picked = char_slice(value, self.selection_start, self.selection_end);
            if !picked.trim().is_empty() {
                return picked.trim().to_string();
            }
        }
        value.trim().to_string()
    }

    pub(super) fn load_communities(&mut self) {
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

    pub(super) fn hide_assist(&mut self) {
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

    pub(super) fn recheck_posting(&mut self) -> bool {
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

    pub(super) fn hide_receipt(&mut self) {
        self.receipt_hidden = true;
        self.receipt_text.clear();
    }

    pub(super) fn show_receipt(&mut self, ok: bool, label: &str) {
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

    pub(super) fn owns_draft(&self, sent: &Draft, destination: &str) -> bool {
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
