//! Shared value types for the pure Rust docs-model port (#2423).

use serde_json::Value;

pub const BLOCK_TYPES: [&str; 8] = [
    "paragraph",
    "heading",
    "list",
    "table",
    "image",
    "footnote-reference",
    "page-break",
    "section-break",
];

pub const MARK_TYPES: [&str; 7] = [
    "bold", "italic", "underline", "strike", "code", "link", "field",
];

pub const MODEL_MODULES: [&str; 7] = [
    "docs/modules/68_model_state.js",
    "docs/modules/69_model_schema.js",
    "docs/modules/70_model_ops.js",
    "docs/modules/71_model_projections.js",
    "docs/modules/72_model_dialog.js",
    "docs/modules/73_model_inspector.js",
    "docs/modules/74_model_init.js",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: String,
    pub value: Option<String>,
}

impl Mark {
    pub fn new(kind: &str) -> Self {
        Mark { kind: kind.to_string(), value: None }
    }

    pub fn with_value(kind: &str, value: &str) -> Self {
        Mark { kind: kind.to_string(), value: Some(value.to_string()) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub id: String,
    pub text: String,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: String,
    pub kind: String,
    pub spans: Vec<Span>,
    pub attrs: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub id: String,
    pub block_id: String,
    pub text: String,
    pub author: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub schema_version: i64,
    pub blocks: Vec<Block>,
    pub comments: Vec<Comment>,
}

impl Default for Doc {
    fn default() -> Self {
        Doc { schema_version: 0, blocks: Vec::new(), comments: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub block_id: Option<String>,
    pub offset: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FocusResult {
    pub action: String,
    pub index: Option<usize>,
    pub key: Option<String>,
}

pub fn focus_move(keys: &[&str], current: Option<&str>, key: &str, shift: bool) -> FocusResult {
    if key == "Escape" {
        return FocusResult { action: "close".into(), index: None, key: None };
    }
    if key != "Tab" || keys.is_empty() {
        return FocusResult { action: "none".into(), index: None, key: None };
    }
    let mut index = 0usize;
    for (at, item) in keys.iter().enumerate() {
        if Some(*item) == current {
            index = at;
            break;
        }
    }
    let next = if shift {
        (index + keys.len() - 1) % keys.len()
    } else {
        (index + 1) % keys.len()
    };
    FocusResult {
        action: "focus".into(),
        index: Some(next),
        key: Some(keys[next].to_string()),
    }
}

pub fn fresh_uid(counter: &mut u64, prefix: &str) -> String {
    *counter += 1;
    format!("{prefix}-{:012}", *counter)
}

pub fn index_of(doc: &Doc, id: &str) -> Option<usize> {
    doc.blocks.iter().position(|block| block.id == id)
}

pub fn find_block<'a>(doc: &'a Doc, id: &str) -> Option<&'a Block> {
    doc.blocks.iter().find(|block| block.id == id)
}

pub fn plain_text(block: &Block) -> String {
    let mut out = String::new();
    for span in &block.spans {
        out.push_str(&span.text);
    }
    out
}

