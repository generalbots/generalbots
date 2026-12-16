use super::support::{require, require_text, suite};

#[derive(Clone, Debug)]
struct Post {
    key: String,
    instance: usize,
    resource_type: String,
    resource_id: String,
    email: String,
    role: String,
    revision: usize,
}

struct ShareModel {
    instance: usize,
    state_key: String,
    resource_type: String,
    resource_id: String,
    email: String,
    role: String,
    error: String,
    draft_revision: usize,
    pending: Vec<String>,
    disabled: bool,
    posts: Vec<Post>,
}

impl ShareModel {
    fn new() -> Self {
        Self {
            instance: 0,
            state_key: String::new(),
            resource_type: String::new(),
            resource_id: String::new(),
            email: String::new(),
            role: "editor".to_string(),
            error: String::new(),
            draft_revision: 0,
            pending: Vec::new(),
            disabled: false,
            posts: Vec::new(),
        }
    }

    fn reset_inputs(&mut self) {
        self.draft_revision += 1;
        self.error.clear();
        self.email.clear();
        self.role = "editor".to_string();
    }

    fn open(&mut self, resource_type: &str, resource_id: &str, _title: &str) {
        self.instance += 1;
        let key = format!("{resource_type}:{resource_id}");
        if key != self.state_key {
            self.state_key = key;
            self.reset_inputs();
        }
        self.resource_type = resource_type.to_string();
        self.resource_id = resource_id.to_string();
        self.error.clear();
        self.disabled = false;
    }

    fn stage(&mut self, email: &str, role: &str) {
        self.email = email.to_string();
        self.role = role.to_string();
    }

    fn click_add(&mut self) {
        let email = self.email.trim().to_string();
        if email.is_empty() {
            self.error = "Enter an email".to_string();
            return;
        }
        let key = format!(
            "{}|{}|{}|{}",
            self.resource_type, self.resource_id, email, self.role
        );
        if self.pending.iter().any(|entry| entry == &key) {
            return;
        }
        let post = Post {
            key: key.clone(),
            instance: self.instance,
            resource_type: self.resource_type.clone(),
            resource_id: self.resource_id.clone(),
            email: email.clone(),
            role: self.role.clone(),
            revision: self.draft_revision,
        };
        self.pending.push(key);
        self.disabled = true;
        self.posts.push(post);
    }

    fn is_current(&self, post: &Post) -> bool {
        post.instance == self.instance
            && post.resource_type == self.resource_type
            && post.resource_id == self.resource_id
    }

    fn remove_pending(&mut self, key: &str) {
        if let Some(index) = self.pending.iter().position(|entry| entry == key) {
            self.pending.remove(index);
        }
    }

    fn resolve_post(&mut self, index: usize, ok: bool, error_message: &str) -> Result<(), String> {
        let post = match self.posts.get(index) {
            Some(value) => value.clone(),
            None => return Err(format!("post {index} is missing")),
        };
        if ok {
            if self.is_current(&post) {
                if self.draft_revision == post.revision && self.email.trim() == post.email {
                    self.email.clear();
                }
                self.error.clear();
            }
        } else if self.is_current(&post) {
            self.error = error_message.to_string();
        }
        self.remove_pending(&post.key);
        if self.is_current(&post) {
            self.disabled = false;
        }
        Ok(())
    }

    fn body_is(&self, index: usize, grantee: &str, resource: &str, role: &str) -> bool {
        match self.posts.get(index) {
            Some(post) => {
                post.email == grantee
                    && post.resource_id == resource
                    && post.role == role
                    && post.resource_type == self.resource_type
            }
            None => false,
        }
    }
}

#[test]
fn issue_4131_share_double_activation_offline() -> Result<(), String> {
    let share = suite("js/collab-share.js")?;
    for needle in [
        "pendingGrants[key]",
        "if (pendingGrants[key]) return;",
        "document.getElementById(\"gbs-add\").disabled = true;",
        "document.getElementById(\"gbs-add\").disabled = false;",
        "function isCurrent(submitted)",
        "if (key !== state.key) { state.key = key; resetShareInputs(); }",
        "if (draftRevision === submitted.revision && input.value.trim() === submitted.email)",
        "if (isCurrent(submitted)) err(e.message);",
        "delete pendingGrants[key];",
    ] {
        require_text(&share, needle, "collab share guard source contract")?;
    }

    let mut app = ShareModel::new();
    app.open("docs", "doc-1", "Share Doc");
    app.stage("owner@example.invalid", "editor");
    app.click_add();
    app.click_add();
    require(
        app.posts.len() == 1,
        "a double activation sends exactly one POST",
    )?;
    require(
        app.disabled,
        "Add is disabled while the invitation is outstanding",
    )?;
    require(
        app.body_is(0, "owner@example.invalid", "doc-1", "editor"),
        "the single POST carries the staged invitation",
    )?;
    require(
        app.error.is_empty(),
        "the repeated activation never announces a second result",
    )?;
    app.resolve_post(0, true, "")?;
    require(
        !app.disabled,
        "Add is restored after the invitation succeeds",
    )?;
    require(
        app.email.is_empty(),
        "one success clears the recipient once",
    )?;
    require(
        app.posts.len() == 1,
        "settling the invitation sends no extra request",
    )?;

    let mut app = ShareModel::new();
    app.open("slides", "deck-1", "Share Deck");
    app.stage("retry@example.invalid", "viewer");
    app.click_add();
    app.click_add();
    require(
        app.posts.len() == 1,
        "the activation is guarded before the first answer arrives",
    )?;
    app.resolve_post(0, false, "Invitation failed")?;
    require(
        !app.disabled,
        "a failure restores Add for a deliberate retry",
    )?;
    require(
        app.email == "retry@example.invalid",
        "a failure keeps the entered address",
    )?;
    require(app.role == "viewer", "a failure keeps the chosen role")?;
    require(
        app.error.contains("Invitation failed"),
        "the failure is reported once on its own dialog",
    )?;
    app.click_add();
    app.click_add();
    require(
        app.posts.len() == 2,
        "the retry sends exactly one new POST",
    )?;
    require(
        app.body_is(1, "retry@example.invalid", "deck-1", "viewer"),
        "the retry reuses the preserved draft",
    )?;
    app.resolve_post(1, true, "")?;
    require(
        app.email.is_empty(),
        "a successful retry clears the recipient once",
    )?;
    require(
        !app.disabled,
        "the control is usable after the retry settles",
    )?;

    let mut app = ShareModel::new();
    app.open("note", "note-1", "Share Note One");
    app.stage("one@example.invalid", "editor");
    app.click_add();
    require(
        app.posts.len() == 1 && app.disabled,
        "Note One's invitation is outstanding",
    )?;
    app.open("note", "note-2", "Share Note Two");
    require(
        !app.disabled,
        "another note's Share dialog can submit while One is pending",
    )?;
    require(
        app.email.is_empty(),
        "the pending note does not leak its recipient",
    )?;
    app.stage("two@example.invalid", "viewer");
    app.click_add();
    app.click_add();
    require(
        app.posts.len() == 2,
        "Note Two sends its own single POST",
    )?;
    app.resolve_post(0, true, "")?;
    require(
        app.disabled,
        "Note One's late result does not re-enable Add while Note Two is outstanding",
    )?;
    app.resolve_post(1, true, "")?;
    require(
        !app.disabled,
        "Note Two's own settlement restores Add",
    )?;
    require(
        app.email.is_empty(),
        "Note Two clears its own recipient only",
    )?;

    let mut app = ShareModel::new();
    app.open("task", "task-1", "Share Task");
    app.stage("same@example.invalid", "editor");
    app.click_add();
    app.click_add();
    require(
        app.posts.len() == 1,
        "the first activation starts the only request",
    )?;
    app.open("task", "task-1", "Share Task");
    require(
        app.email == "same@example.invalid",
        "reopening the same task keeps the pending draft",
    )?;
    app.click_add();
    require(
        app.posts.len() == 1,
        "reopening the same task cannot resubmit the invitation still in flight",
    )?;
    app.resolve_post(0, true, "")?;
    require(
        app.posts.len() == 1,
        "the pending invitation settles without a duplicate",
    )?;
    require(
        app.error.is_empty(),
        "settling after reopen reports no error",
    )?;
    Ok(())
}
