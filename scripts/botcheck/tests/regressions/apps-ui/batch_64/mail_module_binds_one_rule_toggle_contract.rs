use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};

const RULE_ONE: &str = "11111111-1111-4111-8111-111111111111";
const RULE_TWO: &str = "22222222-2222-4222-8222-222222222222";

#[derive(Clone, Debug)]
struct Rule {
    id: String,
    checked: bool,
    rule_active: String,
    disabled: bool,
    pending: bool,
    status_text: String,
    status_kind: String,
    has_status_line: bool,
}

#[derive(Clone, Debug)]
struct Request {
    url: String,
    method: String,
    body: Value,
}

#[derive(Clone, Debug)]
struct Notice {
    message: String,
    kind: String,
}

#[derive(Clone, Debug)]
enum Reply {
    Payload { ok: bool, is_active: Option<bool> },
}

#[derive(Clone, Debug)]
struct PendingWrite {
    index: usize,
    confirmed: bool,
    had_focus: bool,
}

struct MailRulesModel {
    rules: Vec<Rule>,
    requests: Vec<Request>,
    notices: Vec<Notice>,
    active_element: Option<usize>,
    pending_writes: Vec<PendingWrite>,
}

impl MailRulesModel {
    fn boot() -> Self {
        Self {
            rules: vec![
                Rule {
                    id: RULE_ONE.to_string(),
                    checked: true,
                    rule_active: "1".to_string(),
                    disabled: false,
                    pending: false,
                    status_text: String::new(),
                    status_kind: String::new(),
                    has_status_line: true,
                },
                Rule {
                    id: RULE_TWO.to_string(),
                    checked: true,
                    rule_active: "1".to_string(),
                    disabled: false,
                    pending: false,
                    status_text: String::new(),
                    status_kind: String::new(),
                    has_status_line: true,
                },
            ],
            requests: Vec::new(),
            notices: Vec::new(),
            active_element: None,
            pending_writes: Vec::new(),
        }
    }

    fn focus(&mut self, index: usize) {
        self.active_element = Some(index);
    }

    fn fire_change(&mut self, index: usize) {
        let rule = match self.rules.get(index) {
            Some(rule) => rule,
            None => return,
        };
        if rule.disabled || rule.pending {
            return;
        }
        let requested = rule.checked;
        let confirmed = match rule.rule_active.as_str() {
            "1" => true,
            "0" => false,
            _ => !requested,
        };
        let had_focus = self.active_element == Some(index);
        let rule_id = rule.id.clone();
        if let Some(rule) = self.rules.get_mut(index) {
            rule.pending = true;
            rule.disabled = true;
            rule.status_text = "Updating…".to_string();
            rule.status_kind.clear();
        }
        self.requests.push(Request {
            url: format!("/api/email/rules/{rule_id}/enabled"),
            method: "POST".to_string(),
            body: json!({ "is_active": requested }),
        });
        self.pending_writes.push(PendingWrite {
            index,
            confirmed,
            had_focus,
        });
    }

    fn resolve_next(&mut self, reply: Reply) {
        let pending_write = match self.pending_writes.first().cloned() {
            Some(item) => item,
            None => {
                assert!(false, "an update is in flight");
                return;
            }
        };
        self.pending_writes.remove(0);
        let index = pending_write.index;
        match reply {
            Reply::Payload { ok, is_active } => {
                if ok && is_active.is_some() {
                    let saved = is_active == Some(true);
                    let message = if saved { "Rule enabled" } else { "Rule disabled" };
                    if let Some(rule) = self.rules.get_mut(index) {
                        rule.checked = saved;
                        rule.rule_active = if saved { "1" } else { "0" }.to_string();
                        rule.status_text.clear();
                        rule.status_kind.clear();
                    }
                    self.notices.push(Notice {
                        message: message.to_string(),
                        kind: "success".to_string(),
                    });
                } else {
                    self.reject(index, pending_write.confirmed);
                }
            }
        }
        if let Some(rule) = self.rules.get_mut(index) {
            rule.pending = false;
            rule.disabled = false;
        }
        if pending_write.had_focus {
            self.active_element = Some(index);
        }
    }

    fn reject(&mut self, index: usize, confirmed: bool) {
        let message = "Could not update the rule. Try again.".to_string();
        if let Some(rule) = self.rules.get_mut(index) {
            rule.checked = confirmed;
            rule.rule_active = if confirmed { "1" } else { "0" }.to_string();
            rule.status_text = message.clone();
            rule.status_kind = "error".to_string();
            rule.has_status_line = true;
        }
        self.notices.push(Notice {
            message,
            kind: "error".to_string(),
        });
    }
}

fn source_contracts() {
    let source = suite("mail/modules/03_bulk_actions.js");
    require_text(&source, "function changeRuleEnabled(box)", "rule toggle handler");
    require_text(&source, "dataset.rulePending", "in-flight guard");
    require_text(&source, "box.disabled = true", "disable while writing");
    require_text(
        &source,
        "\"/api/email/rules/\" + encodeURIComponent(ruleId) + \"/enabled\"",
        "rule endpoint",
    );
    require_text(&source, "body: JSON.stringify({ is_active: !!enabled })", "enabled payload");
    require_text(&source, "box.dataset.ruleActive", "confirmed state remembered");
    require_text(&source, "\"mail-rule-update-failed\"", "failure message key");
    require_text(
        &source,
        "\"Could not update the rule. Try again.\"",
        "failure fallback",
    );
    require_text(&source, "line.className = \"rule-status\"", "visible reason line");
    require_match(
        &source,
        r#"document\.body\.addEventListener\("change", handleRuleToggleChange\)"#,
        "body change listener is bound",
    );
    require_text(
        &source,
        "window.GBMailRules = { change: changeRuleEnabled }",
        "exported handler",
    );
}

#[test]
fn mail_module_binds_one_rule_toggle_contract() {
    source_contracts();
}

#[test]
fn on_to_off_writes_once_for_clicked_rule() {
    let mut app = MailRulesModel::boot();
    let second = 1usize;
    app.rules[second].checked = false;
    app.focus(second);
    app.fire_change(second);
    assert_eq!(app.requests.len(), 1, "one write for one flip");
    assert_eq!(
        app.requests[0].url,
        format!("/api/email/rules/{RULE_TWO}/enabled")
    );
    assert_eq!(app.requests[0].method, "POST");
    assert_eq!(app.requests[0].body["is_active"], json!(false));
    assert!(app.rules[second].disabled, "switch disabled while writing");
    assert!(
        app.rules[0].checked && !app.rules[0].disabled,
        "neighbour untouched"
    );
    app.fire_change(second);
    assert_eq!(app.requests.len(), 1, "second event during write sends nothing");
    app.resolve_next(Reply::Payload {
        ok: true,
        is_active: Some(false),
    });
    assert!(!app.rules[second].checked, "row keeps acknowledged off state");
    assert_eq!(app.rules[second].rule_active, "0");
    assert!(!app.rules[second].disabled, "switch usable again");
    assert_eq!(app.active_element, Some(second), "focus returns to switch");
    assert_eq!(app.notices.len(), 1);
    assert_eq!(app.notices[0].message, "Rule disabled");
    assert_eq!(app.notices[0].kind, "success");
}

#[test]
fn off_to_on_writes_enabled_flag() {
    let mut app = MailRulesModel::boot();
    let first = 0usize;
    app.rules[first].checked = false;
    app.rules[first].rule_active = "0".to_string();
    app.rules[first].disabled = false;
    app.rules[first].checked = true;
    app.fire_change(first);
    assert_eq!(app.requests.len(), 1);
    assert_eq!(
        app.requests[0].url,
        format!("/api/email/rules/{RULE_ONE}/enabled")
    );
    assert_eq!(app.requests[0].body["is_active"], json!(true));
    app.resolve_next(Reply::Payload {
        ok: true,
        is_active: Some(true),
    });
    assert!(app.rules[first].checked);
    assert_eq!(app.rules[first].rule_active, "1");
    assert_eq!(app.notices.len(), 1);
    assert_eq!(app.notices[0].message, "Rule enabled");
}

#[test]
fn failed_update_restores_confirmed_value_with_reason() {
    let mut app = MailRulesModel::boot();
    let first = 0usize;
    app.rules[first].checked = false;
    app.fire_change(first);
    assert_eq!(app.requests.len(), 1);
    app.resolve_next(Reply::Payload {
        ok: false,
        is_active: Some(false),
    });
    assert!(app.rules[first].checked, "checkbox rolls back to confirmed on");
    assert_eq!(app.rules[first].rule_active, "1");
    assert!(!app.rules[first].disabled, "switch usable after failure");
    assert!(app.rules[first].has_status_line);
    assert_eq!(
        app.rules[first].status_text,
        "Could not update the rule. Try again."
    );
    assert_eq!(app.rules[first].status_kind, "error");
    assert_eq!(app.notices.len(), 1);
    assert_eq!(app.notices[0].kind, "error");
    assert_eq!(
        app.notices[0].message,
        "Could not update the rule. Try again."
    );
}
