use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};

pub const INVALID_DATE: &str = "Enter a valid start and end date.";
pub const END_BEFORE_START: &str = "Choose an end date after the start date.";
pub const BODY_REQUIRED: &str = "Write the reply people will receive.";
pub const SAVING: &str = "Saving…";
pub const SAVED: &str = "Automatic reply settings saved.";
pub const SAVE_FAILED: &str = "Could not save the automatic reply. Try again.";

#[derive(Clone, Debug)]
pub struct AutoResponse {
    pub ok: bool,
    pub status: u16,
    pub payload: Value,
}

pub fn accepted() -> AutoResponse {
    AutoResponse {
        ok: true,
        status: 200,
        payload: json!({
            "success": true,
            "persisted": true,
            "responder": {
                "enabled": true,
                "subject": "Away",
                "body": "I am away until Monday.",
                "start_date": null,
                "end_date": null,
                "internal_only": false
            }
        }),
    }
}

pub fn rejected(status: u16) -> AutoResponse {
    AutoResponse {
        ok: false,
        status,
        payload: json!({ "success": false, "persisted": false }),
    }
}

pub fn unconfirmed() -> AutoResponse {
    AutoResponse {
        ok: true,
        status: 200,
        payload: json!({ "success": true }),
    }
}

#[derive(Clone, Debug)]
pub struct ErrorNode {
    pub text: String,
    pub hidden: bool,
}

impl ErrorNode {
    pub fn id_for(field_id: &str) -> String {
        format!("{field_id}-error")
    }
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub message: String,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct AutoRequest {
    pub url: String,
    pub method: String,
    pub entries: BTreeMap<String, String>,
    pub token: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveStart {
    Resolved(bool),
    Pending(usize),
}

pub struct AutoForm {
    pub enabled: bool,
    pub start: String,
    pub end: String,
    pub subject: String,
    pub body: String,
    pub internal_only: bool,
    pub attrs: BTreeMap<String, String>,
    pub errors: BTreeMap<String, ErrorNode>,
    pub focus: Option<String>,
    pub listeners_submit: usize,
    pub status_text: String,
    pub status_error: bool,
    pub status_role: String,
    pub status_aria_live: String,
    pub status_hidden: bool,
    pub status_exists: bool,
    pub notices: Vec<Notice>,
    pub requests: Vec<AutoRequest>,
    pub pending: VecDeque<usize>,
    pub seq: u64,
    pub closes: usize,
}

fn valid_iso_local(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.len() != 16 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        let valid = match index {
            4 | 7 => *byte == b'-',
            10 => *byte == b'T',
            13 => *byte == b':',
            _ => byte.is_ascii_digit(),
        };
        if !valid {
            return false;
        }
    }
    true
}

impl AutoForm {
    pub fn new(enabled: bool, start: &str, end: &str, subject: &str, body: &str) -> Self {
        Self {
            enabled,
            start: start.to_string(),
            end: end.to_string(),
            subject: subject.to_string(),
            body: body.to_string(),
            internal_only: false,
            attrs: BTreeMap::new(),
            errors: BTreeMap::new(),
            focus: None,
            listeners_submit: 0,
            status_text: String::new(),
            status_error: false,
            status_role: String::new(),
            status_aria_live: String::new(),
            status_hidden: false,
            status_exists: false,
            notices: Vec::new(),
            requests: Vec::new(),
            pending: VecDeque::new(),
            seq: 0,
            closes: 0,
        }
    }

    pub fn get_attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }

    fn set_attr(&mut self, name: &str, value: &str) {
        self.attrs.insert(name.to_string(), value.to_string());
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.remove(name);
    }

    pub fn bind(&mut self) {
        if self.get_attr("data-autoresponder-validation") == Some("1") {
            return;
        }
        self.set_attr("data-autoresponder-validation", "1");
        self.listeners_submit += 1;
    }

    fn clear(&mut self, field_id: &str) {
        if let Some(node) = self.errors.get_mut(field_id) {
            node.text.clear();
            node.hidden = true;
        }
        self.attrs.remove(&format!("{field_id}:aria-invalid"));
    }

    pub fn field_invalid(&self, field_id: &str) -> Option<&str> {
        self.attrs
            .get(&format!("{field_id}:aria-invalid"))
            .map(String::as_str)
    }

    pub fn field_describedby(&self, field_id: &str) -> Option<&str> {
        self.attrs
            .get(&format!("{field_id}:aria-describedby"))
            .map(String::as_str)
    }

    fn set_invalid(&mut self, field_id: &str, value: &str) {
        self.attrs
            .insert(format!("{field_id}:aria-invalid"), value.to_string());
    }

    fn reject(&mut self, field_id: &str, message: &str) -> bool {
        let node_id = ErrorNode::id_for(field_id);
        self.errors.insert(
            field_id.to_string(),
            ErrorNode {
                text: message.to_string(),
                hidden: false,
            },
        );
        self.attrs
            .insert(format!("{field_id}:aria-describedby"), node_id);
        self.set_invalid(field_id, "true");
        self.focus = Some(field_id.to_string());
        false
    }

    pub fn validate(&mut self) -> bool {
        self.clear("autoresponder-start");
        self.clear("autoresponder-end");
        self.clear("autoresponder-body");
        if !self.enabled {
            return true;
        }
        let start_raw = self.start.trim().to_string();
        let end_raw = self.end.trim().to_string();
        let start_at = if start_raw.is_empty() {
            None
        } else if valid_iso_local(&start_raw) {
            Some(start_raw.clone())
        } else {
            None
        };
        let end_at = if end_raw.is_empty() {
            None
        } else if valid_iso_local(&end_raw) {
            Some(end_raw.clone())
        } else {
            None
        };
        if (!start_raw.is_empty() && start_at.is_none()) || (start_raw.is_empty() && !end_raw.is_empty()) {
            return self.reject("autoresponder-start", INVALID_DATE);
        }
        if (!end_raw.is_empty() && end_at.is_none()) || (!start_raw.is_empty() && end_raw.is_empty()) {
            return self.reject("autoresponder-end", INVALID_DATE);
        }
        if let (Some(start_value), Some(end_value)) = (start_at.as_deref(), end_at.as_deref()) {
            if end_value <= start_value {
                return self.reject("autoresponder-end", END_BEFORE_START);
            }
        }
        if self.body.trim().is_empty() {
            return self.reject("autoresponder-body", BODY_REQUIRED);
        }
        true
    }

    fn set_status(&mut self, message: &str, is_error: bool) {
        if !self.status_exists {
            self.status_exists = true;
            self.status_role = "status".to_string();
            self.status_aria_live = "polite".to_string();
        }
        self.status_text = message.to_string();
        self.status_error = is_error;
        self.status_hidden = message.is_empty();
    }

    fn set_busy(&mut self, busy: bool) {
        if busy {
            self.set_attr("data-autoresponder-saving", "1");
        } else {
            self.remove_attr("data-autoresponder-saving");
        }
        self.set_attr("aria-busy", if busy { "true" } else { "false" });
    }

    fn notify(&mut self, message: &str, kind: &str) {
        self.notices.push(Notice {
            message: message.to_string(),
            kind: kind.to_string(),
        });
    }

    fn build_entries(&self) -> BTreeMap<String, String> {
        let mut entries = BTreeMap::new();
        if self.enabled {
            entries.insert("enabled".to_string(), "on".to_string());
        }
        entries.insert("start_date".to_string(), self.start.clone());
        entries.insert("end_date".to_string(), self.end.clone());
        entries.insert("subject".to_string(), self.subject.clone());
        entries.insert("body".to_string(), self.body.clone());
        if self.internal_only {
            entries.insert("internal_only".to_string(), "on".to_string());
        }
        entries
    }

    pub fn save(&mut self) -> SaveStart {
        if self.get_attr("data-autoresponder-saving") == Some("1") {
            return SaveStart::Resolved(false);
        }
        if !self.validate() {
            return SaveStart::Resolved(false);
        }
        self.seq += 1;
        let token = self.seq;
        self.set_attr("data-autoresponder-token", &token.to_string());
        self.set_busy(true);
        self.set_status(SAVING, false);
        self.requests.push(AutoRequest {
            url: "/api/ui/email/auto-responder".to_string(),
            method: "POST".to_string(),
            entries: self.build_entries(),
            token,
        });
        let index = self.requests.len() - 1;
        self.pending.push_back(index);
        SaveStart::Pending(index)
    }

    fn read_ack(response: &AutoResponse) -> bool {
        if !response.ok {
            return false;
        }
        let success = matches!(response.payload.get("success"), Some(Value::Bool(true)));
        let persisted = matches!(response.payload.get("persisted"), Some(Value::Bool(true)));
        let responder = match response.payload.get("responder") {
            Some(Value::Null) | None => false,
            Some(_) => true,
        };
        success && persisted && responder
    }

    fn is_current(&self, token: u64) -> bool {
        self.get_attr("data-autoresponder-token")
            .and_then(|value| value.parse::<u64>().ok())
            == Some(token)
    }

    pub fn respond(&mut self, response: AutoResponse) -> bool {
        let index = match self.pending.pop_front() {
            Some(value) => value,
            None => {
                assert!(false, "no save request is in flight");
                return false;
            }
        };
        let request = match self.requests.get(index) {
            Some(item) => item.clone(),
            None => {
                assert!(false, "request index is missing");
                return false;
            }
        };
        let acknowledged = Self::read_ack(&response);
        if !self.is_current(request.token) {
            return false;
        }
        if acknowledged {
            self.set_busy(false);
            self.set_status(SAVED, false);
            self.notify(SAVED, "success");
            self.closes += 1;
            true
        } else {
            self.set_busy(false);
            self.set_status(SAVE_FAILED, true);
            self.notify(SAVE_FAILED, "error");
            false
        }
    }

    pub fn submit_listener(&mut self) -> (u32, u32, SaveStart) {
        let valid = self.validate();
        if !valid {
            return (1, 1, SaveStart::Resolved(false));
        }
        let start = self.save();
        (1, 1, start)
    }
}
