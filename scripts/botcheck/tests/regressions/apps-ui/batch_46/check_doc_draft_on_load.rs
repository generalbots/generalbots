use super::shared_draft_model::{DraftState, Editor, Fetch};
use serde_json::{json, Map, Value};

impl Editor {
    pub fn check_doc_draft_on_load(&mut self) {
        let doc_id = self.article_doc_id.clone();
        if doc_id.is_empty() || doc_id == "current" {
            return;
        }
        let key = format!("docs:{doc_id}");
        let state = self.state_of(&key);
        let state_name = Self::state_name(&state);
        if matches!(state, DraftState::Missing | DraftState::OtherUser) {
            self.hide_banner();
            return;
        }
        let stamp = match &state {
            DraftState::Ok(draft) => draft
                .get("t")
                .map(|value| value.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let signature = format!("{doc_id}|{state_name}|{stamp}");
        let same_record = self.prompts.get(&doc_id) == Some(&signature);
        if same_record
            && (self.banner_owned_by.as_deref() == Some(doc_id.as_str())
                || self.restoring.get(&doc_id) == Some(&signature))
        {
            return;
        }
        self.prompts.insert(doc_id.clone(), signature);
        if !matches!(state, DraftState::Ok(_)) {
            let message = Self::unavailable_message(&state);
            self.show_banner(&message, None);
            self.banner_owned_by = Some(doc_id);
            return;
        }
        self.show_banner(
            "You have unsaved changes from a previous session",
            Some("Restore"),
        );
        self.banner_owned_by = Some(doc_id);
    }

    pub fn banner_click(&mut self) {
        if self.banner_action.as_deref() == Some("restore") {
            self.restore_doc_draft();
        }
    }

    fn apply_draft_title(&mut self, doc_id: &str, title: &str) {
        self.title_value = title.to_string();
        if self.view_id.is_empty() || self.view_id == doc_id {
            self.view_title = title.to_string();
        }
        if self.row_doc_id == doc_id {
            self.row_text = title.to_string();
        }
    }

    fn server_title(&self, doc_id: &str) -> Option<String> {
        if !self.view_id.is_empty() && self.view_id != doc_id {
            return None;
        }
        Some(self.view_title.clone())
    }

    fn schedule_save(&mut self, doc_id: &str, content: &str, title: Option<String>) {
        let base_for_title = if title.is_some() {
            self.server_title(doc_id)
        } else {
            None
        };
        let entry = self.docs_writes.entry(doc_id.to_string()).or_default();
        if let Some(value) = title {
            if entry.title.is_none() {
                if let Some(base) = base_for_title {
                    entry.base_title = Some(base);
                }
            }
            entry.title = Some(value);
        }
        entry.content = content.to_string();
        self.status_text = "Saving...".to_string();
    }

    pub fn restore_doc_draft(&mut self) {
        let doc_id = self.article_doc_id.clone();
        if doc_id.is_empty() || doc_id == "current" {
            return;
        }
        let draft = match self.draft_load(&format!("docs:{doc_id}")) {
            Some(draft) => draft,
            None => return,
        };
        let stamp = draft
            .get("t")
            .map(|value| value.to_string())
            .unwrap_or_default();
        let signature = format!("{doc_id}|ok|{stamp}");
        if self.restoring.get(&doc_id) == Some(&signature) {
            return;
        }
        self.restoring.insert(doc_id.clone(), signature);
        if self.banner_owned_by.as_deref() == Some(doc_id.as_str()) {
            self.banner_owned_by = None;
            self.hide_banner();
        }
        let mut restore_title = draft
            .get("title")
            .map(Value::is_string)
            .unwrap_or(false);
        let title = draft
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let base_title = draft
            .get("baseTitle")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if restore_title && !base_title.is_empty() {
            if let Some(server) = self.server_title(&doc_id) {
                if server != base_title {
                    restore_title = false;
                }
            }
        }
        let content = draft
            .get("c")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        self.article_html = content.clone();
        if restore_title {
            self.schedule_save(&doc_id, &content, Some(title.clone()));
            self.apply_draft_title(&doc_id, &title);
        } else {
            self.schedule_save(&doc_id, &content, None);
        }
        if self.online {
            self.flush_doc_save(&doc_id);
        }
    }

    fn build_body(doc_id: &str, content: &str, title: Option<&str>) -> Value {
        let mut map = Map::new();
        map.insert("id".to_string(), json!(doc_id));
        map.insert("content".to_string(), json!(content));
        if let Some(value) = title {
            map.insert("title".to_string(), json!(value));
        }
        Value::Object(map)
    }

    pub fn flush_doc_save(&mut self, doc_id: &str) {
        let entry = match self.docs_writes.get(doc_id).cloned() {
            Some(entry) => entry,
            None => return,
        };
        let url = if entry.title.is_some() {
            "/api/docs/save"
        } else {
            "/api/docs/autosave"
        };
        let body = Self::build_body(doc_id, &entry.content, entry.title.as_deref());
        self.fetches.push(Fetch {
            url: url.to_string(),
            body,
        });
        if self.fetch_ok {
            if let Some(title) = &entry.title {
                self.apply_draft_title(doc_id, title);
            }
            if self.guard_mismatch {
                let conflict_kept = self.draft_save(
                    &format!("docs:{doc_id}"),
                    &entry.content,
                    entry.title.as_deref(),
                    entry.base_title.as_deref(),
                );
                let updated = entry.clone();
                if !conflict_kept {
                    self.status_text =
                        "Save failed — changes were not saved and no local copy could be kept"
                            .to_string();
                } else {
                    self.status_text =
                        "Another editor saved first — your draft is still kept".to_string();
                }
                self.docs_writes.insert(doc_id.to_string(), updated);
                return;
            }
            self.clear_draft(&format!("docs:{doc_id}"));
            self.hide_banner();
            self.banner_owned_by = None;
            self.prompts.remove(doc_id);
            self.status_text = "All changes saved".to_string();
            self.docs_writes.remove(doc_id);
            return;
        }
        let kept = self.draft_save(
            &format!("docs:{doc_id}"),
            &entry.content,
            entry.title.as_deref(),
            entry.base_title.as_deref(),
        );
        let updated = entry.clone();
        if kept {
            self.status_text = "Save failed — draft kept locally".to_string();
            let message = if self.online {
                "Save failed. A local draft is available."
            } else {
                "You're offline — changes are saved locally"
            };
            self.show_banner(message, None);
            self.banner_owned_by = Some(doc_id.to_string());
        } else {
            self.status_text =
                "Save failed — changes were not saved and no local copy could be kept".to_string();
        }
        self.docs_writes.insert(doc_id.to_string(), updated);
    }

    pub fn schedule_and_flush(
        &mut self,
        doc_id: &str,
        content: &str,
        title: Option<&str>,
    ) {
        self.schedule_save(doc_id, content, title.map(str::to_string));
        self.flush_doc_save(doc_id);
    }
}
