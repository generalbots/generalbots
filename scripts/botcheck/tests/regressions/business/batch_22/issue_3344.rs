use crate::business::batch_22::folder_root::helpers::{has, has_ci, server, suite};

#[derive(Clone, Debug, PartialEq)]
struct Proposal {
    title: String,
    lane: String,
    follow_up: String,
}

#[derive(Clone, Debug)]
struct PromptModel {
    slug: String,
    loaded_body: String,
    body: String,
    version: u32,
    can_edit: bool,
    readonly_note: String,
    publish_disabled: bool,
    status: String,
    stale: bool,
    put_requests: Vec<(String, u32, String)>,
}

impl PromptModel {
    fn new(slug: &str, version: u32, body: &str, can_edit: bool) -> Self {
        let mut model = Self {
            slug: slug.to_string(),
            loaded_body: body.to_string(),
            body: body.to_string(),
            version,
            can_edit,
            readonly_note: if can_edit {
                String::new()
            } else {
                "Only a branch administrator can publish changes.".to_string()
            },
            publish_disabled: true,
            status: String::new(),
            stale: false,
            put_requests: Vec::new(),
        };
        model.publish_disabled = !model.can_edit || model.body == model.loaded_body;
        model
    }

    fn edit(&mut self, body: &str) {
        self.body = body.to_string();
        self.publish_disabled = !self.can_edit || self.body == self.loaded_body;
    }

    fn publish(&mut self) {
        if self.publish_disabled {
            return;
        }
        self.put_requests
            .push((format!("/api/xrm/prompts/{}", self.slug), self.version, self.body.clone()));
        if self.stale {
            self.status =
                "Another editor published changes. Copy your draft before reloading.".to_string();
            return;
        }
        self.version += 1;
        self.loaded_body = self.body.clone();
        self.publish_disabled = true;
        self.status = "Version published".to_string();
    }

    fn view_text(&self) -> String {
        format!(
            "Prompt {} Version {} {} {}",
            self.slug, self.version, self.body, self.readonly_note
        ) + " "
            + &self.status
    }
}

fn normalize_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let base = trimmed.split('#').next().unwrap_or(trimmed).trim();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return None;
    }
    let rest = base
        .split_once("://")
        .map(|(_, tail)| tail)
        .unwrap_or_default();
    let authority = rest.split('/').next().unwrap_or(rest);
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains(' ')
        || authority.contains('\t')
    {
        return None;
    }
    Some(base.to_string())
}

fn parse_harvest(input: &str) -> Result<Vec<String>, String> {
    let error = "Enter up to 25 public HTTP or HTTPS URLs without credentials.";
    let lines: Vec<&str> = input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.len() > 25 {
        return Err(error.to_string());
    }
    let mut urls = Vec::new();
    for line in lines {
        match normalize_url(line) {
            Some(url) => urls.push(url),
            None => return Err(error.to_string()),
        }
    }
    Ok(urls)
}

#[derive(Clone, Debug, PartialEq)]
struct HarvestCall {
    endpoint: &'static str,
    url: String,
}

#[derive(Clone, Debug, PartialEq)]
struct ApplyCall {
    endpoint: &'static str,
    url: String,
    confirm: bool,
    lane: String,
    expected_title: String,
}

#[derive(Clone, Debug, PartialEq)]
struct QueueCall {
    endpoint: &'static str,
    task_id: String,
    requires_human: bool,
}

#[derive(Clone, Debug)]
struct HarvestModel {
    urls_input: String,
    error_text: String,
    calls: Vec<HarvestCall>,
    apply_calls: Vec<ApplyCall>,
    proposal: Option<Proposal>,
    reviewed: Option<Proposal>,
    apply_status: u16,
    status: String,
    save_available: bool,
    scan_again: bool,
    saved: bool,
    queue_calls: Vec<QueueCall>,
    queue_status: String,
}

impl HarvestModel {
    fn new(apply_status: u16) -> Self {
        Self {
            urls_input: String::new(),
            error_text: String::new(),
            calls: Vec::new(),
            apply_calls: Vec::new(),
            proposal: None,
            reviewed: None,
            apply_status,
            status: String::new(),
            save_available: false,
            scan_again: false,
            saved: false,
            queue_calls: Vec::new(),
            queue_status: String::new(),
        }
    }

    fn preview(&mut self, input: &str) {
        self.urls_input = input.to_string();
        match parse_harvest(input) {
            Err(message) => {
                self.error_text = message;
                self.status = self.error_text.clone();
                self.save_available = false;
        // Keep any previous preview out of the invalid-input path.
                self.proposal = None;
                self.reviewed = None;
            }
            Ok(urls) => {
                let url = match urls.first() {
                    Some(value) => value.clone(),
                    None => {
                        self.error_text =
                            "Enter up to 25 public HTTP or HTTPS URLs without credentials."
                                .to_string();
                        self.status = self.error_text.clone();
                        return;
                    }
                };
                self.error_text.clear();
                self.calls.push(HarvestCall {
                    endpoint: "hunt/dry-run",
                    url: url.clone(),
                });
                let proposal = Proposal {
                    title: "Example Org".to_string(),
                    lane: "lead".to_string(),
                    follow_up: "Follow up with Example".to_string(),
                };
                self.proposal = Some(proposal.clone());
                self.reviewed = Some(proposal);
                self.status = format!("Preview ready for {url}");
                self.save_available = true;
                self.scan_again = false;
                self.saved = false;
            }
        }
    }

    fn save(&mut self) {
        if !self.save_available {
            return;
        }
        let proposal = match self.reviewed.clone() {
            Some(value) => value,
            None => return,
        };
        let apply_url = self
            .urls_input
            .split('#')
            .next()
            .unwrap_or(self.urls_input.as_str())
            .to_string();
        self.apply_calls.push(ApplyCall {
            endpoint: "hunt/apply",
            url: apply_url,
            confirm: true,
            lane: proposal.lane.clone(),
            expected_title: proposal.title.clone(),
        });
        if self.apply_status == 409 {
            self.status = "Page changed since preview. Scan again before saving.".to_string();
            self.save_available = false;
            self.scan_again = true;
        } else {
            self.status = "Saved to XRM".to_string();
            self.save_available = false;
            self.saved = true;
        }
    }

    fn prepare_human_review(&mut self, task_id: &str) {
        self.queue_calls.push(QueueCall {
            endpoint: "/autopilot/step",
            task_id: task_id.to_string(),
            requires_human: true,
        });
        self.queue_status = "Missing profile fields: email".to_string();
    }

    fn view_text(&self) -> String {
        let mut text = format!(
            "{} {} {} {}",
            self.status, self.error_text, self.queue_status,
            if self.save_available || self.reviewed.is_some() {
                "Nothing is sent until you save."
            } else {
                ""
            }
        );
        if let Some(proposal) = &self.proposal {
            text.push(' ');
            text.push_str(&proposal.title);
            text.push(' ');
            text.push_str(&proposal.follow_up);
        }
        text
    }
}

#[test]
fn prompt_publish_and_readonly_contract() {
    let source = suite("xrm/xrm-automation.js");
    for anchor in [
        "loadXrmAutomation",
        "/api/xrm/",
        "prompts/",
        "Publish version",
        "Version published",
        "Another editor published changes",
        "Only a branch administrator can publish changes",
        "version",
    ] {
        has(&source, anchor, "xrm automation prompt contract");
    }

    let mut editor = PromptModel::new("hunt", 3, "Prompt v3", true);
    assert_eq!(editor.slug, "hunt");
    assert_eq!(editor.body, "Prompt v3");
    assert!(editor.publish_disabled);
    assert!(editor.view_text().contains("Version 3"));

    editor.edit("Prompt v4");
    assert!(!editor.publish_disabled);
    editor.publish();
    let put = &editor.put_requests[0];
    assert_eq!(put.0, "/api/xrm/prompts/hunt");
    assert_eq!(put.1, 3);
    assert_eq!(put.2, "Prompt v4");
    assert!(editor.view_text().contains("Version 4"));
    assert!(editor.view_text().contains("Version published"));

    editor.stale = true;
    editor.edit("Draft v5");
    editor.publish();
    assert_eq!(editor.body, "Draft v5");
    assert!(editor.view_text().contains("Another editor published changes"));

    let mut readonly = PromptModel::new("hunt", 3, "Seed prompt", false);
    assert!(readonly.publish_disabled);
    assert!(readonly.view_text().contains("Only a branch administrator can publish changes"));
}

#[test]
fn harvest_validation_apply_conflict_and_queue_contract() {
    let source = suite("xrm/xrm-automation.js");
    for anchor in [
        "Enter up to 25 public HTTP or HTTPS URLs",
        "Preview harvest",
        "Save and queue",
        "hunt/dry-run",
        "hunt/apply",
        "confirm: true",
        "expected_proposal",
        "Page changed since preview",
        "Scan again",
        "Prepare human review",
        "requires_human",
        "Missing profile fields",
    ] {
        has(&source, anchor, "xrm automation harvest contract");
    }

    let mut invalid = HarvestModel::new(200);
    invalid.preview("javascript:alert(1)");
    assert!(invalid.view_text().contains("Enter up to 25 public HTTP or HTTPS URLs"));

    let mut credentialed = HarvestModel::new(200);
    credentialed.preview("https://user:secret@example.org/contact");
    assert!(!credentialed
        .calls
        .iter()
        .any(|call| call.endpoint == "hunt/dry-run"));

    let mut oversized = HarvestModel::new(200);
    let many: Vec<String> = (0..26)
        .map(|index| format!("https://example.org/p{index}"))
        .collect();
    oversized.preview(&many.join("\n"));
    assert!(oversized.view_text().contains("Enter up to 25 public HTTP or HTTPS URLs"));

    let mut apply = HarvestModel::new(200);
    apply.preview("https://example.org/contact#team");
    let dry = &apply.calls[0];
    assert_eq!(dry.url, "https://example.org/contact");
    assert!(apply.save_available);
    assert!(apply.view_text().contains("Example Org"));
    assert!(apply.view_text().contains("Follow up with Example"));
    assert!(apply.view_text().contains("Nothing is sent"));
    apply.save();
    let posted = &apply.apply_calls[0];
    assert_eq!(posted.endpoint, "hunt/apply");
    assert!(posted.confirm);
    assert_eq!(posted.lane, "lead");
    assert_eq!(posted.expected_title, "Example Org");
    assert!(apply.view_text().contains("Saved to XRM"));
    assert!(!apply.save_available);

    let mut conflict = HarvestModel::new(409);
    conflict.preview("https://example.org/contact");
    conflict.save();
    assert!(conflict.view_text().contains("Page changed since preview"));
    assert!(!conflict.save_available);
    assert!(conflict.scan_again);

    let mut queue = HarvestModel::new(200);
    queue.prepare_human_review("task-1");
    let step = &queue.queue_calls[0];
    assert_eq!(step.endpoint, "/autopilot/step");
    assert_eq!(step.task_id, "task-1");
    assert!(step.requires_human);
    assert!(queue.view_text().contains("Missing profile fields"));
}

#[test]
fn campaign_and_prompt_server_source_contract() {
    let send = server("crates/botmarketing/src/campaign_send.rs");
    has(&send, "\"campaign already sent\"", "a sent campaign is refused again");
    has(
        &send,
        "marketing_campaigns::status.eq(\"draft\")",
        "claim happens before external effect (status draft)",
    );
    has(
        &send,
        "sent_at.is_null()",
        "claim happens before external effect (sent_at)",
    );
    has(
        &send,
        "\"campaign approval required\"",
        "unapproved drafts cannot be sent",
    );
    has(&send, "approval_is_backed", "send requires a backed decision");
    has(&send, "approved_for", "send requires a backed decision for audience");

    let approval = server("crates/botmarketing/src/campaign_approval.rs");
    has(&approval, "\"requested_by\"", "approval records requester");
    has(&approval, "\"decided_by\"", "approval records decider");
    has(&approval, "\"decided_at\"", "approval records decision time");
    has(&approval, "actor == \"unknown\"", "unknown actor cannot approve");
    has(
        &approval,
        "pub(crate) fn approved_for",
        "reviewed audience fingerprint is part of approval",
    );

    let audience = server("crates/botmarketing/src/campaign_audience.rs");
    has(&audience, "fn fingerprint(", "audience fingerprint function");
    has(&audience, "contacts", "audience fingerprint binds recipients");

    let prompts = server("crates/botxrm/src/forms/api_hunt.rs");
    has(
        &prompts,
        "format!(\"{branch}:{slug}\")",
        "branch prompt versions use branch-scoped key",
    );
    has(
        &prompts,
        "prompts::load_active(db, &key)",
        "active prompt lookup uses branch key",
    );
    has(&prompts, "if !viewer.is_admin", "only branch admin publishes prompts");
    has(
        &prompts,
        "current.version != edit.version",
        "stale prompt edits conflict instead of overwrite",
    );
    has_ci(&prompts, "prompt", "prompt source exists");
}
