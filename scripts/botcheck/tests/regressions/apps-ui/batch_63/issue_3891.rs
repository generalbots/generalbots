use serde_json::{json, Value};
use std::collections::VecDeque;

use super::support::{require_text, suite};

const SENDER_REASON: &str = "Enter part of the sender address, e.g. @company.com.";
const NAME_REASON: &str = "Give the rule a name.";
const NAME_ID: &str = "new-rule-name";
const SENDER_ID: &str = "new-rule-condition";

pub struct RuleField {
    pub value: String,
    pub validity: Vec<String>,
    pub reported: u32,
}

pub struct RuleError {
    pub text: String,
    pub hidden: Option<String>,
}

pub struct RuleRequest {
    pub url: String,
    pub method: String,
    pub body: Value,
}

pub struct RuleNotice {
    pub message: String,
    pub kind: String,
}

pub struct RuleForm {
    pub name: RuleField,
    pub sender: RuleField,
    pub name_error: RuleError,
    pub sender_error: RuleError,
    pub effect: String,
    pub submit_disabled: bool,
    pub action_value: String,
    pub action_index: usize,
    pub options: Vec<String>,
    pub modal_closes: usize,
    pub requests: Vec<RuleRequest>,
    pending: VecDeque<usize>,
    saving: bool,
    pub notices: Vec<RuleNotice>,
    pub active: Option<String>,
}

impl RuleForm {
    pub fn boot() -> Self {
        let mut form = Self {
            name: RuleField {
                value: "QA".to_string(),
                validity: Vec::new(),
                reported: 0,
            },
            sender: RuleField {
                value: String::new(),
                validity: Vec::new(),
                reported: 0,
            },
            name_error: RuleError {
                text: String::new(),
                hidden: None,
            },
            sender_error: RuleError {
                text: String::new(),
                hidden: None,
            },
            effect: String::new(),
            submit_disabled: false,
            action_value: "archive".to_string(),
            action_index: 0,
            options: vec![
                "Archive".to_string(),
                "Star".to_string(),
                "Delete".to_string(),
            ],
            modal_closes: 0,
            requests: Vec::new(),
            pending: VecDeque::new(),
            saving: false,
            notices: Vec::new(),
            active: None,
        };
        form.refresh_effect();
        form
    }

    fn action_label(&self) -> String {
        if self.action_index < self.options.len() {
            let label = self.options[self.action_index].trim();
            if !label.is_empty() {
                return label.to_string();
            }
        }
        if self.action_value.is_empty() {
            "archive".to_string()
        } else {
            self.action_value.clone()
        }
    }

    fn refresh_effect(&mut self) {
        self.effect = format!(
            "Matching new mail will be handled as: {}.",
            self.action_label()
        );
    }

    pub fn choose_action(&mut self, index: usize, value: &str) {
        self.action_index = index;
        self.action_value = value.to_string();
        self.refresh_effect();
    }

    fn set_message(&mut self, field_id: &str, message: &str) {
        if field_id == NAME_ID {
            self.name.validity.push(message.to_string());
            self.name_error.text = message.to_string();
            self.name_error.hidden = if message.is_empty() {
                Some(String::new())
            } else {
                None
            };
        } else {
            self.sender.validity.push(message.to_string());
            self.sender_error.text = message.to_string();
            self.sender_error.hidden = if message.is_empty() {
                Some(String::new())
            } else {
                None
            };
        }
    }

    fn focus_field(&mut self, field_id: &str) {
        if field_id == NAME_ID {
            self.name.reported += 1;
            self.active = Some(NAME_ID.to_string());
        } else {
            self.sender.reported += 1;
            self.active = Some(SENDER_ID.to_string());
        }
    }

    fn notify(&mut self, message: &str, kind: &str) {
        self.notices.push(RuleNotice {
            message: message.to_string(),
            kind: kind.to_string(),
        });
    }

    fn reset_fields(&mut self) {
        self.name.value.clear();
        self.set_message(NAME_ID, "");
        self.sender.value.clear();
        self.set_message(SENDER_ID, "");
    }

    fn on_created(&mut self, body: &Value) {
        let name = match body.get("name").and_then(Value::as_str) {
            Some(value) => value,
            None => "Rule",
        };
        let message = format!("Rule “{name}” created");
        self.notify(&message, "success");
        self.modal_closes += 1;
        self.reset_fields();
        self.refresh_effect();
    }

    fn on_failed(&mut self, field: Option<&str>) {
        match field {
            Some("condition") => {
                self.set_message(SENDER_ID, SENDER_REASON);
                self.focus_field(SENDER_ID);
            }
            Some("name") => {
                self.set_message(NAME_ID, NAME_REASON);
                self.focus_field(NAME_ID);
            }
            _ => self.notify("Could not create the rule. Try again.", "error"),
        }
    }

    pub fn submit(&mut self) -> u32 {
        if self.saving {
            return 1;
        }
        let name_missing = self.name.value.trim().is_empty();
        let sender_missing = self.sender.value.trim().is_empty();
        self.set_message(NAME_ID, if name_missing { NAME_REASON } else { "" });
        self.set_message(SENDER_ID, if sender_missing { SENDER_REASON } else { "" });
        let first_invalid = if name_missing {
            Some(NAME_ID)
        } else if sender_missing {
            Some(SENDER_ID)
        } else {
            None
        };
        if let Some(field_id) = first_invalid {
            self.focus_field(field_id);
            return 1;
        }
        let mut chosen = self.action_value.clone();
        if !["archive", "star", "delete"].contains(&chosen.as_str()) {
            chosen = "archive".to_string();
        }
        let body = json!({
            "name": self.name.value.trim(),
            "condition": self.sender.value.trim(),
            "action": chosen,
        });
        self.saving = true;
        self.submit_disabled = true;
        self.requests.push(RuleRequest {
            url: "/api/email/rules".to_string(),
            method: "POST".to_string(),
            body,
        });
        let index = self.requests.len() - 1;
        self.pending.push_back(index);
        1
    }

    pub fn respond(&mut self, status: u16, payload: Value) {
        let index = match self.pending.pop_front() {
            Some(value) => value,
            None => {
                assert!(false, "a create request is in flight");
                return;
            }
        };
        let body = match self.requests.get(index) {
            Some(request) => request.body.clone(),
            None => {
                assert!(false, "request body is missing");
                return;
            }
        };
        let ok = (200..300).contains(&status);
        let succeeded = matches!(payload.get("success"), Some(Value::Bool(true)));
        if ok && succeeded {
            self.on_created(&body);
        } else {
            let field = payload.get("field").and_then(Value::as_str);
            self.on_failed(field);
        }
        self.saving = false;
        self.submit_disabled = false;
    }
}

#[test]
fn rule_form_static_contract() {
    let source = suite("mail/modules/03a_rule_form.js");
    require_text(
        &source,
        "var RULE_ACTIONS = [\"archive\", \"star\", \"delete\"];",
        "rule action whitelist",
    );
    require_text(&source, "function refreshEffect()", "effect explainer");
    require_text(&source, "mail-rule-sender-required", "sender reason key");
    require_text(&source, "mail-rule-name-required", "name reason key");
    require_text(&source, "mail-rule-effect", "effect key");
    require_text(&source, "/api/email/rules", "rules endpoint");
    require_text(&source, "if (saving) return false;", "double submit guard");
    require_text(&source, "name: name.value.trim()", "name is trimmed");
    require_text(&source, "condition: condition.value.trim()", "condition is trimmed");
    require_text(&source, "error.field === \"condition\"", "field refusal mapping");
    require_text(&source, "window.GBMailRuleForm", "public form API");
}

#[test]
fn empty_sender_sends_nothing_for_every_action() {
    for (index, action) in ["archive", "star", "delete"].iter().enumerate() {
        let mut app = RuleForm::boot();
        app.choose_action(index, action);
        app.sender.value.clear();
        assert_eq!(app.submit(), 1, "{action}: submit intercepted");
        assert_eq!(app.requests.len(), 0, "{action}: no request written");
        assert_eq!(
            app.sender.validity.last().map(String::as_str),
            Some(SENDER_REASON),
            "{action}: localized reason attached"
        );
        assert_eq!(app.sender.reported, 1, "{action}: field reports validity");
        assert_eq!(
            app.active.as_deref(),
            Some(SENDER_ID),
            "{action}: focus stays on sender"
        );
        assert_eq!(app.sender_error.text, SENDER_REASON, "{action}: reason visible");
        assert_eq!(app.sender_error.hidden, None, "{action}: reason not hidden");
        assert_eq!(app.notices.len(), 0, "{action}: no notice");
        assert_eq!(app.modal_closes, 0, "{action}: dialog stays open");
    }
}

#[test]
fn whitespace_sender_is_rejected() {
    let mut app = RuleForm::boot();
    app.sender.value = "   ".to_string();
    app.submit();
    assert_eq!(app.requests.len(), 0, "spaces do not count as sender");
    assert_eq!(app.active.as_deref(), Some(SENDER_ID), "focus stays on sender");
    assert_eq!(
        app.sender.validity.last().map(String::as_str),
        Some(SENDER_REASON),
        "trimmed value is checked"
    );
}

#[test]
fn valid_sender_is_trimmed_and_saved_once() {
    let mut app = RuleForm::boot();
    app.name.value = "  QA rule  ".to_string();
    app.sender.value = "  @newsletter.com  ".to_string();
    app.choose_action(2, "delete");
    assert_eq!(app.submit(), 1);
    assert_eq!(app.requests.len(), 1, "one write for one Create");
    assert_eq!(app.submit(), 1);
    assert_eq!(app.requests.len(), 1, "second Create while saving sends nothing");
    assert!(app.submit_disabled, "Create disabled while saving");
    let request = &app.requests[0];
    assert_eq!(request.url, "/api/email/rules", "write targets rules endpoint");
    assert_eq!(request.method, "POST", "write is POST");
    assert_eq!(
        request.body.get("name").and_then(Value::as_str),
        Some("QA rule"),
        "name trimmed"
    );
    assert_eq!(
        request.body.get("condition").and_then(Value::as_str),
        Some("@newsletter.com"),
        "sender trimmed"
    );
    assert_eq!(
        request.body.get("action").and_then(Value::as_str),
        Some("delete"),
        "chosen action travels"
    );
    app.respond(200, json!({ "success": true }));
    assert_eq!(app.modal_closes, 1, "dialog closes once stored");
    assert_eq!(app.requests.len(), 1, "still one write after reply");
    assert_eq!(app.name.value, "", "name cleared for next rule");
    assert_eq!(app.sender.value, "", "sender cleared for next rule");
    assert!(app.name_error.hidden.is_some(), "name reason cleared");
    assert!(app.sender_error.hidden.is_some(), "sender reason cleared");
    assert_eq!(app.notices.len(), 1, "created rule announced");
    assert_eq!(app.notices[0].kind, "success");
    assert!(
        app.notices[0].message.contains("QA rule"),
        "created rule notice names rule"
    );
    assert!(!app.submit_disabled, "Create usable again");
}

#[test]
fn server_refusal_points_back_at_sender_field() {
    let mut app = RuleForm::boot();
    app.sender.value = "@company.com".to_string();
    app.submit();
    app.respond(
        400,
        json!({
            "success": false,
            "field": "condition",
            "error": "Sender condition is required"
        }),
    );
    assert_eq!(app.modal_closes, 0, "dialog stays open");
    assert_eq!(app.sender.value, "@company.com", "typed sender kept");
    assert_eq!(
        app.sender.validity.last().map(String::as_str),
        Some(SENDER_REASON),
        "localized reason attached"
    );
    assert_eq!(app.sender_error.text, SENDER_REASON, "localized reason visible");
    assert_eq!(app.active.as_deref(), Some(SENDER_ID), "focus back to sender");
    assert_eq!(app.notices.len(), 0, "no success announced");
    assert!(!app.submit_disabled, "Create usable after refusal");
}

#[test]
fn server_failure_keeps_dialog_and_input() {
    let mut app = RuleForm::boot();
    app.name.value = "Keep me".to_string();
    app.sender.value = "boss@company.com".to_string();
    app.submit();
    app.respond(500, json!({ "success": false, "error": "Database error" }));
    assert_eq!(app.modal_closes, 0, "dialog stays open");
    assert_eq!(app.name.value, "Keep me", "name kept");
    assert_eq!(app.sender.value, "boss@company.com", "sender kept");
    assert_eq!(app.notices.len(), 1, "failure announced once");
    assert_eq!(app.notices[0].kind, "error");
    assert!(!app.submit_disabled, "Create usable again");
}

#[test]
fn empty_name_is_refused_before_sender() {
    let mut app = RuleForm::boot();
    app.name.value = "   ".to_string();
    app.sender.value = "@company.com".to_string();
    app.submit();
    assert_eq!(app.requests.len(), 0, "no request without name");
    assert_eq!(app.active.as_deref(), Some(NAME_ID), "focus to first missing field");
    assert_eq!(
        app.name.validity.last().map(String::as_str),
        Some(NAME_REASON),
        "name reason attached"
    );
    assert_eq!(app.name_error.text, NAME_REASON, "name reason visible");
}

#[test]
fn action_change_explains_effect_on_new_mail() {
    let mut app = RuleForm::boot();
    assert!(
        app.effect.contains("Archive"),
        "default action explained: {}",
        app.effect
    );
    assert!(app.effect.contains("new mail"), "explanation names affected mail");
    app.choose_action(1, "star");
    assert!(app.effect.contains("Star"), "chosen action explained: {}", app.effect);
    assert!(!app.effect.contains("Archive"), "previous action removed");
}
