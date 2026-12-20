use super::support::regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const MARKER: &str = "QA-DECISION-42";
pub const DRAFT_KEY: &str = "gb-mail-draft:https://mail.example:account-1";

#[derive(Clone, Debug)]
pub struct SourceMessage {
    pub view: &'static str,
    pub subject: String,
    pub from: String,
    pub date: String,
    pub has_body: bool,
    pub plain: bool,
    pub body_text: String,
    pub body_html: String,
    pub inbox_attachments: Vec<String>,
    pub thread_attachments: Option<Vec<String>>,
    pub thread_has_attachments: bool,
    pub aria_busy: bool,
    pub adjacent: Vec<String>,
}

impl SourceMessage {
    pub fn default_thread() -> Self {
        Self {
            view: "thread",
            subject: "Budget".to_string(),
            from: "<ana@example.com>".to_string(),
            date: "Dec 14, 2026 10:24".to_string(),
            has_body: true,
            plain: true,
            body_text: format!("{MARKER} approve the budget"),
            body_html: String::new(),
            inbox_attachments: Vec::new(),
            thread_attachments: None,
            thread_has_attachments: false,
            aria_busy: false,
            adjacent: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> String {
        format!(
            "view={}|subject={}|from={}|date={}|has_body={}|plain={}|text={}|html={}|inbox={:?}|thread={:?}|has_att={}|busy={}|adj={:?}",
            self.view,
            self.subject,
            self.from,
            self.date,
            self.has_body,
            self.plain,
            self.body_text,
            self.body_html,
            self.inbox_attachments,
            self.thread_attachments,
            self.thread_has_attachments,
            self.aria_busy,
            self.adjacent
        )
    }

    fn attachment_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for name in &self.inbox_attachments {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !names.iter().any(|entry| entry == trimmed) {
                names.push(trimmed.to_string());
            }
        }
        if let Some(list) = &self.thread_attachments {
            for name in list {
                let trimmed = name.trim();
                if !trimmed.is_empty() && !names.iter().any(|entry| entry == trimmed) {
                    names.push(trimmed.to_string());
                }
            }
        }
        names
    }

    fn has_attachments(&self) -> bool {
        self.thread_has_attachments || !self.attachment_names().is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct FailurePanel {
    pub role: &'static str,
    pub aria_live: &'static str,
    pub load_error: String,
    pub class: String,
    pub retry: bool,
    pub cancel: bool,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub prevented: usize,
    pub stopped: bool,
}

pub struct ForwardApp {
    pub source: SourceMessage,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub thread: String,
    pub body: String,
    pub pending_attachments: Vec<String>,
    pub shows: usize,
    pub sends: Vec<Value>,
    pub saves: Vec<Value>,
    pub store: BTreeMap<String, String>,
    pub failure: Option<FailurePanel>,
    pub legacy_calls: usize,
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn value_after_replace(text: &str, pattern: &str, replacement: &str) -> String {
    regex(pattern).replace_all(text, replacement).into_owned()
}

fn text_from_markup(markup: &str) -> String {
    let mut text = value_after_replace(markup, r"(?i)<br\s*/?>", "\n");
    text = value_after_replace(
        &text,
        r"(?i)</(?:p|div|li|tr|h[1-6]|blockquote|pre)>",
        "\n",
    );
    text = value_after_replace(&text, r"<[^>]*>", "");
    for (pattern, replacement) in [
        (r"(?i)&nbsp;", " "),
        (r"(?i)&lt;", "<"),
        (r"(?i)&gt;", ">"),
        (r"(?i)&quot;", "\""),
        (r"(?i)&#39;", "'"),
        (r"(?i)&amp;", "&"),
    ] {
        text = value_after_replace(&text, pattern, replacement);
    }
    text = value_after_replace(&text, r"\n{3,}", "\n\n");
    text.trim().to_string()
}

fn plain_html(text: &str) -> String {
    let normalized = value_after_replace(text, r"\r\n?", "\n");
    escape(&normalized).replace('\n', "<br>")
}

fn quote_html(source: &SourceMessage) -> String {
    if !source.has_body {
        return String::new();
    }
    let raw_html = source.body_html.as_str();
    let mut text = source.body_text.clone();
    let html_like = regex(r"(?i)<[a-z][\s\S]*>").is_match(raw_html);
    if !source.plain && !raw_html.is_empty() && html_like {
        text = text_from_markup(raw_html);
    } else if text.trim().is_empty() {
        text = text_from_markup(raw_html);
    }
    if text.trim().is_empty() {
        String::new()
    } else {
        plain_html(&text)
    }
}

impl ForwardApp {
    pub fn new(source: SourceMessage) -> Self {
        Self {
            source,
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            subject: String::new(),
            thread: String::new(),
            body: String::new(),
            pending_attachments: vec!["old-draft.pdf".to_string()],
            shows: 0,
            sends: Vec::new(),
            saves: Vec::new(),
            store: BTreeMap::new(),
            failure: None,
            legacy_calls: 0,
        }
    }

    fn source_failed(&self) -> bool {
        self.source.aria_busy || !self.source.has_body
    }

    fn show_failure(&mut self) {
        self.failure = Some(FailurePanel {
            role: "status",
            aria_live: "polite",
            load_error: "1".to_string(),
            class: "mail-forward-load-error".to_string(),
            retry: true,
            cancel: true,
            text: "The original message could not be loaded, so it was not forwarded."
                .to_string(),
        });
    }

    fn reset_composer(&mut self) {
        self.to.clear();
        self.cc.clear();
        self.bcc.clear();
        self.subject.clear();
        self.thread.clear();
        self.body.clear();
        self.pending_attachments.clear();
        self.shows += 1;
    }

    pub fn forward(&mut self) -> Event {
        if self.source_failed() {
            self.show_failure();
            return Event {
                prevented: 1,
                stopped: true,
            };
        }
        self.failure = None;
        let source = self.source.clone();
        let from = source.from.trim().to_string();
        let date = source.date.trim().to_string();
        let subject = source.subject.trim().to_string();
        let files = source.attachment_names();
        let mut facts = Vec::new();
        if !from.is_empty() {
            facts.push(format!("From: {from}"));
        }
        if !date.is_empty() {
            facts.push(format!("Date: {date}"));
        }
        if !subject.is_empty() {
            facts.push(format!("Subject: {subject}"));
        }
        if !files.is_empty() {
            facts.push(format!("Attachments: {}", files.join(", ")));
        } else if source.has_attachments() {
            facts.push("Attachments: included (file names unavailable)".to_string());
        }
        let quoted = quote_html(&source);
        self.reset_composer();
        self.subject = subject;
        self.thread.clear();
        let mut lines = vec![format!(
            "<p class=\"mail-forward-heading\">{}</p>",
            escape("Forwarded message")
        )];
        if !facts.is_empty() {
            lines.push(format!(
                "<p class=\"mail-forward-meta\">{}</p>",
                facts
                    .iter()
                    .map(|fact| escape(fact))
                    .collect::<Vec<_>>()
                    .join("<br>")
            ));
        }
        if quoted.is_empty() {
            lines.push(format!(
                "<blockquote class=\"mail-forward-quote\" data-mail-forward-empty=\"1\">{}</blockquote>",
                escape("The original message has no text body.")
            ));
        } else {
            lines.push(format!(
                "<blockquote class=\"mail-forward-quote\">{quoted}</blockquote>"
            ));
        }
        self.body = format!(
            "<p><br></p><div class=\"mail-forwarded\">{}</div>",
            lines.join("")
        );
        Event {
            prevented: 1,
            stopped: true,
        }
    }

    pub fn retry_click(&mut self) {
        if self.source_failed() {
            return;
        }
        self.failure = None;
        self.forward();
    }

    pub fn cancel_click(&mut self) {
        self.failure = None;
    }

    pub fn restore_body(&mut self) {
        self.source.has_body = true;
        self.source.body_text = format!("{MARKER} approve the budget");
        self.source.plain = true;
    }

    fn attachment_payload(&self) -> Value {
        json!(self
            .pending_attachments
            .iter()
            .map(|name| json!({"filename": name.to_string()}))
            .collect::<Vec<_>>())
    }

    pub fn save_draft(&mut self) {
        let draft = json!({
            "subject": self.subject.clone(),
            "body": self.body.clone(),
            "attachments": self.attachment_payload(),
        });
        self.saves.push(draft.clone());
        self.store.insert(DRAFT_KEY.to_string(), draft.to_string());
    }

    pub fn submit(&mut self) {
        let payload = json!({
            "subject": self.subject.clone(),
            "body": self.body.clone(),
            "attachments": self.attachment_payload(),
        });
        self.sends.push(payload);
    }

    pub fn click_reply(&mut self) -> Event {
        self.legacy_calls += 1;
        Event {
            prevented: 0,
            stopped: false,
        }
    }
}
