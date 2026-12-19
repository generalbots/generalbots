use super::improve_article::{block_index_for, Anchor, ApplyResult, Article, Panel, SaveCall, UndoCall};
use super::improve_model::ImproveModel;

impl ImproveModel {
    pub fn render_panel(&mut self) {
        let anchor = match &self.anchor {
            Some(anchor) => anchor.clone(),
            None => return,
        };
        self.panel = Some(Panel {
            original: anchor.text.clone(),
            proposed: self.proposal.clone(),
            data_view: "original".to_string(),
            replace_label: "Replace selection".to_string(),
            insert_label: "Insert below".to_string(),
            copy_label: "Copy".to_string(),
            discard_label: "Discard".to_string(),
            status: String::new(),
            replace_disabled: false,
            insert_disabled: false,
        });
        let verdict = self.validate();
        if !verdict.0 {
            self.refuse_panel(&verdict.1);
        }
    }

    fn validate(&self) -> (bool, String) {
        let anchor = match &self.anchor {
            Some(anchor) => anchor,
            None => return (false, "missing".to_string()),
        };
        if self.used.contains(&anchor.id) {
            return (false, "used".to_string());
        }
        let article = match &self.article {
            Some(article) => article,
            None => return (false, "document".to_string()),
        };
        if article.doc_id != anchor.doc_id {
            return (false, "document".to_string());
        }
        if article.read_only {
            return (false, "readonly".to_string());
        }
        let text = article.text();
        let slice = match text.get(anchor.start..anchor.end) {
            Some(value) => value,
            None => "",
        };
        if article.revision != anchor.revision || slice != anchor.text {
            return (false, "stale".to_string());
        }
        (true, String::new())
    }

    fn reason_text(reason: &str) -> &'static str {
        match reason {
            "used" => "This suggestion was already applied.",
            "readonly" => "This document is read-only. The suggestion was kept.",
            "missing" | "document" => {
                "No selection is linked to this suggestion. Select the passage again."
            }
            _ => "The selected passage changed. The suggestion was kept; select the target again.",
        }
    }

    fn refuse_panel(&mut self, reason: &str) {
        if let Some(panel) = self.panel.as_mut() {
            panel.replace_disabled = true;
            panel.insert_disabled = true;
            panel.status = Self::reason_text(reason).to_string();
        }
    }

    pub fn panel_action(&mut self, action: &str) {
        match action {
            "replace" => {
                self.apply();
            }
            "insert" => {
                self.insert_below();
            }
            "copy" => {
                self.copy();
            }
            "discard" => {
                self.discard();
            }
            "view-proposed" | "view-original" => {
                if let Some(panel) = self.panel.as_mut() {
                    panel.data_view = if action == "view-proposed" {
                        "proposed".to_string()
                    } else {
                        "original".to_string()
                    };
                }
            }
            _ => {}
        }
    }

    pub fn apply(&mut self) -> ApplyResult {
        let verdict = self.validate();
        if !verdict.0 {
            self.refuse_panel(&verdict.1);
            return ApplyResult {
                ok: false,
                reason: verdict.1,
            };
        }
        if self.proposal.is_empty() {
            return ApplyResult {
                ok: false,
                reason: "empty".to_string(),
            };
        }
        let anchor = match self.anchor.clone() {
            Some(anchor) => anchor,
            None => {
                return ApplyResult {
                    ok: false,
                    reason: "missing".to_string(),
                }
            }
        };
        let replacement = self.proposal.clone();
        if self.undo_native {
            self.undoCalls.push(UndoCall {
                command: "insertText".to_string(),
                text: replacement.clone(),
            });
        }
        let applied = match self.article.as_mut() {
            Some(article) => article.replace_range(anchor.start, anchor.end, &replacement),
            None => false,
        };
        if !applied {
            if let Some(panel) = self.panel.as_mut() {
                panel.status =
                    "The replacement could not be applied. The suggestion was kept.".to_string();
            }
            return ApplyResult {
                ok: false,
                reason: "failed".to_string(),
            };
        }
        self.used.insert(anchor.id.clone());
        self.after_change(&anchor);
        self.hint = None;
        self.highlight = None;
        self.panel = None;
        ApplyResult {
            ok: true,
            reason: String::new(),
        }
    }

    fn after_change(&mut self, anchor: &Anchor) {
        let markup = match &self.article {
            Some(article) => article.markup(),
            None => String::new(),
        };
        self.save_calls.push(SaveCall {
            id: anchor.doc_id.clone(),
            markup,
        });
    }

    pub fn insert_below(&mut self) -> ApplyResult {
        let verdict = self.validate();
        if !verdict.0 {
            self.refuse_panel(&verdict.1);
            return ApplyResult {
                ok: false,
                reason: verdict.1,
            };
        }
        if self.proposal.is_empty() {
            return ApplyResult {
                ok: false,
                reason: "empty".to_string(),
            };
        }
        let anchor = match self.anchor.clone() {
            Some(anchor) => anchor,
            None => {
                return ApplyResult {
                    ok: false,
                    reason: "missing".to_string(),
                }
            }
        };
        let proposal = self.proposal.clone();
        let inserted = match self.article.as_mut() {
            Some(article) => {
                let block = block_index_for(&article.paragraphs, anchor.start);
                let index = match block {
                    Some(index) => index + 1,
                    None => article.paragraphs.len(),
                };
                article.paragraphs.insert(index, proposal);
                true
            }
            None => false,
        };
        if !inserted {
            return ApplyResult {
                ok: false,
                reason: "document".to_string(),
            };
        }
        self.used.insert(anchor.id.clone());
        self.after_change(&anchor);
        self.hint = None;
        self.highlight = None;
        self.panel = None;
        ApplyResult {
            ok: true,
            reason: String::new(),
        }
    }

    pub fn copy(&mut self) -> bool {
        if self.proposal.is_empty() {
            return false;
        }
        self.copies.push(self.proposal.clone());
        if let Some(panel) = self.panel.as_mut() {
            panel.status = "Copied.".to_string();
        }
        true
    }

    pub fn discard(&mut self) {
        self.anchor = None;
        self.proposal.clear();
        self.awaiting = false;
        self.hint = None;
        self.panel = None;
        self.highlight = None;
    }

    pub fn edit_selection(&mut self) {
        if self.anchor.is_some() {
            self.last_original_text = self.text();
        }
        if let Some(article) = self.article.as_mut() {
            if let Some(second) = article.paragraphs.get_mut(1) {
                *second = second.replace("batatas", "bananas");
            }
        }
    }

    pub fn remove_article(&mut self) {
        self.last_original_text = self.text();
        if let Some(article) = self.article.take() {
            self.removed_text = Some(article.text());
        }
    }

    pub fn move_to(&mut self, doc_id: &str) {
        self.last_original_text = self.text();
        self.article = Some(Article::new(
            doc_id,
            "1",
            vec!["Outro documento".to_string()],
        ));
    }

    pub fn set_read_only(&mut self, value: bool) {
        if let Some(article) = self.article.as_mut() {
            article.read_only = value;
        }
    }

    pub fn bump_revision(&mut self, revision: &str) {
        if let Some(article) = self.article.as_mut() {
            article.revision = revision.to_string();
        }
    }
}
