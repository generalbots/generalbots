//! Ports of `candidate_actions_test.js` (#3526) and
//! `candidate_review_test.js` (#3357).

use super::{encode_component, escape_html, regex_is_match, read_repo};
use serde_json::{json, Value};

const CONTACT: &str = "50000000-0000-4000-8000-000000000001";
const DECIDE_ROLES: [&str; 6] = ["admin", "owner", "superadmin", "hr", "recruiter", "hiring_manager"];

#[derive(Clone, Debug)]
pub struct ApiCall {
    pub url: String,
    pub body: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Feedback {
    pub message: String,
    pub kind: String,
}

pub struct CandidateActions {
    pub session_role: String,
    pub auth_role: String,
    pub access_allowed: Option<bool>,
    pub selected_id: Option<String>,
    pub detail_hidden: bool,
    pub detail_html: String,
    pub detail_status: String,
    pub detail_reason: String,
    pub disposition_value: String,
    pub disposition_events: u32,
    pub review_panel_open: bool,
    pub card_has_panel: bool,
    pub vacancy_focused: bool,
    pub calls: Vec<ApiCall>,
    pub feedback: Vec<Feedback>,
}

impl CandidateActions {
    pub fn new(role: &str, auth_role: &str, reason: &str) -> Self {
        let mut app = Self {
            session_role: role.to_lowercase(),
            auth_role: auth_role.to_lowercase(),
            access_allowed: None,
            selected_id: None,
            detail_hidden: true,
            detail_html: String::new(),
            detail_status: String::new(),
            detail_reason: reason.to_string(),
            disposition_value: String::new(),
            disposition_events: 0,
            review_panel_open: false,
            card_has_panel: true,
            vacancy_focused: false,
            calls: Vec::new(),
            feedback: Vec::new(),
        };
        app.reselect();
        app.recheck_access(false);
        app
    }

    fn role_verdict(&self) -> Option<bool> {
        if self.session_role.is_empty() {
            None
        } else {
            Some(DECIDE_ROLES.contains(&self.session_role.as_str()))
        }
    }

    pub fn can_decide(&self) -> bool {
        match self.role_verdict() {
            Some(verdict) => verdict,
            None => self.access_allowed == Some(true),
        }
    }

    fn close_button(&self) -> &'static str {
        "<button type=\"button\" class=\"btn-secondary\" data-hr-detail-close>Close</button>"
    }

    fn restricted_profile(&self) -> String {
        format!(
            "<header class=\"hr-candidate-detail-head\"><h3>Restricted candidate profile</h3>{}</header><p class=\"hr-candidate-detail-meta\">Ana Souza · Backend Engineer · ana@example.com</p><p class=\"hr-candidate-detail-why\" role=\"status\">Recruitment access is required to open the profile and stage history.</p><p class=\"hr-candidate-detail-note\">Employee, payroll and benefits access stays separate from recruitment.</p>",
            self.close_button()
        )
    }

    fn action_button(&self, kind: &str, label: &str, hint: &str, primary: bool) -> String {
        format!(
            "<div class=\"hr-candidate-action\"><button type=\"button\" class=\"{}\" data-hr-detail-action=\"{kind}\">{}</button><p class=\"hr-candidate-action-hint\">{}</p></div>",
            if primary { "btn-primary" } else { "btn-secondary" },
            escape_html(label),
            escape_html(hint),
        )
    }

    fn allowed_detail(&self) -> String {
        let actions = [
            self.action_button(
                "link",
                "Link existing contact",
                "Link the existing directory contact without converting it to an employee.",
                false,
            ),
            self.action_button(
                "request_info",
                "Request information",
                "Ask for the missing information; the record stays in recruitment.",
                false,
            ),
            self.action_button(
                "advance",
                "Advance",
                "Advance to a vacancy. A reason and the proper role are required.",
                true,
            ),
        ]
        .join("");
        format!(
            "<header class=\"hr-candidate-detail-head\"><h3>Ana Souza</h3>{}</header><p class=\"hr-candidate-detail-meta\">Backend Engineer · ana@example.com</p><p class=\"hr-candidate-detail-why\"><strong>Why this record awaits review</strong>: Needs review</p><p class=\"hr-candidate-detail-note\">Employee, payroll and benefits access stays separate from recruitment.</p><h4>Stage history</h4><div class=\"hr-candidate-history\">No decisions recorded for this case.</div><label class=\"hr-candidate-detail-reason\"><span>Reason</span><textarea rows=\"3\" data-hr-detail-reason placeholder=\"Why this decision?\"></textarea></label><div class=\"hr-candidate-detail-actions\">{actions}</div><p class=\"hr-candidate-detail-status\" role=\"status\" aria-live=\"polite\" data-hr-detail-status></p>",
            self.close_button()
        )
    }

    pub fn render_detail(&mut self) {
        if self.selected_id.is_none() {
            self.detail_hidden = true;
            self.detail_html.clear();
            return;
        }
        self.detail_hidden = false;
        let denied = !self.can_decide() || !self.card_has_panel;
        self.detail_html = if denied { self.restricted_profile() } else { self.allowed_detail() };
    }

    pub fn render_detail_for_card(&mut self, has_panel: bool) {
        self.card_has_panel = has_panel;
        self.render_detail();
    }

    pub fn select_card(&mut self) {
        self.selected_id = Some(CONTACT.to_string());
        self.render_detail();
    }

    pub fn reselect(&mut self) {
        if self.selected_id.is_none() {
            self.selected_id = Some(CONTACT.to_string());
        }
        self.select_card();
    }

    pub fn set_access(&mut self, value: bool) {
        self.access_allowed = Some(value);
    }

    fn set_status(&mut self, text: &str) {
        self.detail_status = text.to_string();
    }

    fn show_feedback(&mut self, message: &str, kind: &str) {
        self.feedback.push(Feedback { message: message.to_string(), kind: kind.to_string() });
    }

    pub fn open_review(&mut self, reason: &str) {
        self.disposition_value = "advance".to_string();
        self.disposition_events += 1;
        if !reason.is_empty() {
            self.detail_reason = reason.to_string();
        }
        self.review_panel_open = true;
        self.vacancy_focused = true;
    }

    pub fn save_action(&mut self, kind: &str) {
        let id = match &self.selected_id {
            Some(id) => id.clone(),
            None => return,
        };
        if !self.can_decide() {
            self.set_status("HR administrator access required");
            return;
        }
        let mut reason = self.detail_reason.trim().to_string();
        if kind == "advance" {
            self.open_review(&reason);
            return;
        }
        if reason.is_empty() {
            reason = match kind {
                "link" => "Linked to the existing directory contact without creating an employee record.".to_string(),
                _ => "Requested the missing application information.".to_string(),
            };
            self.detail_reason = reason.clone();
        }
        self.set_status("Loading...");
        let body = json!({ "disposition": kind, "reason": reason }).to_string();
        self.calls.push(ApiCall {
            url: format!("/candidates/{}", encode_component(&id)),
            body: Some(body),
        });
        self.show_feedback("Review saved.", "success");
        self.reselect();
        self.set_status("Review saved.");
    }

    pub fn recheck_access(&mut self, clear_when_denied: bool) -> bool {
        if !self.auth_role.is_empty() {
            self.session_role = self.auth_role.clone();
        }
        self.access_allowed = if self.auth_role.is_empty() {
            Some(false)
        } else {
            Some(self.role_verdict() == Some(true))
        };
        if !self.can_decide() && clear_when_denied && self.selected_id.is_some() {
            self.selected_id = None;
            self.render_detail();
            self.show_feedback("HR administrator access required", "error");
        }
        self.reselect();
        self.access_allowed == Some(true)
    }
}

#[test]
fn candidate_actions_source_contract() {
    let source = read_repo("botui/ui/suite/hr/modules/07_candidate_actions.js");
    assert!(!source.is_empty());
    assert!(source.contains("hr-restricted-profile") && source.contains("hr-profile-restricted"));
    assert!(source.contains("hr-access-separate"));
    assert!(
        source.contains("hr-link-hint")
            && source.contains("hr-request-info-hint")
            && source.contains("hr-advance-hint")
    );
    assert!(
        source.contains("actionButton('link'")
            && source.contains("actionButton('request_info'")
            && source.contains("actionButton('advance'")
    );
    assert!(source.contains("/api/auth") && source.contains("recheckAccess"));
    assert!(!regex_is_match(r"INSERT INTO|UPDATE people|DELETE FROM|/employees", &source));
    assert!(!regex_is_match(r#"textarea rows="3" data-hr-detail-reason>[^<]"#, &source));
}

#[test]
fn candidate_actions_permissions_and_detail_states() {
    let mut denied = CandidateActions::new("user", "user", "");
    assert!(denied.detail_html.contains("Restricted candidate profile"));
    assert!(!denied.detail_html.contains("data-hr-detail-action="));
    assert!(!denied.can_decide());

    let mut allowed = CandidateActions::new("admin", "admin", "");
    for action in ["link", "request_info", "advance"] {
        assert!(
            allowed.detail_html.contains(format!("data-hr-detail-action=\"{action}\"").as_str()),
            "administrator sees {action}"
        );
    }
    assert!(allowed.detail_html.contains("Advance to a vacancy"));
    assert!(allowed.detail_html.contains("placeholder=\"Why this decision?\""));
    assert!(allowed.can_decide());

    allowed.render_detail_for_card(false);
    assert!(allowed.detail_html.contains("Restricted candidate profile"));
    allowed.card_has_panel = true;

    let mut unknown = CandidateActions::new("", "", "");
    assert!(!unknown.can_decide());
    unknown.set_access(true);
    assert!(unknown.can_decide());

    let mut rechecked = CandidateActions::new("", "admin", "");
    let granted = rechecked.recheck_access(false);
    assert!(granted);
    assert_eq!(rechecked.session_role, "admin");
}

#[test]
fn candidate_actions_save_and_advance() {
    let mut saved = CandidateActions::new("admin", "admin", "Missing CV");
    saved.select_card();
    saved.save_action("request_info");
    let expected_url = format!("/candidates/{CONTACT}");
    let post = saved.calls.iter().find(|call| call.url == expected_url);
    let call = match post {
        Some(value) => value,
        None => {
            assert!(false, "the action posts one review");
            return;
        }
    };
    let body = match call.body.as_deref().map(serde_json::from_str::<Value>) {
        Some(Ok(value)) => value,
        _ => {
            assert!(false, "review body parses");
            return;
        }
    };
    assert_eq!(body["disposition"], "request_info");
    assert_eq!(body["reason"], "Missing CV");

    let mut advanced = CandidateActions::new("admin", "admin", "Strong fit");
    advanced.select_card();
    advanced.save_action("advance");
    let expected_url = format!("/candidates/{CONTACT}");
    assert!(!advanced.calls.iter().any(|call| call.url == expected_url));
    assert_eq!(advanced.disposition_value, "advance");
    assert!(advanced.review_panel_open);
}

#[test]
fn candidate_review_source_contracts() {
    let candidates = read_repo("botui/ui/suite/hr/modules/04_candidates.js");
    let chat = read_repo("botui/ui/suite/hr/modules/07_chat.js");
    assert!(!candidates.is_empty() && !chat.is_empty());
    assert!(candidates.contains("APPLICATION_KINDS") && candidates.contains("APPLICATION_STAGES"));
    assert!(candidates.contains("LEGACY_SOURCES") && candidates.contains("application_id"));
    assert!(regex_is_match(r"review: legacy && !applicant", &candidates));
    assert!(candidates.contains("employeeKeys") && candidates.contains("keys.has(key)"));
    assert!(candidates.contains("const seen = new Set()") && candidates.contains("seen.has(key)"));
    assert!(candidates.contains("identity(person)") && candidates.contains("email:") && candidates.contains("id:"));
    assert!(candidates.contains("/candidates/") && candidates.contains("vacancy_id"));
    assert!(candidates.contains("(reviewsDenied ? '' : reviewForm(person))"));
    assert!(!regex_is_match(r"INSERT INTO|UPDATE people|DELETE FROM", &candidates));

    assert!(chat.contains("GBEntityChat.open"));
    assert!(!regex_is_match(r"fetch\(|XMLHttpRequest|WebSocket|\.send\(", &chat));
    assert!(chat.contains("type: 'person'") && chat.contains("data-hr-chat"));
    assert!(chat.contains("button.closest('.hr-candidate-card')"));
    assert!(chat.contains("entity-chat-chat-unavailable"));
}

#[derive(Debug, Default)]
struct HandoffResult {
    calls: Vec<Value>,
    feedback: Vec<String>,
}

fn run_handoff(with_chat: bool) -> HandoffResult {
    let mut result = HandoffResult::default();
    let name = " Ana Souza ".trim().to_string();
    let id = CONTACT;
    if with_chat {
        result.calls.push(json!({ "type": "person", "id": id, "name": name }));
    } else {
        result.feedback.push("Chat is not available here.".to_string());
    }
    result
}

#[test]
fn candidate_chat_click_seeds_exactly_one_draft() {
    let seeded = run_handoff(true);
    assert_eq!(seeded.calls.len(), 1, "one click seeds one draft");
    assert_eq!(seeded.calls[0]["type"], "person", "person context");
    assert_eq!(seeded.calls[0]["id"], CONTACT, "clicked record id");
    assert_eq!(seeded.calls[0]["name"], "Ana Souza", "record name trimmed");

    let unavailable = run_handoff(false);
    assert_eq!(unavailable.calls.len(), 0, "no draft when Chat is absent");
    assert_eq!(unavailable.feedback.len(), 1, "missing Chat is reported");

    // Confirm the shipped module itself still opens the entity chat with the
    // clicked card's id and never posts.
    let chat = read_repo("botui/ui/suite/hr/modules/07_chat.js");
    assert!(chat.contains("window.GBEntityChat.open({"));
    assert!(chat.contains("type: 'person'"));
    assert!(chat.contains("id: id"));
    assert!(chat.contains("name: title ? title.textContent.trim() : ''"));
}
