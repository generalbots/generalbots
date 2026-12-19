//! Rust port of #3486 conversation context module behaviour and fixtures.

use serde_json::{json, Value};
use std::collections::BTreeMap;

use super::support::{encode_uri_component, load};

#[derive(Debug, Clone)]
pub struct Request {
    pub url: String,
    pub method: String,
    pub body: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct ResponseConfig {
    pub status: u16,
    pub text: String,
    pub reject: bool,
}

impl ResponseConfig {
    fn ok(text: &str) -> Self {
        Self { status: 200, text: text.to_string(), reject: false }
    }

    fn status(status: u16, text: &str) -> Self {
        Self { status, text: text.to_string(), reject: false }
    }

    fn succeeds(&self) -> bool {
        !self.reject && (200..300).contains(&self.status)
    }
}

#[derive(Debug)]
pub struct AssistLaunch {
    pub thread: String,
    pub mode: String,
    pub intent: String,
    pub reference: String,
    pub scopes: Vec<(String, bool)>,
}

#[derive(Debug)]
pub struct FollowUpLaunch {
    pub thread: String,
    pub action: String,
    pub scope_selected: Vec<String>,
    pub result_id: String,
}

#[derive(Debug)]
pub struct ContextUi {
    pub calls: Vec<Request>,
    pub notices: Vec<(String, String)>,
    pub opened: usize,
    pub mode: ResponseConfig,
    pub follow: ResponseConfig,
    pub link: ResponseConfig,
    pub search: ResponseConfig,
    pub results: BTreeMap<String, String>,
    pub panel_html: String,
    pub related_results_html: String,
    pub related_results_text: String,
    pub composer_text: String,
    pub composer_html: String,
    pub last_button_disabled: bool,
}

impl ContextUi {
    pub fn boot() -> Self {
        Self {
            calls: Vec::new(),
            notices: Vec::new(),
            opened: 0,
            mode: ResponseConfig::ok(r#"<article class="mail-assist-card">answer</article>"#),
            follow: ResponseConfig::ok(r#"<p id="mail-followup-done">created</p>"#),
            link: ResponseConfig::ok(r#"<div class="mail-thread-context">linked</div>"#),
            search: ResponseConfig::ok("<p>Ana</p>"),
            results: BTreeMap::new(),
            panel_html: String::new(),
            related_results_html: String::new(),
            related_results_text: String::new(),
            composer_text: String::new(),
            composer_html: String::new(),
            last_button_disabled: false,
        }
    }

    pub fn result(&self, id: &str) -> &str {
        self.results.get(id).map(String::as_str).unwrap_or("")
    }

    pub fn assist(&mut self, launch: &AssistLaunch) {
        if launch.thread.is_empty() {
            return;
        }
        let ids: Vec<String> = launch
            .scopes
            .iter()
            .filter(|(_, checked)| *checked)
            .map(|(id, _)| id.clone())
            .collect();
        self.last_button_disabled = true;
        self.calls.push(Request {
            url: format!(
                "/api/email/thread/{}/assist",
                encode_uri_component(&launch.thread)
            ),
            method: "POST".to_string(),
            body: Some(json!({
                "mode": launch.mode.clone(),
                "intent": launch.intent.clone(),
                "reference": launch.reference.clone(),
                "message_ids": ids,
            })),
        });
        let result_id = format!("mail-assist-result-{}", launch.thread);
        if self.mode.succeeds() {
            self.results.insert(result_id, self.mode.text.clone());
        } else {
            self.results.insert(
                result_id,
                r#"<p class="mail-assist-error" role="alert">The assistant could not answer. Try again.</p>"#
                    .to_string(),
            );
        }
        self.last_button_disabled = false;
    }

    pub fn follow_up(&mut self, launch: &FollowUpLaunch) {
        if launch.thread.is_empty() {
            return;
        }
        self.last_button_disabled = true;
        let note = launch.scope_selected.join(",");
        self.calls.push(Request {
            url: format!(
                "/api/email/thread/{}/follow-up",
                encode_uri_component(&launch.thread)
            ),
            method: "POST".to_string(),
            body: Some(json!({
                "action": launch.action.clone(),
                "title": "Follow-up from a conversation",
                "attachments": [],
                "note": note,
            })),
        });
        if self.follow.succeeds() {
            self.results.insert(launch.result_id.clone(), self.follow.text.clone());
        } else {
            self.results.insert(
                launch.result_id.clone(),
                r#"<p class="mail-followup-error" role="alert">The follow-up could not be prepared. Try again.</p>"#
                    .to_string(),
            );
        }
        self.last_button_disabled = false;
    }

    pub fn link(&mut self, thread: &str, kind: &str, record_id: &str, linked: bool) {
        if thread.is_empty() {
            return;
        }
        let record_type = if kind.is_empty() { "contact" } else { kind };
        self.calls.push(Request {
            url: format!(
                "/api/email/thread/{}{}",
                encode_uri_component(thread),
                if linked { "/link" } else { "/unlink" }
            ),
            method: "POST".to_string(),
            body: Some(json!({
                "record_type": record_type,
                "record_id": record_id,
            })),
        });
        if self.link.succeeds() {
            self.panel_html = self.link.text.clone();
        } else {
            self.notices.push((
                if linked {
                    "The record could not be linked.".to_string()
                } else {
                    "The record could not be unlinked.".to_string()
                },
                "error".to_string(),
            ));
        }
    }

    pub fn search(&mut self, thread: &str, active_kind: Option<&str>, query: &str) {
        if thread.is_empty() {
            return;
        }
        let kind = active_kind.filter(|value| !value.is_empty()).unwrap_or("contact");
        self.calls.push(Request {
            url: format!(
                "/api/ui/email/thread/{}/records?kind={}&q={}",
                encode_uri_component(thread),
                encode_uri_component(kind),
                encode_uri_component(query)
            ),
            method: "GET".to_string(),
            body: None,
        });
        if self.search.reject {
            self.related_results_text = "Search unavailable.".to_string();
            return;
        }
        self.related_results_html = if self.search.succeeds() {
            self.search.text.clone()
        } else {
            String::new()
        };
    }

    pub fn use_draft(&mut self, answer_text: &str) {
        self.opened += 1;
        self.composer_text = answer_text.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assist_posts_editable_intent_and_only_selected_messages() {
        let mut ui = ContextUi::boot();
        ui.assist(&AssistLaunch {
            thread: "t1".to_string(),
            mode: "commitments".to_string(),
            intent: "What did Ana promise?".to_string(),
            reference: "thread:t1".to_string(),
            scopes: vec![
                ("m1".to_string(), true),
                ("m2".to_string(), false),
                ("m3".to_string(), true),
            ],
        });
        let Some(call) = ui.calls.iter().find(|entry| entry.url.contains("/assist")) else {
            assert!(false, "assist request");
            return;
        };
        assert_eq!(call.url, "/api/email/thread/t1/assist", "the thread id is encoded into the route");
        let Some(body) = call.body.as_ref() else {
            assert!(false, "assist body");
            return;
        };
        assert_eq!(body.get("mode").and_then(Value::as_str), Some("commitments"),
            "the chosen mode is carried");
        assert_eq!(body.get("intent").and_then(Value::as_str), Some("What did Ana promise?"),
            "the editable intent is carried");
        assert_eq!(body.get("reference").and_then(Value::as_str), Some("thread:t1"),
            "the reference is carried");
        let expected_ids = json!(["m1", "m3"]);
        assert_eq!(body.get("message_ids"), Some(&expected_ids), "only checked messages are in scope");
        assert!(ui.result("mail-assist-result-t1").contains("answer"),
            "the server answer is shown in the result region");
        assert!(!ui.last_button_disabled, "the launcher is usable again");
    }

    #[test]
    fn failed_assist_is_an_alert_and_never_a_fabricated_answer() {
        let mut ui = ContextUi::boot();
        ui.mode = ResponseConfig::status(503, "");
        ui.assist(&AssistLaunch {
            thread: "t2".to_string(),
            mode: "ask".to_string(),
            intent: String::new(),
            reference: String::new(),
            scopes: Vec::new(),
        });
        let result = ui.result("mail-assist-result-t2");
        assert!(result.contains(r#"role="alert""#), "the failure is an alert");
        assert!(result.contains("could not answer"), "the failure explains itself");
        assert!(!result.contains("<article"), "no fake answer is left behind");
    }

    #[test]
    fn follow_up_posts_explicit_action_and_one_selected_message_scope() {
        let mut ui = ContextUi::boot();
        ui.follow_up(&FollowUpLaunch {
            thread: "t3".to_string(),
            action: "task".to_string(),
            scope_selected: vec!["m9".to_string(), "m10".to_string()],
            result_id: "mail-followup-result-t3".to_string(),
        });
        let Some(call) = ui.calls.iter().find(|entry| entry.url.contains("/follow-up")) else {
            assert!(false, "follow-up request");
            return;
        };
        assert_eq!(call.url, "/api/email/thread/t3/follow-up", "the thread route is used");
        let Some(body) = call.body.as_ref() else {
            assert!(false, "follow-up body");
            return;
        };
        assert_eq!(body.get("action").and_then(Value::as_str), Some("task"),
            "the requested action is carried");
        assert!(body.get("title").and_then(Value::as_str).map(|value| !value.is_empty()).unwrap_or(false),
            "the destination title is carried");
        let expected_attachments = json!([]);
        assert_eq!(body.get("attachments"), Some(&expected_attachments),
            "no unselected attachment is sent");
        assert_eq!(body.get("note").and_then(Value::as_str), Some("m9,m10"),
            "the selected message scope is recorded");
        assert_eq!(ui.opened, 0, "a follow-up does not open the composer");
        assert!(ui.result("mail-followup-result-t3").contains("created"),
            "the server follow-up result is shown");
    }

    #[test]
    fn link_and_unlink_name_related_record_and_report_failure() {
        let mut ui = ContextUi::boot();
        ui.link("t4", "contact", "c1", true);
        let Some(call) = ui.calls.iter().find(|entry| entry.url.contains("/link")) else {
            assert!(false, "link request");
            return;
        };
        assert_eq!(call.url, "/api/email/thread/t4/link", "the link route names the thread");
        let Some(body) = call.body.as_ref() else {
            assert!(false, "link body");
            return;
        };
        assert_eq!(body.get("record_type").and_then(Value::as_str), Some("contact"));
        assert_eq!(body.get("record_id").and_then(Value::as_str), Some("c1"),
            "the explicit record is carried");
        assert!(ui.panel_html.contains("linked"), "the panel is refreshed from the server");

        ui.link.reject = true;
        ui.link("t4", "contact", "c1", false);
        let Some(unlink) = ui.calls.iter().find(|entry| entry.url.ends_with("/unlink")) else {
            assert!(false, "unlink request");
            return;
        };
        assert_eq!(unlink.url, "/api/email/thread/t4/unlink");
        assert_eq!(ui.notices.len(), 1, "an unlink failure is reported once");
        assert_eq!(ui.notices[0].1, "error", "an unlink failure is an error notification");
        assert!(ui.notices[0].0.contains("could not be unlinked"), "the failure names the action");
    }

    #[test]
    fn search_uses_active_related_tab_and_leaves_honest_failure() {
        let mut ui = ContextUi::boot();
        ui.search("t5", Some("account"), "Ana & Co");
        let Some(call) = ui.calls.iter().find(|entry| entry.url.contains("/records?")) else {
            assert!(false, "search request");
            return;
        };
        assert!(call.url.contains("/api/ui/email/thread/t5/records?kind=account"),
            "the active tab and thread are used: {}", call.url);
        assert!(call.url.contains("q=Ana%20%26%20Co"), "the query is encoded: {}", call.url);
        assert!(ui.related_results_html.contains("Ana"), "the result fragment is shown");

        ui.search.reject = true;
        ui.search("t5", Some("account"), "Ana & Co");
        assert!(ui.related_results_text.contains("Search unavailable"),
            "a failed search says it is unavailable");
    }

    #[test]
    fn use_draft_writes_plain_text_and_cannot_inject_markup() {
        let mut ui = ContextUi::boot();
        let answer = "Hi <img src=x onerror=alert(1)>";
        ui.use_draft(answer);
        assert_eq!(ui.opened, 1, "the composer is opened for the draft");
        assert_eq!(ui.composer_text, answer, "the answer is written as text");
        assert!(ui.composer_html.is_empty(), "no markup is written into the composer");
    }

    #[test]
    fn context_module_never_sends_mail_and_boot_has_no_requests() {
        let ui = ContextUi::boot();
        let source = load("botui/ui/suite/mail/modules/09_thread_context.js");
        assert!(!source.contains("/api/email/send"), "no send route is present");
        assert!(
            !source.contains("compose-body") || source.contains("textContent"),
            "composer writes use textContent"
        );
        assert!(source.contains("window.MailContext"), "module exposes MailContext");
        assert!(source.contains(r#"role="alert""#), "errors render as alerts");
        assert!(ui.calls.is_empty(), "loading the module sends no request");
    }
}
