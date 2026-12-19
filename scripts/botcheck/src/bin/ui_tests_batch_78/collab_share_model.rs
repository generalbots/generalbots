use std::collections::BTreeSet;

#[derive(Clone, Debug, Default)]
pub struct Grant {
    pub grantee_id: String,
    pub grantee_type: String,
    pub role: String,
}

impl Grant {
    pub fn new(grantee_id: &str, role: &str) -> Self {
        Self {
            grantee_id: grantee_id.to_string(),
            grantee_type: "user".to_string(),
            role: role.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Inputs {
    pub email: String,
    pub role: String,
    pub link_role: String,
    pub email_link_to: String,
    pub new_owner: String,
}

#[derive(Clone, Debug)]
pub struct PostBody {
    pub resource_type: String,
    pub resource_id: String,
    pub grantee_type: String,
    pub grantee_id: String,
    pub role: String,
}

#[derive(Clone, Debug)]
pub struct PostCall {
    pub body: PostBody,
    pub done: bool,
    key: String,
    instance: u64,
    revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadKind {
    Permissions,
    Links,
}

#[derive(Clone, Debug)]
pub struct ReadCall {
    pub url: String,
    pub kind: ReadKind,
    pub done: bool,
    seq: u64,
    instance: u64,
    resource_type: String,
    resource_id: String,
}

#[derive(Clone, Debug)]
pub struct ShareState {
    pub resource_type: String,
    pub resource_id: String,
    pub key: Option<String>,
    pub title: String,
    pub instance: u64,
    pub draft_revision: u64,
    pub refresh_seq: u64,
    pub inputs: Inputs,
    pub error_text: String,
    pub error_display: String,
    pub list_text: String,
    pub links_text: String,
    pub links: Vec<String>,
    pub overlay_open: bool,
    pub add_disabled: bool,
    pub posts: Vec<PostCall>,
    pub reads: Vec<ReadCall>,
    pending_grants: BTreeSet<String>,
}

impl ShareState {
    pub fn new() -> Self {
        Self {
            resource_type: String::new(),
            resource_id: String::new(),
            key: None,
            title: "Share".to_string(),
            instance: 0,
            draft_revision: 0,
            refresh_seq: 0,
            inputs: Inputs {
                email: String::new(),
                role: "editor".to_string(),
                link_role: "viewer".to_string(),
                email_link_to: String::new(),
                new_owner: String::new(),
            },
            error_text: String::new(),
            error_display: "none".to_string(),
            list_text: String::new(),
            links_text: String::new(),
            links: Vec::new(),
            overlay_open: false,
            add_disabled: false,
            posts: Vec::new(),
            reads: Vec::new(),
            pending_grants: BTreeSet::new(),
        }
    }

    fn err(&mut self, message: &str) {
        self.error_text = message.to_string();
        self.error_display = if message.is_empty() {
            "none".to_string()
        } else {
            "block".to_string()
        };
    }

    fn reset_inputs(&mut self) {
        self.draft_revision += 1;
        self.err("");
        self.inputs.email.clear();
        self.inputs.email_link_to.clear();
        self.inputs.new_owner.clear();
        self.inputs.role = "editor".to_string();
        self.inputs.link_role = "viewer".to_string();
    }

    fn capture_read(&self, kind: ReadKind, url: String) -> ReadCall {
        ReadCall {
            url,
            kind,
            done: false,
            seq: self.refresh_seq,
            instance: self.instance,
            resource_type: self.resource_type.clone(),
            resource_id: self.resource_id.clone(),
        }
    }

    fn current(&self, call: &ReadCall) -> bool {
        call.seq == self.refresh_seq
            && call.instance == self.instance
            && call.resource_type == self.resource_type
            && call.resource_id == self.resource_id
    }

    fn refresh(&mut self) {
        self.err("");
        self.refresh_seq += 1;
        let url = format!(
            "/api/collab/permissions?resource_type={}&resource_id={}",
            self.resource_type, self.resource_id
        );
        let call = self.capture_read(ReadKind::Permissions, url);
        self.reads.push(call);
    }

    pub fn open(&mut self, resource_type: &str, resource_id: &str, title: &str) {
        self.instance += 1;
        let key = format!("{resource_type}:{resource_id}");
        if self.key.as_deref() != Some(key.as_str()) {
            self.key = Some(key);
            self.reset_inputs();
        }
        self.resource_type = resource_type.to_string();
        self.resource_id = resource_id.to_string();
        self.title = if title.is_empty() {
            "Share".to_string()
        } else {
            title.to_string()
        };
        self.links.clear();
        self.list_text.clear();
        self.links_text.clear();
        self.add_disabled = false;
        self.overlay_open = true;
        self.refresh();
    }

    pub fn close(&mut self) {
        self.instance += 1;
        self.refresh_seq += 1;
        if self.overlay_open {
            self.reset_inputs();
            self.overlay_open = false;
        }
    }

    pub fn set_input(&mut self, field: &str, value: &str) {
        match field {
            "email" => {
                self.inputs.email = value.to_string();
                self.draft_revision += 1;
            }
            "role" => self.inputs.role = value.to_string(),
            "link_role" => self.inputs.link_role = value.to_string(),
            "email_link_to" => self.inputs.email_link_to = value.to_string(),
            "new_owner" => self.inputs.new_owner = value.to_string(),
            _ => {}
        }
    }

    pub fn input_value(&self, field: &str) -> &str {
        match field {
            "email" => &self.inputs.email,
            "role" => &self.inputs.role,
            "link_role" => &self.inputs.link_role,
            "email_link_to" => &self.inputs.email_link_to,
            "new_owner" => &self.inputs.new_owner,
            _ => "",
        }
    }

    pub fn click_add(&mut self) {
        let email = self.inputs.email.trim().to_string();
        let role = self.inputs.role.clone();
        if email.is_empty() {
            self.err("Enter an email");
            return;
        }
        let resource_type = self.resource_type.clone();
        let resource_id = self.resource_id.clone();
        let key = format!("{resource_type}|{resource_id}|{email}|{role}");
        if self.pending_grants.contains(&key) {
            return;
        }
        self.pending_grants.insert(key.clone());
        self.add_disabled = true;
        self.posts.push(PostCall {
            body: PostBody {
                resource_type,
                resource_id,
                grantee_type: "user".to_string(),
                grantee_id: email,
                role,
            },
            done: false,
            key,
            instance: self.instance,
            revision: self.draft_revision,
        });
    }

    pub fn resolve_post(&mut self, index: usize, success: bool, error_message: &str) {
        let Some(post) = self.posts.get(index).cloned() else {
            return;
        };
        if let Some(stored) = self.posts.get_mut(index) {
            stored.done = true;
        }
        self.pending_grants.remove(&post.key);
        let is_current = post.instance == self.instance
            && post.body.resource_type == self.resource_type
            && post.body.resource_id == self.resource_id;
        if !is_current {
            return;
        }
        if success {
            if post.revision == self.draft_revision
                && self.inputs.email.trim() == post.body.grantee_id
            {
                self.inputs.email.clear();
            }
            self.refresh();
        } else {
            self.err(error_message);
            self.add_disabled = false;
        }
    }

    pub fn answer_permissions(&mut self, needle: &str, grants: &[Grant]) -> Option<ReadCall> {
        let index = self.reads.iter().position(|call| {
            !call.done && call.url.contains(needle) && call.kind == ReadKind::Permissions
        })?;
        let call = self.reads[index].clone();
        self.reads[index].done = true;
        if self.current(&call) {
            self.list_text = if grants.is_empty() {
                "No people added yet.".to_string()
            } else {
                grants
                    .iter()
                    .map(|grant| grant.grantee_id.clone())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let url = format!(
                "/api/collab/links?resource_type={}&resource_id={}",
                call.resource_type, call.resource_id
            );
            let links_call = self.capture_read(ReadKind::Links, url);
            self.reads.push(links_call);
        }
        Some(call)
    }

    pub fn answer_links(&mut self, needle: &str, links: &[String]) -> Option<ReadCall> {
        let index = self.reads.iter().position(|call| {
            !call.done && call.url.contains(needle) && call.kind == ReadKind::Links
        })?;
        let call = self.reads[index].clone();
        self.reads[index].done = true;
        if self.current(&call) {
            self.links = links.to_vec();
            self.links_text = if links.is_empty() {
                "No public link yet.".to_string()
            } else {
                links.join("\n")
            };
        }
        Some(call)
    }

    pub fn reject_permissions(&mut self, needle: &str, message: &str) -> Option<ReadCall> {
        let index = self.reads.iter().position(|call| {
            !call.done && call.url.contains(needle) && call.kind == ReadKind::Permissions
        })?;
        let call = self.reads[index].clone();
        self.reads[index].done = true;
        if self.current(&call) {
            self.err(message);
        }
        Some(call)
    }

    pub fn pending_reads(&self, needle: &str) -> Vec<&ReadCall> {
        self.reads
            .iter()
            .filter(|call| !call.done && call.url.contains(needle))
            .collect()
    }
}
