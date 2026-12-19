use std::collections::{BTreeMap, HashMap};

use super::support::{require_text, suite};

#[derive(Clone, Debug)]
struct Community {
    id: String,
    name: String,
}

#[derive(Clone, Debug, Default)]
struct Draft {
    text: String,
    audience: String,
    revision: String,
}

#[derive(Clone, Debug)]
struct PendingPublish {
    destination: String,
    sent: Draft,
    view_revision: usize,
    finished: bool,
}

struct SocialApp {
    communities: Vec<Community>,
    current: String,
    loaded: bool,
    busy: bool,
    content: String,
    audience: String,
    status: String,
    draft_state: String,
    receipt_hidden: bool,
    receipt_html: String,
    publish_disabled: bool,
    draft: Draft,
    storage: BTreeMap<String, Draft>,
    volume_drafts: HashMap<String, Draft>,
    requests: Vec<PendingPublish>,
    view_revision: usize,
    revision_counter: usize,
}

impl SocialApp {
    fn boot() -> Self {
        let mut app = Self {
            communities: Vec::new(),
            current: String::new(),
            loaded: false,
            busy: false,
            content: String::new(),
            audience: "community".to_string(),
            status: String::new(),
            draft_state: String::new(),
            receipt_hidden: true,
            receipt_html: String::new(),
            publish_disabled: true,
            draft: Draft::default(),
            storage: BTreeMap::new(),
            volume_drafts: HashMap::new(),
            requests: Vec::new(),
            view_revision: 0,
            revision_counter: 0,
        };
        app.fill_communities(
            vec![
                Community {
                    id: "A".to_string(),
                    name: "Community A".to_string(),
                },
                Community {
                    id: "B".to_string(),
                    name: "Community B".to_string(),
                },
            ],
            false,
        );
        app
    }

    fn draft_key(id: &str) -> String {
        format!("gb-social-draft:{}", if id.is_empty() { "organization" } else { id })
    }

    fn store_get(&self, key: &str) -> Draft {
        if let Some(value) = self.volume_drafts.get(key) {
            return value.clone();
        }
        self.storage.get(key).cloned().unwrap_or_default()
    }

    fn store_set(&mut self, key: &str, value: Option<Draft>) {
        match value {
            Some(draft) => {
                self.storage.insert(key.to_string(), draft);
                self.volume_drafts.remove(key);
            }
            None => {
                self.storage.remove(key);
                self.volume_drafts.remove(key);
            }
        }
    }

    fn read_draft(&self, id: &str) -> Draft {
        let key = Self::draft_key(id);
        let saved = self.store_get(&key);
        Draft {
            text: saved.text,
            audience: if saved.audience.is_empty() {
                "community".to_string()
            } else {
                saved.audience
            },
            revision: saved.revision,
        }
    }

    fn selected_community(&self) -> Option<&Community> {
        self.communities
            .iter()
            .find(|item| item.id == self.current)
    }

    fn community_name(&self) -> String {
        match self.selected_community() {
            Some(community) => {
                if community.name.is_empty() {
                    community.id.clone()
                } else {
                    community.name.clone()
                }
            }
            None => "No community".to_string(),
        }
    }

    fn can_publish(&self) -> bool {
        true
    }

    fn hide_receipt(&mut self) {
        self.receipt_hidden = true;
        self.receipt_html.clear();
    }

    fn show_receipt(&mut self, ok: bool) {
        self.receipt_hidden = false;
        let label = self.community_name();
        if ok {
            self.receipt_html = format!(
                "<span class=\"social-inline-receipt-item is-ok\">✓ {label}</span>"
            );
        } else {
            self.receipt_html = format!(
                "<span class=\"social-inline-receipt-item is-error\">✗ {label}</span><button type=\"button\" class=\"social-inline-retry\" id=\"socialInlineRetry\">Retry this destination</button>"
            );
        }
    }

    fn update_destination(&mut self) {
        let allowed = self.can_publish();
        let busy = self.busy;
        let loaded = self.loaded;
        self.publish_disabled = busy || !loaded || !allowed;
    }

    fn update_preview(&mut self) {}

    fn save_current(&mut self, force_revision: bool) -> Draft {
        let audience = if self.audience.is_empty() {
            "community".to_string()
        } else {
            self.audience.clone()
        };
        if self.draft.text == self.content
            && self.draft.audience == audience
            && (!force_revision || !self.draft.revision.is_empty())
        {
            return self.draft.clone();
        }
        self.revision_counter += 1;
        let draft = Draft {
            text: self.content.clone(),
            audience,
            revision: format!("rev-{}", self.revision_counter),
        };
        self.draft = draft.clone();
        let key = Self::draft_key(&self.current);
        self.store_set(&key, Some(draft.clone()));
        draft
    }

    fn restore_draft(&mut self, id: &str) {
        let saved = self.read_draft(id);
        self.draft = saved.clone();
        self.view_revision += 1;
        self.status.clear();
        self.content = saved.text;
        self.audience = if saved.audience.is_empty() {
            "community".to_string()
        } else {
            saved.audience
        };
        self.update_preview();
        self.draft_state = if self.content.is_empty() {
            "No draft yet".to_string()
        } else {
            "Draft restored".to_string()
        };
    }

    fn fill_communities(&mut self, communities: Vec<Community>, preserve: bool) {
        let previous = if preserve {
            self.current.clone()
        } else {
            String::new()
        };
        self.communities = communities;
        let keep = self
            .communities
            .iter()
            .any(|item| item.id == previous);
        let mut next_current = self
            .communities
            .first()
            .map(|item| item.id.clone())
            .unwrap_or_default();
        if keep {
            next_current = previous;
        }
        self.current = next_current;
        self.loaded = true;
        if !keep {
            let current = self.current.clone();
            self.restore_draft(&current);
        }
        self.update_destination();
        self.update_preview();
    }

    fn text(&mut self, value: &str) {
        self.content = value.to_string();
        self.save_current(false);
        self.draft_state = "Saved locally".to_string();
        self.status.clear();
        self.update_preview();
    }

    fn publish(&mut self) {
        if self.busy {
            return;
        }
        let text = self.content.trim().to_string();
        if text.is_empty() {
            self.status = "Write something before publishing.".to_string();
            return;
        }
        if !self.can_publish() {
            self.status = "You no longer have permission to publish here.".to_string();
            return;
        }
        self.busy = true;
        self.publish_disabled = true;
        self.status = "Publishing…".to_string();
        self.hide_receipt();
        let sent = self.save_current(true);
        let destination = self.current.clone();
        let view_revision = self.view_revision;
        self.requests.push(PendingPublish {
            destination,
            sent,
            view_revision,
            finished: false,
        });
    }

    fn owns_draft(&self, sent: &Draft, destination: &str) -> bool {
        let audience = if self.audience.is_empty() {
            "community".to_string()
        } else {
            self.audience.clone()
        };
        self.current == destination
            && self.draft.revision == sent.revision
            && self.content == sent.text
            && audience == sent.audience
    }

    fn finish_request(&mut self, index: usize, ok: bool) {
        let pending = match self.requests.get_mut(index) {
            Some(entry) if !entry.finished => {
                entry.finished = true;
                entry.clone()
            }
            _ => return,
        };
        if ok {
            let current_draft = self.read_draft(&pending.destination);
            if current_draft.revision == pending.sent.revision {
                let key = Self::draft_key(&pending.destination);
                self.store_set(&key, None);
                if !self.owns_draft(&pending.sent, &pending.destination) {
                    if self.view_revision == pending.view_revision
                        && self.current == pending.destination
                    {
                        self.status = "Published.".to_string();
                        self.show_receipt(true);
                    }
                } else {
                    self.content.clear();
                    self.draft = Draft {
                        text: String::new(),
                        audience: pending.sent.audience.clone(),
                        revision: String::new(),
                    };
                    self.draft_state = "No draft yet".to_string();
                    if self.view_revision == pending.view_revision {
                        self.status = "Published.".to_string();
                        self.show_receipt(true);
                    }
                }
            }
        } else if self.owns_draft(&pending.sent, &pending.destination)
            && self.view_revision == pending.view_revision
        {
            self.status = "Could not publish. Your text is still here.".to_string();
            self.show_receipt(false);
        }
        self.busy = false;
        self.update_destination();
        self.update_preview();
    }
}

#[test]
fn social_receipt_failure_retry_and_success_contract() {
    let source = suite("social/social-inline.js");
    require_text(&source, "socialInlineRetry", "retry button id");
    require_text(&source, "is-error", "failure receipt class");
    require_text(&source, "is-ok", "success receipt class");
    require_text(&source, "Could not publish", "failure status");
    require_text(&source, "/api/social/posts", "publish endpoint");

    let mut app = SocialApp::boot();
    app.text("Alpha");
    app.publish();
    assert_eq!(app.requests.len(), 1, "one publish request is sent");
    app.finish_request(0, false);

    assert_eq!(app.content, "Alpha", "the failed draft stays editable");
    assert!(
        app.status.contains("Could not publish"),
        "the failure is reported"
    );
    assert!(!app.receipt_hidden, "a receipt is rendered");
    assert!(
        app.receipt_html.contains("is-error"),
        "the receipt marks the failure"
    );
    assert!(
        app.receipt_html.contains("socialInlineRetry"),
        "a targeted retry is offered"
    );

    app.publish();
    assert_eq!(app.requests.len(), 2, "retry sends only the failed destination again");
    app.finish_request(1, true);

    assert_eq!(app.content, "", "the successful retry clears the draft");
    assert!(
        app.receipt_html.contains("is-ok"),
        "the receipt marks the success"
    );
    assert_eq!(app.requests.len(), 2, "the successful post is not replayed");
}
