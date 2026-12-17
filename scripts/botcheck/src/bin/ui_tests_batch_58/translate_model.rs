use super::support::regex;
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct Call {
    url: String,
    body: Value,
}

#[derive(Clone, Debug)]
struct Op {
    id: u64,
    lang: String,
    modal: bool,
    article_id: usize,
    doc_id: String,
    html: String,
    revision: Option<i64>,
    selection_end: usize,
    cancelled: bool,
    applied: bool,
    started: bool,
    proposal: Option<String>,
}

#[derive(Clone, Debug)]
struct DeferredTranslation {
    op_id: u64,
    resolved: bool,
}

#[derive(Clone, Debug)]
struct DeferredSave {
    op_id: u64,
    resolved: bool,
}

pub struct TranslateEnv {
    active_article_id: usize,
    doc_id: String,
    pub html: String,
    pub revision: Option<i64>,
    pub selection_end: usize,
    pub hold_saves: bool,
    pub calls: Vec<Call>,
    status_calls: Vec<(String, bool)>,
    pub snapshots: Vec<Value>,
    pub input_events: usize,
    pub caret_calls: Vec<usize>,
    page_count_calls: usize,
    seq: u64,
    ops: Vec<Op>,
    current_id: Option<u64>,
    pub modal_html: String,
    deferred_translations: Vec<DeferredTranslation>,
    deferred_saves: Vec<DeferredSave>,
}

fn plain_text_length(html: &str) -> usize {
    regex(r"<[^>]*>")
        .replace_all(html, "")
        .chars()
        .count()
}

impl TranslateEnv {
    pub fn new(html: &str) -> Self {
        Self {
            active_article_id: 1,
            doc_id: "d1".to_string(),
            html: html.to_string(),
            revision: None,
            selection_end: 0,
            hold_saves: false,
            calls: Vec::new(),
            status_calls: Vec::new(),
            snapshots: Vec::new(),
            input_events: 0,
            caret_calls: Vec::new(),
            page_count_calls: 0,
            seq: 0,
            ops: Vec::new(),
            current_id: None,
            modal_html: String::new(),
            deferred_translations: Vec::new(),
            deferred_saves: Vec::new(),
        }
    }

    fn op(&self, id: u64) -> &Op {
        self.ops
            .iter()
            .find(|op| op.id == id)
            .unwrap_or_else(|| { assert!(false, "operation exists"); unreachable!() })
    }

    fn op_mut(&mut self, id: u64) -> &mut Op {
        self.ops
            .iter_mut()
            .find(|op| op.id == id)
            .unwrap_or_else(|| { assert!(false, "operation exists"); unreachable!() })
    }

    fn set_status(&mut self, message: &str, is_error: bool) {
        self.status_calls.push((message.to_string(), is_error));
    }

    pub fn last_status(&self) -> String {
        self.status_calls
            .last()
            .map(|(message, _)| message.clone())
            .unwrap_or_default()
    }

    fn is_current(&self, id: u64) -> bool {
        self.current_id == Some(id) && {
            let op = self.op(id);
            !op.cancelled && !op.applied
        }
    }

    fn is_fresh(&self, id: u64) -> bool {
        if !self.is_current(id) {
            return false;
        }
        let op = self.op(id);
        if op.article_id != self.active_article_id
            || op.doc_id != self.doc_id
            || op.html != self.html
        {
            return false;
        }
        if let Some(snapshot_revision) = op.revision {
            if let Some(live_revision) = self.revision {
                if live_revision != snapshot_revision {
                    return false;
                }
            }
        }
        true
    }

    pub fn translate_calls(&self) -> Vec<&Call> {
        self.calls
            .iter()
            .filter(|call| call.url == "/api/docs/ai/translate")
            .collect()
    }

    pub fn translated_saves(&self) -> Vec<&Call> {
        self.calls
            .iter()
            .filter(|call| {
                call.url == "/api/docs/autosave"
                    && call
                        .body
                        .get("content")
                        .and_then(Value::as_str)
                        .map(|content| content.contains("Price 42"))
                        .unwrap_or(false)
            })
            .collect()
    }

    fn render_pending(&mut self, id: u64) {
        let op_id = self.op(id).id;
        self.modal_html = format!(
            "<div data-translate-op=\"{op_id}\"><p id=\"translate-status\">Translating...</p></div>"
        );
        self.set_status("Translating...", false);
    }

    fn render_form(&mut self, id: u64, message: &str, is_error: bool) {
        let op_id = self.op(id).id;
        self.modal_html = format!(
            "<div data-translate-op=\"{op_id}\"><p id=\"translate-status\">{message}</p></div>"
        );
        if !message.is_empty() {
            self.set_status(message, is_error);
        }
    }

    fn render_review(&mut self, id: u64, proposal: &str) {
        let op_id = self.op(id).id;
        self.modal_html = format!(
            "<div data-translate-op=\"{op_id}\"><div id=\"translate-review\">{proposal}</div>\
             <button id=\"translate-discard\">Discard</button>\
             <button id=\"translate-apply\">Apply</button>\
             <p id=\"translate-status\">Translation ready for review.</p></div>"
        );
        self.set_status("Translation ready for review.", false);
    }

    fn begin(&mut self, lang: &str, modal: bool) -> u64 {
        if let Some(current) = self.current_id {
            let old = self.op_mut(current);
            if !old.applied {
                old.cancelled = true;
                old.proposal = None;
            }
        }
        self.seq += 1;
        let id = self.seq;
        self.ops.push(Op {
            id,
            lang: if lang.is_empty() {
                "English".to_string()
            } else {
                lang.to_string()
            },
            modal,
            article_id: self.active_article_id,
            doc_id: self.doc_id.clone(),
            html: self.html.clone(),
            revision: self.revision,
            selection_end: self.selection_end,
            cancelled: false,
            applied: false,
            started: true,
            proposal: None,
        });
        self.current_id = Some(id);
        id
    }

    fn send_translation(&mut self, id: u64) {
        if !self.is_current(id) {
            return;
        }
        let (doc_id, html, lang) = {
            let op = self.op(id);
            (op.doc_id.clone(), op.html.clone(), op.lang.clone())
        };
        self.calls.push(Call {
            url: "/api/docs/ai/translate".to_string(),
            body: json!({
                "document_id": doc_id,
                "action": "translate",
                "prompt": lang.clone(),
                "selected_text": html,
                "translate_lang": lang
            }),
        });
        self.deferred_translations.push(DeferredTranslation {
            op_id: id,
            resolved: false,
        });
    }

    fn translate_request(&mut self, id: u64) {
        let (doc_id, html) = {
            let op = self.op(id);
            (op.doc_id.clone(), op.html.clone())
        };
        self.calls.push(Call {
            url: "/api/docs/autosave".to_string(),
            body: json!({"id": doc_id, "content": html}),
        });
        if self.hold_saves {
            self.deferred_saves.push(DeferredSave {
                op_id: id,
                resolved: false,
            });
            return;
        }
        self.send_translation(id);
    }

    pub fn translate_start(&mut self, lang: &str) {
        let id = self.begin(lang, true);
        self.render_pending(id);
        self.translate_request(id);
    }

    pub fn release_save(&mut self) {
        let index = self
            .deferred_saves
            .iter()
            .position(|item| !item.resolved)
            .unwrap_or_else(|| { assert!(false, "pending save exists"); unreachable!() });
        self.deferred_saves[index].resolved = true;
        let op_id = self.deferred_saves[index].op_id;
        if self.is_current(op_id) {
            self.send_translation(op_id);
        }
    }

    pub fn resolve_translation(&mut self, index: usize, payload: Value) {
        let item = self
            .deferred_translations
            .get_mut(index)
            .unwrap_or_else(|| { assert!(false, "pending translation exists"); unreachable!() });
        item.resolved = true;
        let op_id = item.op_id;
        let result = if payload.get("result").and_then(Value::as_str) == Some("unavailable")
            || payload.get("error").is_some()
        {
            Err(())
        } else {
            let translated = ["content", "response", "text"]
                .iter()
                .find_map(|key| {
                    payload
                        .get(*key)
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_default();
            if translated.is_empty() {
                Err(())
            } else {
                Ok(translated)
            }
        };
        if !self.is_current(op_id) {
            return;
        }
        match result {
            Err(()) => {
                self.render_form(op_id, "Translation unavailable", true);
            }
            Ok(html) => {
                if !self.is_fresh(op_id) {
                    self.op_mut(op_id).proposal = None;
                    self.render_form(
                        op_id,
                        "The document changed. Generate a new translation.",
                        true,
                    );
                    return;
                }
                self.op_mut(op_id).proposal = Some(html.clone());
                self.render_review(op_id, &html);
            }
        }
    }

    fn render_stale(&mut self, id: u64) {
        self.op_mut(id).proposal = None;
        self.render_form(
            id,
            "The document changed. Generate a new translation.",
            true,
        );
    }

    pub fn translate_apply(&mut self) -> bool {
        let Some(op_id) = self.current_id else {
            return false;
        };
        if self.op(op_id).proposal.is_none() || self.op(op_id).applied {
            return false;
        }
        if !self.is_fresh(op_id) {
            if self.current_id == Some(op_id) {
                self.render_stale(op_id);
            } else {
                self.set_status("The document changed. Generate a new translation.", true);
            }
            return false;
        }
        let (lang, doc_id, proposal_html, selection_end) = {
            let op = self.op(op_id);
            (
                op.lang.clone(),
                op.doc_id.clone(),
                op.proposal.clone().unwrap_or_else(|| { assert!(false, "proposal present"); unreachable!() }),
                op.selection_end,
            )
        };
        self.op_mut(op_id).applied = true;
        self.html = proposal_html.clone();
        self.input_events += 1;
        let length = plain_text_length(&proposal_html);
        self.caret_calls.push(selection_end.min(length));
        self.page_count_calls += 1;
        self.set_status(&format!("Translated to {lang}"), false);
        self.calls.push(Call {
            url: "/api/docs/autosave".to_string(),
            body: json!({"id": doc_id, "content": proposal_html.clone()}),
        });
        self.snapshots.push(json!({
            "resourceType": "docs",
            "resourceId": doc_id,
            "content": proposal_html
        }));
        if self.current_id == Some(op_id) {
            self.current_id = None;
        }
        self.modal_html.clear();
        true
    }

    pub fn translate_cancel(&mut self) -> bool {
        let current = self.current_id;
        let started = current.map(|id| self.op(id).started).unwrap_or(false);
        if let Some(id) = current {
            let op = self.op_mut(id);
            if !op.applied {
                op.cancelled = true;
                op.proposal = None;
            }
        }
        self.current_id = None;
        self.modal_html.clear();
        if started {
            self.set_status("Translation cancelled. Your text was kept.", false);
        }
        current.is_some()
    }

    pub fn close_translate_modal(&mut self) {
        if let Some(id) = self.current_id {
            let op = self.op(id);
            if op.modal && !op.applied {
                self.translate_cancel();
                return;
            }
        }
        self.modal_html.clear();
    }

    pub fn switch_article(&mut self, html: &str, doc_id: &str) {
        self.active_article_id += 1;
        self.doc_id = doc_id.to_string();
        self.html = html.to_string();
        self.revision = None;
    }
}
