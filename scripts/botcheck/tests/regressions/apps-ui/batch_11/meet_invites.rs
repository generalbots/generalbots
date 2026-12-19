use serde_json::{json, Value};

include!("meet_mock.rs");

pub struct MeetUi {
    pub mock: MeetMock,
    pub origin: String,
    pub pathname: String,
    pub now: f64,
    pub room: String,
    pub link_value: String,
    pub share_value: String,
    pub share_room: String,
    pub share_invite: String,
    pub share_expires: String,
    pub result_hidden: bool,
    pub dialog_open: bool,
    pub error_text: String,
    pub list: Vec<InviteItem>,
    pub role_value: String,
    pub expiry_value: String,
    pub uses_value: String,
    pub submit_disabled: bool,
    pub toast: Option<String>,
}

impl MeetUi {
    pub fn new(origin: &str) -> Self {
        Self {
            mock: MeetMock::new(),
            origin: origin.to_string(),
            pathname: "/suite/".to_string(),
            now: 1_700_000_000_000.0,
            room: String::new(),
            link_value: String::new(),
            share_value: String::new(),
            share_room: String::new(),
            share_invite: String::new(),
            share_expires: String::new(),
            result_hidden: true,
            dialog_open: false,
            error_text: String::new(),
            list: Vec::new(),
            role_value: "member".to_string(),
            expiry_value: "3600".to_string(),
            uses_value: "1".to_string(),
            submit_disabled: false,
            toast: None,
        }
    }

    pub fn clear_link(&mut self) {
        self.result_hidden = true;
        self.share_value.clear();
        self.link_value = if self.room.is_empty() {
            String::new()
        } else {
            invite_url(&self.origin, &self.pathname, "meetRoom", &self.room)
        };
    }

    fn api_call(&mut self, path: &str, method: &str, body: Option<Value>) -> Result<Value, (u16, String)> {
        let full = format!("{API}{path}");
        let response = self.mock.fetch(&full, method, body);
        if !response.ok() {
            let code = response
                .body
                .get("error_code")
                .and_then(Value::as_str)
                .unwrap_or("internal_error")
                .to_string();
            return Err((response.status, code));
        }
        Ok(response.body)
    }

    pub fn load_invites(&mut self, id: &str) {
        self.list.clear();
        let encoded = encode_uri_component(id);
        let response = self.mock.fetch(
            &format!("{API}/{encoded}/invites"),
            "GET",
            None,
        );
        if !response.ok() {
            if id == self.room {
                let code = response
                    .body
                    .get("error_code")
                    .and_then(Value::as_str)
                    .unwrap_or("internal_error");
                if response.status != 404 {
                    self.error_text = message_for_error(Some(code));
                }
            }
            return;
        }
        if id != self.room {
            return;
        }
        let entries = response.body.as_array().cloned().unwrap_or_default();
        for entry in entries {
            if entry.get("revoked_at").map(truthy).unwrap_or(false) {
                continue;
            }
            if let Some(expires) = entry.get("expires_at").and_then(Value::as_str) {
                if let Some(time) = parse_time(expires) {
                    if time <= self.now {
                        continue;
                    }
                }
            }
            let max_uses = entry.get("max_uses");
            if let Some(max) = max_uses {
                if !max.is_null() {
                    let uses = entry.get("uses").and_then(Value::as_f64).unwrap_or(0.0);
                    let limit = max.as_f64().unwrap_or(0.0);
                    if uses >= limit {
                        continue;
                    }
                }
            }
            let role = entry.get("role").and_then(Value::as_str).unwrap_or("");
            let uses = entry.get("uses").and_then(Value::as_f64).unwrap_or(0.0);
            let max_label = match max_uses.and_then(Value::as_f64) {
                Some(value) if value != 0.0 => format!("{}", value),
                _ => "∞".to_string(),
            };
            let uses_label = if uses.fract() == 0.0 {
                format!("{}", uses as i64)
            } else {
                format!("{uses}")
            };
            let id_value = entry
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            self.list.push(InviteItem {
                id: id_value,
                label: format!("{role} · {uses_label}/{max_label} "),
                disabled: false,
            });
        }
    }

    pub fn prepare_invite_modal(&mut self) {
        self.error_text.clear();
        let expired = match parse_time(&self.share_expires) {
            Some(time) => time <= self.now,
            None => false,
        };
        if self.share_room != self.room || expired {
            self.clear_link();
        }
        if !self.room.is_empty() {
            let id = self.room.clone();
            self.load_invites(&id);
        }
    }

    pub fn copy_meeting_link(&mut self) {
        if self.share_room != self.room {
            self.clear_link();
        }
        if self.link_value.is_empty() {
            return;
        }
        self.mock.clipboard = self.link_value.clone();
        self.toast = Some("Link copied".to_string());
    }

    pub fn revoke_item(&mut self, index: usize) {
        if index >= self.list.len() {
            return;
        }
        self.list[index].disabled = true;
        let entry_id = self.list[index].id.clone();
        let id = self.room.clone();
        let path = format!(
            "/{}/invites/{}",
            encode_uri_component(&id),
            encode_uri_component(&entry_id)
        );
        match self.api_call(&path, "DELETE", None) {
            Ok(_) => {
                if id != self.room {
                    return;
                }
                if self.share_invite == entry_id {
                    self.clear_link();
                }
                if index < self.list.len() {
                    self.list.remove(index);
                }
            }
            Err((_, code)) => {
                self.error_text = message_for_error(Some(code.as_str()));
                if index < self.list.len() {
                    self.list[index].disabled = false;
                }
            }
        }
    }

    pub fn send_meeting_invite(&mut self) {
        let id = self.room.clone();
        if self.submit_disabled {
            return;
        }
        if id.is_empty() {
            self.error_text = "Join a room first".to_string();
            return;
        }
        self.error_text.clear();
        self.submit_disabled = true;
        let payload = json!({
            "invite_type": "link",
            "role": self.role_value,
            "expires_in_seconds": number_from_string(&self.expiry_value),
            "max_uses": number_from_string(&self.uses_value),
        });
        let path = format!("/{}/invites", encode_uri_component(&id));
        let result = self.api_call(&path, "POST", Some(payload));
        match result {
            Ok(invite) => {
                let token = invite
                    .get("token")
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty());
                let conversation = invite.get("conversation_id").and_then(Value::as_str);
                if token.is_none() || conversation != Some(id.as_str()) {
                    self.error_text = message_for_error(None);
                    self.submit_disabled = false;
                    return;
                }
                if id != self.room {
                    self.submit_disabled = false;
                    return;
                }
                self.share_room = id;
                self.share_invite = invite
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.share_expires = match invite.get("expires_at") {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Null) | None => "undefined".to_string(),
                    Some(other) => other.to_string(),
                };
                let url = invite_url(
                    &self.origin,
                    &self.pathname,
                    "meetInvite",
                    token.unwrap_or(""),
                );
                self.link_value = url.clone();
                self.share_value = url;
                self.result_hidden = false;
                self.dialog_open = false;
                self.toast = Some("Invite created".to_string());
            }
            Err((_, code)) => {
                self.error_text = message_for_error(Some(code.as_str()));
            }
        }
        self.submit_disabled = false;
    }
}

pub struct JoinFlow {
    pub mock: MeetMock,
    pub origin: String,
    pub token: Option<String>,
    pub code_value: String,
    pub code_read_only: bool,
    pub join_open: bool,
    pub join_error: String,
    pub submit_disabled: bool,
    pub user_name: String,
    pub body_join: Option<String>,
    pub cleaned_url: Option<String>,
}

impl JoinFlow {
    pub fn load(link: &str) -> Self {
        let origin = if let Some(pos) = link.find("://") {
            let after = &link[pos + 3..];
            match after.find('/') {
                Some(slash) => link[..pos + 3 + slash].to_string(),
                None => link.to_string(),
            }
        } else {
            String::new()
        };
        let without_origin = if origin.is_empty() {
            link.to_string()
        } else {
            link[origin.len()..].to_string()
        };
        let (before_hash, hash) = match without_origin.split_once('#') {
            Some((left, right)) => (left.to_string(), right.to_string()),
            None => (without_origin.clone(), String::new()),
        };
        let (path, query) = match before_hash.split_once('?') {
            Some((left, right)) => (left.to_string(), Some(right.to_string())),
            None => (before_hash.clone(), None),
        };
        let mut token: Option<String> = None;
        let mut meet_room: Option<String> = None;
        for pair in hash.split('&') {
            let (key, value) = match pair.split_once('=') {
                Some((key, value)) => (key, value),
                None => continue,
            };
            if key == "meetInvite" {
                token = Some(value.to_string());
            }
            if key == "meetRoom" {
                meet_room = Some(value.to_string());
            }
        }
        let mut flow = Self {
            mock: MeetMock::new(),
            origin,
            token: None,
            code_value: String::new(),
            code_read_only: false,
            join_open: false,
            join_error: String::new(),
            submit_disabled: false,
            user_name: String::new(),
            body_join: None,
            cleaned_url: None,
        };
        if token.is_none() && meet_room.is_none() {
            return flow;
        }
        let mut cleaned = path;
        if let Some(query) = query {
            cleaned.push('?');
            cleaned.push_str(&query);
        }
        flow.cleaned_url = Some(cleaned);
        flow.code_value = match &token {
            Some(_) => "Invitation".to_string(),
            None => meet_room.unwrap_or_default(),
        };
        flow.code_read_only = token.is_some();
        flow.join_open = true;
        flow.token = token;
        flow
    }

    pub fn reset(&mut self) {
        self.token = None;
        self.code_value.clear();
        self.code_read_only = false;
        self.join_error.clear();
    }

    pub fn close_join_modal(&mut self) {
        self.join_open = false;
        self.reset();
    }

    pub fn regular_submit(&mut self) {
        self.body_join = Some(self.code_value.clone());
    }

    pub fn form_submit(&mut self) {
        let token = match self.token.clone() {
            Some(token) => token,
            None => {
                self.regular_submit();
                return;
            }
        };
        if self.submit_disabled {
            return;
        }
        self.submit_disabled = true;
        let body = json!({"token": token});
        let response = self.mock.fetch(ACCEPT_PATH, "POST", Some(body));
        let ok = response.ok();
        let payload = response.body;
        if !ok {
            let code = payload
                .get("error_code")
                .and_then(Value::as_str)
                .unwrap_or("internal_error");
            self.join_error = message_for_error(Some(code));
            self.submit_disabled = false;
            return;
        }
        let conversation_id = match payload.get("conversation_id").and_then(Value::as_str) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => {
                self.join_error = message_for_error(None);
                self.submit_disabled = false;
                return;
            }
        };
        if !self.join_open || self.token.is_none() {
            self.submit_disabled = false;
            return;
        }
        self.reset();
        self.code_value = conversation_id;
        self.regular_submit();
        self.submit_disabled = false;
    }
}

#[cfg(test)]
#[path = "meet_invites_tests.rs"]
mod tests;
