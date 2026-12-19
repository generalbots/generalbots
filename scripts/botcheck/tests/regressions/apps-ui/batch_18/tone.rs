//! Rust port of #3485 reviewable tone rewrite state machine and fixtures.

use serde_json::{json, Value};

use super::support::{escape_html, load};

#[derive(Debug, Clone)]
pub struct Capabilities {
    pub tone_edits: bool,
    pub tracking: bool,
    pub notifications: bool,
}

#[derive(Debug, Clone)]
pub struct ToneOptions {
    pub capabilities_status: u16,
    pub capabilities: Capabilities,
    pub refine_status: u16,
    pub refine_body: Option<Value>,
    pub reject: bool,
}

impl Default for ToneOptions {
    fn default() -> Self {
        Self {
            capabilities_status: 200,
            capabilities: Capabilities {
                tone_edits: true,
                tracking: true,
                notifications: true,
            },
            refine_status: 200,
            refine_body: Some(json!({
                "after": "<p>Hi team</p>",
                "diff": [
                    { "kind": "delete", "text": "Hello" },
                    { "kind": "insert", "text": "Hi" },
                ],
                "protected": [{ "kind": "link", "count": 1 }],
                "used_ai": true,
                "draft_version": "v2",
            })),
            reject: false,
        }
    }
}

#[derive(Debug, Clone)]
struct Request {
    url: String,
    method: String,
    body: Option<Value>,
}

#[derive(Debug, Clone)]
struct Pending {
    after: String,
    snapshot: String,
    scope: String,
    version: Option<Value>,
}

#[derive(Debug)]
pub struct ToneUi {
    options: ToneOptions,
    seen: Vec<Request>,
    statuses: Vec<String>,
    modal_opened: usize,
    modal_closed: usize,
    pending: Option<Pending>,
    undo: Option<String>,
    busy: bool,
    pub tone_bar_hidden: bool,
    pub track_disabled: bool,
    pub track_checked: bool,
    track_capability: String,
    pub disclosure_disabled: bool,
    disclosure_checked: bool,
    disclosure_capability: String,
    pub notify_disabled: bool,
    notify_checked: bool,
    notify_capability: String,
    pub body_html: String,
    pub tone_value: String,
    pub before_html: String,
    pub after_html: String,
    pub protected_text: String,
    pub source_text: String,
    pub notice_text: String,
    pub notice_children: Vec<String>,
    pub confirm_hidden: bool,
    pub confirm_input_checked: bool,
    pub continue_button_hidden: bool,
    pub apply_disabled: bool,
    pub undo_disabled: bool,
}

impl ToneUi {
    pub fn boot(options: ToneOptions) -> Self {
        let mut ui = Self {
            options,
            seen: Vec::new(),
            statuses: Vec::new(),
            modal_opened: 0,
            modal_closed: 0,
            pending: None,
            undo: None,
            busy: false,
            tone_bar_hidden: false,
            track_disabled: false,
            track_checked: false,
            track_capability: "0".to_string(),
            disclosure_disabled: false,
            disclosure_checked: false,
            disclosure_capability: "0".to_string(),
            notify_disabled: false,
            notify_checked: false,
            notify_capability: "0".to_string(),
            body_html: String::new(),
            tone_value: "warm".to_string(),
            before_html: String::new(),
            after_html: String::new(),
            protected_text: String::new(),
            source_text: String::new(),
            notice_text: String::new(),
            notice_children: Vec::new(),
            confirm_hidden: false,
            confirm_input_checked: false,
            continue_button_hidden: false,
            apply_disabled: false,
            undo_disabled: false,
        };
        let capabilities = if (200..300).contains(&ui.options.capabilities_status) {
            ui.options.capabilities.clone()
        } else {
            Capabilities { tone_edits: false, tracking: false, notifications: false }
        };
        ui.apply_capabilities(&capabilities);
        ui
    }

    fn apply_capabilities(&mut self, capabilities: &Capabilities) {
        self.tone_bar_hidden = !capabilities.tone_edits;
        self.track_disabled = !capabilities.tracking;
        self.track_capability = if capabilities.tracking { "1" } else { "0" }.to_string();
        if !capabilities.tracking {
            self.track_checked = false;
        }
        self.disclosure_disabled = !capabilities.tracking;
        self.disclosure_capability = if capabilities.tracking { "1" } else { "0" }.to_string();
        let can_notify = capabilities.notifications && capabilities.tracking;
        self.notify_capability = if can_notify { "1" } else { "0" }.to_string();
        self.sync_tracking_followers();
    }

    fn sync_tracking_followers(&mut self) {
        let opted_in = self.track_checked;
        self.disclosure_disabled = !opted_in || self.disclosure_capability == "0";
        if !opted_in {
            self.disclosure_checked = false;
        }
        self.notify_disabled = !opted_in || self.notify_capability == "0";
        if !opted_in {
            self.notify_checked = false;
        }
    }

    pub fn set_tracking_checked(&mut self, checked: bool) {
        self.track_checked = checked;
        self.sync_tracking_followers();
    }

    fn notice(&mut self, message: &str) {
        self.notice_text = message.to_string();
        self.notice_children.clear();
    }

    fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        self.apply_disabled = busy;
    }

    fn open_modal(&mut self) {
        self.modal_opened += 1;
    }

    fn close_modal(&mut self) {
        self.modal_closed += 1;
    }

    fn status(&mut self, message: &str) {
        self.statuses.push(message.to_string());
    }

    pub fn review(&mut self) {
        if self.busy {
            return;
        }
        self.confirm_hidden = true;
        self.confirm_input_checked = false;
        self.request_rewrite(false);
    }

    pub fn confirm_sensitive(&mut self) {
        if !self.confirm_input_checked {
            self.notice("Tick the confirmation to continue.");
            return;
        }
        self.request_rewrite(true);
    }

    fn request_rewrite(&mut self, confirm_sensitive: bool) {
        let draft = self.body_html.clone();
        let payload = json!({
            "draft": draft,
            "tone": self.tone_value.clone(),
            "scope": "newest",
            "confirm_sensitive": confirm_sensitive,
        });
        self.pending = Some(Pending {
            after: String::new(),
            snapshot: self.body_html.clone(),
            scope: "newest".to_string(),
            version: None,
        });
        self.set_busy(true);
        self.notice("Preparing the comparison…");
        self.seen.push(Request {
            url: "/api/email/refine-draft".to_string(),
            method: "POST".to_string(),
            body: Some(payload),
        });
        if self.options.reject {
            self.notice("The rewrite could not be prepared. Your draft is unchanged; try again.");
            self.open_modal();
        } else if self.options.refine_status == 422 {
            self.confirm_hidden = false;
            self.continue_button_hidden = false;
            self.notice(
                "This draft may contain sensitive material. Confirm before it is sent to the AI provider.",
            );
            self.open_modal();
        } else if self.options.refine_status == 403 {
            self.notice("Tone edits are switched off for this organisation.");
            self.open_modal();
        } else if (200..300).contains(&self.options.refine_status) {
            let result = self.options.refine_body.clone().unwrap_or(Value::Null);
            self.render(&result);
        } else {
            self.notice("The rewrite could not be prepared. Your draft is unchanged; try again.");
            self.open_modal();
        }
        self.set_busy(false);
    }

    fn render(&mut self, result: &Value) {
        let after = result.get("after").and_then(Value::as_str).unwrap_or("");
        if after.is_empty() {
            self.notice("There was nothing to rewrite.");
            self.open_modal();
            return;
        }
        if let Some(pending) = &mut self.pending {
            pending.after = after.to_string();
            pending.version = result.get("draft_version").cloned();
        }
        let diff = result
            .get("diff")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.before_html = diff_html(&diff, "before");
        self.after_html = diff_html(&diff, "after");
        let protected = result
            .get("protected")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let parts: Vec<String> = protected
            .iter()
            .filter_map(|row| {
                let kind = row.get("kind").and_then(Value::as_str)?;
                let count = row.get("count").and_then(Value::as_i64)?;
                Some(format!("{kind} ×{count}"))
            })
            .collect();
        self.protected_text = if parts.is_empty() {
            "Nothing needed protection in this draft.".to_string()
        } else {
            format!("Kept unchanged:  {}", parts.join(", "))
        };
        let used_ai = result
            .get("used_ai")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.source_text = if used_ai {
            "Written by the AI assistant — review before applying.".to_string()
        } else {
            "Built from your text without an AI provider.".to_string()
        };
        let unchanged = result
            .get("unchanged")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if unchanged {
            self.notice("The rewrite is identical to the draft.");
        } else {
            self.notice("");
        }
        self.open_modal();
    }

    pub fn apply(&mut self) {
        if self.pending.is_none() || self.busy {
            return;
        }
        let (snapshot, safe) = match self.pending.as_ref() {
            Some(pending) => (pending.snapshot.clone(), pending.after.clone()),
            None => return,
        };
        if self.body_html != snapshot {
            self.notice(
                "Your draft changed while the rewrite was prepared. The newer text is kept — run the comparison again.",
            );
            self.notice_children.push("Compare again".to_string());
            return;
        }
        self.undo = Some(self.body_html.clone());
        self.body_html = safe;
        self.undo_disabled = false;
        self.close_modal();
        self.status("Rewrite applied. You can still undo it.");
    }

    pub fn undo(&mut self) {
        let previous = match self.undo.take() {
            Some(previous) => previous,
            None => return,
        };
        self.body_html = previous;
        self.undo_disabled = true;
        self.notice("The previous text was restored.");
    }

    pub fn discard(&mut self) {
        self.close_modal();
        self.status("Rewrite discarded. The draft is unchanged.");
    }
}

fn diff_html(ops: &[Value], side: &str) -> String {
    ops.iter()
        .filter(|op| {
            let kind = op.get("kind").and_then(Value::as_str).unwrap_or("");
            if side == "before" { kind != "insert" } else { kind != "delete" }
        })
        .map(|op| {
            let kind = op.get("kind").and_then(Value::as_str).unwrap_or("");
            let text = op.get("text").and_then(Value::as_str).unwrap_or("");
            let tag = if kind == "insert" && side == "after" {
                "ins"
            } else if kind == "delete" && side == "before" {
                "del"
            } else {
                "span"
            };
            format!("<{tag}>{}</{tag}>", escape_html(text))
        })
        .collect::<Vec<_>>()
        .join("")
}

#[cfg(test)]
#[path = "tone/tests.rs"]
mod tests;
