//! Shared types and helpers for the Rust port of the Docs review modules.

use serde_json::Value;
use std::collections::BTreeMap;

pub const PREFIX: &str = "docs2425:";
pub const ME: &str = "You";
pub const VIEW_MODES: &[&str] = &["all", "simple", "none", "original", "final"];
pub const ROLES: &[&str] = &["owner", "editor", "commenter", "viewer"];
pub const MODE_LABELS: &[(&str, &str, &str)] = &[
    ("all", "docs-review-mode-all", "All markup"),
    ("simple", "docs-review-mode-simple", "Simple markup"),
    ("none", "docs-review-mode-none", "No markup"),
    ("original", "docs-review-mode-original", "Original"),
    ("final", "docs-review-mode-final", "Final"),
];
pub const PERMISSION_CAPABILITIES: &[&str] =
    &["edit", "suggest", "comment", "review", "signoff", "manage"];

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub id: String,
    pub author: String,
    pub time: String,
    pub kind: String,
    pub before: String,
    pub after: String,
    pub anchor_id: String,
    pub offset: i64,
    pub status: String,
    pub suggest_only: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub id: String,
    pub author: String,
    pub time: String,
    pub text: String,
    pub mentions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    pub id: String,
    pub anchor_id: String,
    pub offset: i64,
    pub quote: String,
    pub first_text: String,
    pub author: String,
    pub time: String,
    pub status: String,
    pub mentions: Vec<String>,
    pub replies: Vec<Reply>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RedlineOp {
    pub id: Option<String>,
    pub kind: String,
    pub text: String,
    pub status: Option<String>,
    pub author: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub anchor_id: String,
    pub offset: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub anchor_id: String,
    pub at: i64,
    pub delta: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuthorCounts {
    pub open: usize,
    pub accepted: usize,
    pub rejected: usize,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dashboard {
    pub by_author: BTreeMap<String, AuthorCounts>,
    pub total_open: usize,
    pub unresolved_threads: usize,
    pub time_in_review_minutes: i64,
    pub sign_off: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Balloon {
    pub id: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Margin {
    pub aria_key: String,
    pub balloons: Vec<Balloon>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MentionChip {
    pub mention: String,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct ChangeInput {
    pub id: Option<String>,
    pub author: Option<String>,
    pub kind: Option<String>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub anchor_id: Option<String>,
    pub offset: Option<i64>,
    pub suggest_only: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ThreadInput {
    pub id: Option<String>,
    pub anchor_id: Option<String>,
    pub offset: Option<i64>,
    pub quote: Option<String>,
    pub text: Option<String>,
    pub first_text: Option<Value>,
    pub author: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ReplyInput {
    pub author: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProposalResult {
    pub recorded: bool,
    pub blocked: bool,
    pub applied: bool,
    pub change: Option<Change>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FocusMove {
    Close,
    Focus { index: usize, key: String },
    None,
}

#[derive(Clone, Debug)]
pub(crate) enum UndoEntry {
    Item { collection: String, id: String, prev_status: String },
    Thread { id: String, prev_status: String },
    Bulk { collection: String, prev_statuses: BTreeMap<String, String> },
    Signoff { prev_status: String },
}

#[derive(Clone, Debug)]
pub struct ReviewState {
    pub changes: Vec<Change>,
    pub threads: Vec<Thread>,
    pub redlines: Vec<RedlineOp>,
    pub view_mode: String,
    pub suggestion_mode: bool,
    pub protect_mode: bool,
    pub sign_off: String,
    pub review_started_at: i64,
    pub role: String,
    pub current_user: String,
    pub(crate) undo_stack: Vec<UndoEntry>,
}

#[derive(Clone, Debug)]
pub struct ReviewModel {
    pub state: ReviewState,
    pub storage: BTreeMap<String, String>,
    pub uid_counter: usize,
    pub now_ms: i64,
    pub doc_id: String,
    pub article_classes: Vec<String>,
    pub status_text: String,
    pub anchor_marks: BTreeMap<String, String>,
    pub margins: Vec<Margin>,
}

pub(crate) fn fixed_time() -> String {
    "2023-11-14T22:13:20.000Z".to_string()
}

pub(crate) fn stringify(value: Option<Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text,
        Some(other) => other.to_string(),
    }
}

pub(crate) fn push_redline_op(ops: &mut Vec<RedlineOp>, kind: &str, text: &str) {
    if let Some(last) = ops.last_mut() {
        if last.kind == kind && last.id.is_none() {
            last.text.push('\n');
            last.text.push_str(text);
            return;
        }
    }
    ops.push(RedlineOp {
        id: None,
        kind: kind.to_string(),
        text: text.to_string(),
        status: None,
        author: None,
    });
}

pub(crate) fn split_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split('\n') {
        let line = match part.strip_suffix('\r') {
            Some(trimmed) => trimmed,
            None => part,
        };
        out.push(line.to_string());
    }
    out
}
