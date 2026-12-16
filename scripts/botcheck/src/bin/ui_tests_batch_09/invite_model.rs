use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Grant {
    grantee_id: String,
    grantee_type: String,
    role: String,
}

#[derive(Clone, Debug)]
struct Bucket {
    grants: Vec<Grant>,
}

impl Bucket {
    fn new() -> Self {
        Self { grants: Vec::new() }
    }
}

#[derive(Clone, Debug)]
struct Submitted {
    instance: u64,
    revision: u64,
    email: String,
    resource_type: String,
    resource_id: String,
    pending_grant_key: String,
}

#[derive(Clone, Debug)]
struct PendingPost {
    body: Value,
    submitted: Submitted,
    resolved: bool,
}

pub struct Harness {
    resources: BTreeMap<(String, String), Bucket>,
    posts: Vec<PendingPost>,
    instance: u64,
    draft_revision: u64,
    refresh_seq: u64,
    resource_type: Option<String>,
    resource_id: Option<String>,
    key: Option<String>,
    pending_grants: BTreeSet<String>,
    email: String,
    role: String,
    list_html: String,
    error_text: String,
    error_display: String,
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

impl Harness {
    pub fn new() -> Self {
        Self {
            resources: BTreeMap::new(),
            posts: Vec::new(),
            instance: 0,
            draft_revision: 0,
            refresh_seq: 0,
            resource_type: None,
            resource_id: None,
            key: None,
            pending_grants: BTreeSet::new(),
            email: String::new(),
            role: "editor".to_string(),
            list_html: String::new(),
            error_text: String::new(),
            error_display: "none".to_string(),
        }
    }

    fn bucket(&mut self, resource_type: &str, resource_id: &str) -> &mut Bucket {
        self.resources
            .entry((resource_type.to_string(), resource_id.to_string()))
            .or_insert_with(Bucket::new)
    }

    pub fn push_grant(
        &mut self,
        resource_type: &str,
        resource_id: &str,
        grantee_id: &str,
        role: &str,
    ) {
        self.bucket(resource_type, resource_id)
            .grants
            .push(Grant {
                grantee_id: grantee_id.to_string(),
                grantee_type: "user".to_string(),
                role: role.to_string(),
            });
    }

    fn err(&mut self, message: &str) {
        self.error_text = message.to_string();
        self.error_display = if message.is_empty() { "none" } else { "block" }.to_string();
    }

    fn reset_share_inputs(&mut self) {
        self.draft_revision += 1;
        self.err("");
        self.email.clear();
        self.role = "editor".to_string();
    }

    fn is_current(&self, submitted: &Submitted) -> bool {
        submitted.instance == self.instance
            && self.resource_type.as_deref() == Some(submitted.resource_type.as_str())
            && self.resource_id.as_deref() == Some(submitted.resource_id.as_str())
    }

    fn refresh_is_current(
        &self,
        seq: u64,
        instance: u64,
        resource_type: &str,
        resource_id: &str,
    ) -> bool {
        seq == self.refresh_seq
            && instance == self.instance
            && self.resource_type.as_deref() == Some(resource_type)
            && self.resource_id.as_deref() == Some(resource_id)
    }

    fn render_grants(grants: &[Grant]) -> String {
        let html: String = grants
            .iter()
            .map(|grant| {
                let is_owner = grant.role == "owner";
                let mut row = format!(
                    "<div class=\"gbs-item\"><span class=\"gbs-item-name\">{}</span><span class=\"gbs-item-role\">{}{}</span>",
                    escape_html(&grant.grantee_id),
                    escape_html(&grant.role),
                    if is_owner { " · owner" } else { "" }
                );
                if !is_owner {
                    row.push_str(&format!(
                        "<button class=\"gbs-item-remove\" data-gtype=\"{}\" data-gid=\"{}\" title=\"Remove\">×</button>",
                        escape_html(&grant.grantee_type),
                        escape_html(&grant.grantee_id)
                    ));
                }
                row.push_str("</div>");
                row
            })
            .collect();
        if html.is_empty() {
            "<div class=\"gbs-hint\">No people added yet.</div>".to_string()
        } else {
            html
        }
    }

    fn refresh(&mut self) {
        self.err("");
        self.refresh_seq += 1;
        let seq = self.refresh_seq;
        let instance = self.instance;
        let resource_type = self.resource_type.clone().unwrap_or_default();
        let resource_id = self.resource_id.clone().unwrap_or_default();
        let grants = self
            .bucket(&resource_type, &resource_id)
            .grants
            .clone();
        if !self.refresh_is_current(seq, instance, &resource_type, &resource_id) {
            return;
        }
        self.list_html = Self::render_grants(&grants);
    }

    pub fn open(&mut self, resource_type: &str, resource_id: &str) {
        self.instance += 1;
        let key = format!("{resource_type}:{resource_id}");
        if self.key.as_deref() != Some(key.as_str()) {
            self.key = Some(key);
            self.reset_share_inputs();
        }
        self.resource_type = Some(resource_type.to_string());
        self.resource_id = Some(resource_id.to_string());
        self.list_html.clear();
        self.refresh();
    }

    pub fn invite(&mut self, email: &str, role: Option<&str>) {
        self.email = email.to_string();
        if let Some(role) = role {
            self.role = role.to_string();
        }
        self.click_add();
    }

    pub fn type_email(&mut self, value: &str) {
        self.email = value.to_string();
        self.draft_revision += 1;
    }

    pub fn touch_role(&mut self, role: &str) {
        self.role = role.to_string();
    }

    fn click_add(&mut self) {
        let email = self.email.trim().to_string();
        let role = self.role.clone();
        if email.is_empty() {
            self.err("Enter an email");
            return;
        }
        let resource_type = self.resource_type.clone().unwrap_or_default();
        let resource_id = self.resource_id.clone().unwrap_or_default();
        let pending_grant_key = format!("{resource_type}|{resource_id}|{email}|{role}");
        if self.pending_grants.contains(&pending_grant_key) {
            return;
        }
        let submitted = Submitted {
            instance: self.instance,
            revision: self.draft_revision,
            email: email.clone(),
            resource_type: resource_type.clone(),
            resource_id: resource_id.clone(),
            pending_grant_key: pending_grant_key.clone(),
        };
        self.pending_grants.insert(pending_grant_key);
        let body = json!({
            "resource_type": submitted.resource_type.clone(),
            "resource_id": submitted.resource_id.clone(),
            "grantee_type": "user",
            "grantee_id": email.clone(),
            "role": role
        });
        self.posts.push(PendingPost {
            body,
            submitted,
            resolved: false,
        });
    }

    fn grant_failure(body: &Value) -> String {
        let note = match body.get("notification") {
            Some(value) if !value.is_null() => value,
            _ => return String::new(),
        };
        let in_app = note.get("in_app").and_then(Value::as_str).unwrap_or("");
        if in_app == "failed" {
            return "The grant was saved, but the in-app notification could not be sent."
                .to_string();
        }
        let email = note.get("email").and_then(Value::as_str).unwrap_or("");
        if in_app == "created" && email == "failed" {
            return "The grant was saved, but the email could not be sent.".to_string();
        }
        String::new()
    }

    pub fn resolve_post(&mut self, index: usize, result: Result<Value, String>) {
        let entry = match self.posts.get_mut(index) {
            Some(entry) => entry,
            None => return,
        };
        if entry.resolved {
            return;
        }
        entry.resolved = true;
        let submitted = entry.submitted.clone();
        match result {
            Ok(body) => {
                if self.is_current(&submitted) {
                    if self.draft_revision == submitted.revision
                        && self.email.trim() == submitted.email
                    {
                        self.email.clear();
                    }
                    self.refresh();
                    if self.is_current(&submitted) {
                        let failure = Self::grant_failure(&body);
                        self.err(&failure);
                    }
                }
            }
            Err(message) => {
                if self.is_current(&submitted) {
                    self.err(&message);
                }
            }
        }
        self.pending_grants.remove(&submitted.pending_grant_key);
    }

    pub fn post_grantee_id(&self, index: usize) -> Option<&str> {
        self.posts
            .get(index)
            .and_then(|post| post.body.get("grantee_id"))
            .and_then(Value::as_str)
    }

    pub fn email_value(&self) -> String {
        self.email.clone()
    }

    pub fn text_gbs_list(&self) -> String {
        self.list_html.clone()
    }

    pub fn text_gbs_error(&self) -> String {
        self.error_text.clone()
    }

    pub fn error_display(&self) -> String {
        self.error_display.clone()
    }

    pub fn posts_len(&self) -> usize {
        self.posts.len()
    }
}
