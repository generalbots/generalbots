use super::support::{assert_regex, contains, order, suite};
use serde_json::{json, Value};
use std::collections::HashMap;

struct ApprovalVm {
    record_id: String,
    version_hash: String,
    record_status: String,
    list_status: String,
    decisions: usize,
    status_text: String,
    status_class: String,
    role: String,
    aria_live: String,
    drafts: HashMap<String, String>,
    action_disabled: HashMap<String, bool>,
    action_busy: HashMap<String, String>,
    in_flight: bool,
    calls: Vec<(String, String, Value)>,
    trail: String,
}

impl ApprovalVm {
    fn new() -> Self {
        let mut action_disabled = HashMap::new();
        action_disabled.insert("approve".into(), false);
        action_disabled.insert("sign".into(), false);
        Self {
            record_id: "appr-1".into(),
            version_hash: "abc123hash".into(),
            record_status: "in_review".into(),
            list_status: "in_review".into(),
            decisions: 0,
            status_text: String::new(),
            status_class: "gb-appr-status".into(),
            role: "status".into(),
            aria_live: "polite".into(),
            drafts: HashMap::new(),
            action_disabled,
            action_busy: HashMap::new(),
            in_flight: false,
            calls: Vec::new(),
            trail: "No decisions recorded yet".into(),
        }
    }

    fn set_value(&mut self, id: &str, value: &str) {
        self.drafts.insert(id.to_string(), value.to_string());
    }

    fn value(&self, id: &str) -> String {
        self.drafts.get(id).cloned().unwrap_or_default()
    }

    fn click_decision(&mut self, kind: &str) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        self.action_disabled.insert(kind.to_string(), true);
        self.action_busy.insert(kind.to_string(), "true".into());
        let input = if kind == "sign" {
            json!({"actor": self.value("apprActor"), "comment": self.value("apprComment")})
        } else {
            json!({
                "actor": self.value("apprActor"),
                "decision": kind,
                "reason": self.value("apprReason"),
                "comment": self.value("apprComment"),
                "version_hash": self.version_hash,
            })
        };
        let api_kind = if kind == "sign" { "sign" } else { "decide" };
        self.calls
            .push((api_kind.to_string(), self.record_id.clone(), input));
    }

    fn fail_decision(&mut self, status: u16, message: &str) {
        let snapshot = self.drafts.clone();
        self.in_flight = false;
        for disabled in self.action_disabled.values_mut() {
            *disabled = false;
        }
        self.action_busy.clear();
        self.drafts = snapshot;
        let denied = status == 401 || status == 403;
        self.status_text = if denied {
            format!("Not authorized: {message}. The approval is still pending — nothing was changed.")
        } else {
            format!("Decision failed: {message}")
        };
        self.status_class = if denied || status >= 400 {
            "gb-appr-status gb-appr-error".into()
        } else {
            "gb-appr-status".into()
        };
    }
}

#[test]
fn approvals_denied_and_transient_reimplemented() {
    let events = suite("approvals/modules/04_events.js");
    let api = suite("approvals/modules/02_api.js");
    let state = suite("approvals/modules/01_state.js");
    contains(&state, "Not authorized: {error}. The approval is still pending — nothing was changed.", "denied copy");
    contains(&state, "gb-appr-status\" + (isError ? \" gb-appr-error\" : \"\")", "error class");
    contains(&events, "function snapshotDraft()", "draft snapshot");
    contains(&events, "function restoreDraft(draft)", "draft restore");
    contains(&events, "var denied = err && (err.status === 401 || err.status === 403)", "denied detection");
    contains(&events, "A.format(\"approvals-status-denied\", { error: err.message })", "denied status format");
    contains(&events, "if (!lock(button)) return Promise.resolve(null)", "decision lock");
    contains(&events, "button.setAttribute(\"aria-busy\", \"true\")", "busy announcement");
    contains(&events, "version_hash: observed || value(\"apprHash\")", "decision sends version hash");
    contains(&events, "return api.sign(record.id, { actor: value(\"apprActor\"), comment: value(\"apprComment\") })", "sign payload");
    contains(&events, "A.setStatus(template, true)", "decision feedback is painted as error");
    contains(&api, "failure.status = response.status", "api error carries status");
    contains(&api, "function decide(id, input) { return request(\"/api/approvals/\" + id + \"/decide\", \"POST\", input); }", "decide route");
    contains(&api, "function sign(id, input) { return request(\"/api/approvals/\" + id + \"/sign\", \"POST\", input); }", "sign route");
    assert_regex(&state, r"gb-appr-error", "state error class marker");
    order(&api, "function request(", "function decide(", "api request helper precedes decide");

    let mut approve = ApprovalVm::new();
    approve.set_value("apprActor", "reviewer@example.com");
    approve.set_value("apprReason", "Needs legal sign-off");
    approve.set_value("apprComment", "Please re-check clause 4.");
    approve.click_decision("approve");
    assert_eq!(approve.calls.len(), 1, "one decision request is sent");
    assert_eq!(approve.action_disabled.get("approve"), Some(&true));
    assert_eq!(approve.action_busy.get("approve").map(String::as_str), Some("true"));
    approve.click_decision("approve");
    assert_eq!(approve.calls.len(), 1, "second click while pending sends no second decision");
    approve.fail_decision(403, "Forbidden");
    assert_eq!(approve.record_status, "in_review", "record stays pending");
    assert_eq!(approve.list_status, "in_review", "list entry stays pending");
    assert_eq!(approve.decisions, 0, "no signed decision recorded");
    assert!(approve.status_text.contains(
        "Not authorized: Forbidden. The approval is still pending — nothing was changed."
    ));
    assert!(approve.status_class.contains("gb-appr-error"));
    assert_eq!(approve.role, "status");
    assert_eq!(approve.aria_live, "polite");
    assert_eq!(approve.value("apprReason"), "Needs legal sign-off");
    assert_eq!(approve.value("apprComment"), "Please re-check clause 4.");
    assert_eq!(approve.action_disabled.get("approve"), Some(&false));
    assert_eq!(approve.action_disabled.get("sign"), Some(&false));
    assert!(approve.trail.contains("No decisions recorded yet"));
    assert_eq!(approve.calls[0].0, "decide");
    assert_eq!(approve.calls[0].1, "appr-1");
    assert_eq!(approve.calls[0].2["decision"], json!("approve"));
    assert_eq!(approve.calls[0].2["reason"], json!("Needs legal sign-off"));
    assert_eq!(approve.calls[0].2["comment"], json!("Please re-check clause 4."));
    assert_eq!(approve.calls[0].2["version_hash"], json!("abc123hash"));

    let mut sign = ApprovalVm::new();
    sign.set_value("apprActor", "signer@example.com");
    sign.set_value("apprReason", "Reviewed with counsel");
    sign.set_value("apprComment", "Signed copy requested.");
    sign.click_decision("sign");
    assert_eq!(sign.calls.len(), 1);
    sign.click_decision("sign");
    assert_eq!(sign.calls.len(), 1);
    sign.fail_decision(403, "Forbidden");
    assert_eq!(sign.record_status, "in_review");
    assert_eq!(sign.decisions, 0);
    assert!(sign.status_text.contains("Not authorized: Forbidden"));
    assert!(sign.status_class.contains("gb-appr-error"));
    assert_eq!(sign.value("apprReason"), "Reviewed with counsel");
    assert_eq!(sign.value("apprComment"), "Signed copy requested.");
    assert_eq!(sign.action_disabled.get("sign"), Some(&false));
    assert_eq!(sign.action_disabled.get("approve"), Some(&false));
    assert_eq!(sign.calls[0].0, "sign");
    assert_eq!(sign.calls[0].2["actor"], json!("signer@example.com"));
    assert_eq!(sign.calls[0].2["comment"], json!("Signed copy requested."));

    let mut transient = ApprovalVm::new();
    transient.set_value("apprReason", "Escalation note");
    transient.click_decision("approve");
    transient.fail_decision(500, "boom");
    assert_eq!(transient.record_status, "in_review");
    assert_eq!(transient.status_text, "Decision failed: boom");
    assert!(!transient.status_text.contains("Not authorized"));
    assert_eq!(transient.value("apprReason"), "Escalation note");
}
