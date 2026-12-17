use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct ComposeFields {
    pub account: String,
    pub to: String,
    pub subject: String,
    pub in_reply_to: String,
}

#[derive(Clone, Debug)]
pub(super) struct View {
    id: String,
    subject: String,
    pub(super) body: String,
    sender_name: String,
    from: String,
    in_reply_to: String,
    connected: bool,
    smart_html: String,
}

#[derive(Clone, Debug)]
struct Source {
    view_id: String,
    email_id: String,
    from: String,
    to: String,
    subject: String,
    in_reply_to: String,
    account_id: String,
    signature: String,
    sender_name: String,
}

pub struct MailEnv {
    pub fields: ComposeFields,
    pub body: String,
    pub status: String,
    modal_open: bool,
    views: Vec<View>,
    pub current_view: String,
    smart_seq: usize,
    sources: BTreeMap<String, Source>,
    pub send_calls: Vec<Value>,
    deferred: bool,
    pending_load: Option<(String, Source)>,
    pub fetch_ok: bool,
    pub reply_response: Vec<String>,
}

fn translate(key: &str, fallback: &str) -> String {
    match key {
        "mail-smart-reply-stale" => "A mensagem mudou. Escolha uma resposta novamente.".to_string(),
        "mail-smart-reply-templates" => "Reply templates".to_string(),
        "mail-smart-reply-title" => "Smart replies".to_string(),
        _ => fallback.to_string(),
    }
}

fn translate_ready(name: &str) -> String {
    "Resposta para { $name } pronta para revisar".replace("{ $name }", name)
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn escape_js_attr(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "\\'")
        .replace('\r', "\\r")
        .replace('\n', "\\n")
}

pub fn extract_source_id(html: &str, suggestion: &str) -> String {
    let prefix = format!("onclick=\"useSmartReply('{suggestion}', '");
    let at = match html.find(&prefix) {
        Some(index) => index,
        None => return String::new(),
    };
    let rest = match html.get(at + prefix.len()..) {
        Some(text) => text,
        None => return String::new(),
    };
    match rest.find('\'') {
        Some(end) => match rest.get(..end) {
            Some(id) => id.to_string(),
            None => String::new(),
        },
        None => String::new(),
    }
}

impl View {
    fn signature(&self) -> String {
        format!("{}\u{0}{}", self.subject, self.body)
    }
}

impl MailEnv {
    pub fn boot(deferred: bool) -> Self {
        let view = View {
            id: "A".to_string(),
            subject: "Meeting".to_string(),
            body: "Can we meet Tuesday at 10?".to_string(),
            sender_name: "Ana".to_string(),
            from: "ana@example.invalid".to_string(),
            in_reply_to: "msg-42".to_string(),
            connected: true,
            smart_html: String::new(),
        };
        Self {
            fields: ComposeFields {
                account: "acct-1".to_string(),
                to: String::new(),
                subject: String::new(),
                in_reply_to: String::new(),
            },
            body: String::new(),
            status: String::new(),
            modal_open: false,
            views: vec![view],
            current_view: "A".to_string(),
            smart_seq: 0,
            sources: BTreeMap::new(),
            send_calls: Vec::new(),
            deferred,
            pending_load: None,
            fetch_ok: true,
            reply_response: vec!["Tuesday works".to_string()],
        }
    }

    fn view(&self, id: &str) -> Option<&View> {
        self.views.iter().find(|view| view.id == id)
    }

    pub(super) fn view_mut(&mut self, id: &str) -> Option<&mut View> {
        self.views.iter_mut().find(|view| view.id == id)
    }

    pub fn smart_html(&self, email_id: &str) -> &str {
        match self.view(email_id) {
            Some(view) => view.smart_html.as_str(),
            None => "",
        }
    }

    pub fn add_view(&mut self, id: &str, subject: &str, from: &str, in_reply_to: &str) {
        self.views.push(View {
            id: id.to_string(),
            subject: subject.to_string(),
            body: "Can we meet Tuesday at 10?".to_string(),
            sender_name: "Ana".to_string(),
            from: from.to_string(),
            in_reply_to: in_reply_to.to_string(),
            connected: true,
            smart_html: String::new(),
        });
    }

    fn source_from_view(&self, view_id: &str, email_id: &str) -> Option<Source> {
        let view = self.view(view_id)?;
        Some(Source {
            view_id: view.id.clone(),
            email_id: if email_id.is_empty() {
                view.id.clone()
            } else {
                email_id.to_string()
            },
            from: view.from.clone(),
            to: view.from.clone(),
            subject: view.subject.clone(),
            in_reply_to: view.in_reply_to.clone(),
            account_id: self.fields.account.clone(),
            signature: view.signature(),
            sender_name: view.sender_name.clone(),
        })
    }

    fn source_is_current(&self, source: &Source) -> bool {
        let view = match self.view(&source.view_id) {
            Some(value) => value,
            None => return false,
        };
        if !view.connected {
            return false;
        }
        if self.current_view != source.view_id {
            return false;
        }
        if view.from != source.from
            || view.subject != source.subject
            || view.in_reply_to != source.in_reply_to
        {
            return false;
        }
        if view.signature() != source.signature {
            return false;
        }
        view.id == source.email_id
    }

    fn open_compose(&mut self) {
        self.fields.to.clear();
        self.fields.subject.clear();
        self.fields.in_reply_to.clear();
        self.body.clear();
        self.status.clear();
        self.modal_open = true;
    }

    fn bound_to(&self, source: &Source) -> bool {
        self.modal_open
            && self.fields.in_reply_to == source.in_reply_to
            && self.fields.subject == source.subject
    }

    fn reply_begin(&mut self, source: &Source, text: Option<&str>, announce: bool, in_place: bool) {
        let reuse = in_place && self.bound_to(source);
        if !reuse {
            self.open_compose();
            self.fields.account = source.account_id.clone();
            self.fields.to = source.to.clone();
            self.fields.subject = source.subject.clone();
            self.fields.in_reply_to = source.in_reply_to.clone();
        }
        if let Some(value) = text {
            if !value.is_empty() {
                self.body = value.to_string();
            }
        }
        if announce {
            let name = if source.sender_name.is_empty() {
                source.to.clone()
            } else {
                source.sender_name.clone()
            };
            self.status = translate_ready(&name);
        }
    }

    pub fn click_reply(&mut self, view_id: &str) {
        let source = match self.source_from_view(view_id, "") {
            Some(value) => value,
            None => return,
        };
        self.reply_begin(&source, None, false, false);
    }

    fn remember_source(&mut self, source: &Source) -> String {
        self.smart_seq += 1;
        let id = format!("s{}", self.smart_seq);
        self.sources.insert(id.clone(), source.clone());
        id
    }

    fn show_suggestions(
        &mut self,
        view_id: &str,
        suggestions: &[String],
        generic: bool,
        source: Option<&Source>,
    ) {
        let source_id = match source {
            Some(value) => self.remember_source(value),
            None => String::new(),
        };
        let mut chips = String::new();
        for suggestion in suggestions {
            let escaped_js = escape_js_attr(suggestion);
            let escaped_text = escape_text(suggestion);
            if source_id.is_empty() {
                chips.push_str(&format!(
                    "<button type=\"button\" class=\"smart-reply-chip\" onclick=\"useSmartReply('{escaped_js}')\">{escaped_text}</button>"
                ));
            } else {
                chips.push_str(&format!(
                    "<button type=\"button\" class=\"smart-reply-chip\" onclick=\"useSmartReply('{escaped_js}', '{source_id}')\">{escaped_text}</button>"
                ));
            }
        }
        let label_key = if generic {
            "mail-smart-reply-templates"
        } else {
            "mail-smart-reply-title"
        };
        let label = translate(label_key, "Smart replies");
        let html = format!("<div class=\"smart-reply-label\">{label}</div>{chips}");
        if let Some(view) = self.view_mut(view_id) {
            view.smart_html = html;
        }
    }

    fn show_status(&mut self, view_id: &str, message: &str, error: bool) {
        let class = if error {
            "smart-reply-status is-error"
        } else {
            "smart-reply-status"
        };
        let html = format!(
            "<div class=\"{class}\" role=\"status\" aria-live=\"polite\">{}</div>",
            escape_text(message)
        );
        if let Some(view) = self.view_mut(view_id) {
            view.smart_html = html;
        }
    }

    fn fallback_suggestions(&self) -> Vec<String> {
        vec![
            "The proposed time works for me.".to_string(),
            "I can't make that time. Could we choose another?".to_string(),
            "Please confirm the time that works for you.".to_string(),
        ]
    }

    pub fn load_smart_replies(&mut self, email_id: &str) {
        if self.view(email_id).is_none() {
            return;
        }
        let source = match self.source_from_view(email_id, email_id) {
            Some(value) => value,
            None => return,
        };
        if self.deferred {
            self.pending_load = Some((email_id.to_string(), source));
            return;
        }
        if self.fetch_ok && !self.reply_response.is_empty() {
            let suggestions = self.reply_response.clone();
            self.show_suggestions(email_id, &suggestions, false, Some(&source));
        } else {
            let suggestions = self.fallback_suggestions();
            self.show_suggestions(email_id, &suggestions, true, Some(&source));
        }
    }

    pub fn resolve_pending(&mut self) {
        let pending = self.pending_load.take();
        let (email_id, source) = match pending {
            Some(value) => value,
            None => return,
        };
        if self.fetch_ok && !self.reply_response.is_empty() {
            let suggestions = self.reply_response.clone();
            self.show_suggestions(&email_id, &suggestions, false, Some(&source));
        } else {
            let suggestions = self.fallback_suggestions();
            self.show_suggestions(&email_id, &suggestions, true, Some(&source));
        }
    }

    pub fn use_smart_reply(&mut self, text: &str, source_id: &str) {
        if source_id.is_empty() {
            self.open_compose();
            self.body = text.to_string();
            return;
        }
        let source = self.sources.get(source_id).cloned();
        let valid = match &source {
            Some(value) => self.source_is_current(value),
            None => false,
        };
        if !valid {
            if let Some(value) = &source {
                let message = translate(
                    "mail-smart-reply-stale",
                    "The message changed. Choose a reply again.",
                );
                self.show_status(&value.view_id, &message, true);
            }
            return;
        }
        if let Some(value) = source {
            self.reply_begin(&value, Some(text), true, true);
        }
    }

    pub fn reset_fields(&mut self) {
        self.fields.to.clear();
        self.fields.subject.clear();
        self.fields.in_reply_to.clear();
        self.fields.account = "acct-1".to_string();
        self.body.clear();
        self.status.clear();
    }

    pub fn submit(&mut self) {
        let mut payload = json!({
            "account_id": self.fields.account.clone(),
            "to": self.fields.to.clone(),
            "subject": self.fields.subject.clone(),
            "body": self.body.clone(),
        });
        if !self.fields.in_reply_to.is_empty() {
            if let Some(object) = payload.as_object_mut() {
                object.insert(
                    "in_reply_to".to_string(),
                    Value::String(self.fields.in_reply_to.clone()),
                );
            }
        }
        self.send_calls.push(payload);
    }
}

