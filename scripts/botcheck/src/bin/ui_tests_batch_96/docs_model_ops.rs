//! Document/operation state machine for the docs-model port (#2423).

use super::docs_model_apply::{apply_to_doc, cell_text, inverse_for};
use super::docs_model_json::{doc_to_json, validate_doc};
use super::docs_model_types::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Insert { after_id: Option<String>, block: Block },
    Paste { after_id: Option<String>, blocks: Vec<Block> },
    Delete { ids: Vec<String> },
    RestoreMany { after_id: Option<String>, blocks: Vec<Block> },
    Replace { id: String, block: Block },
    Format { span_ids: Vec<String>, mark: Mark },
    Unformat { span_ids: Vec<String>, mark: Mark },
    Move { id: String, before_id: Option<String> },
    Table { block_id: String, row: usize, col: usize, text: String },
    Comment { comment: Comment },
    Uncomment { id: String },
    Split { id: String, offset: usize, right_id: String, tail_span_id: String },
    Merge { id: String, with_id: String },
}

impl Command {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Command::Insert { .. } => "insert",
            Command::Paste { .. } => "paste",
            Command::Delete { .. } => "delete",
            Command::RestoreMany { .. } => "restore-many",
            Command::Replace { .. } => "replace",
            Command::Format { .. } => "format",
            Command::Unformat { .. } => "unformat",
            Command::Move { .. } => "move",
            Command::Table { .. } => "table",
            Command::Comment { .. } => "comment",
            Command::Uncomment { .. } => "uncomment",
            Command::Split { .. } => "split",
            Command::Merge { .. } => "merge",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub seq: u64,
    pub author: String,
    pub timestamp: i64,
    pub kind: String,
    pub command: Command,
    pub inverse: Command,
}

#[derive(Clone, Debug)]
pub struct State {
    pub doc: Doc,
    pub ops: Vec<LogEntry>,
    pub undo: BTreeMap<String, Vec<u64>>,
    pub redo: BTreeMap<String, Vec<u64>>,
    pub authors: Vec<String>,
    pub current_author: String,
    pub selection: Selection,
}

pub struct Model {
    pub state: State,
    pub uid_counter: u64,
    pub clock: i64,
    pub store: BTreeMap<String, String>,
    pub gb_calls: usize,
    pub doc_id: String,
}

impl Model {
    pub fn new() -> Self {
        let mut model = Model {
            state: State {
                doc: Doc::default(),
                ops: Vec::new(),
                undo: BTreeMap::new(),
                redo: BTreeMap::new(),
                authors: vec!["You".to_string()],
                current_author: "You".to_string(),
                selection: Selection { block_id: None, offset: 0 },
            },
            uid_counter: 0,
            clock: 1700000000000,
            store: BTreeMap::new(),
            gb_calls: 0,
            doc_id: "current".to_string(),
        };
        model.ensure_doc();
        model
    }

    pub fn uid(&mut self, prefix: &str) -> String {
        fresh_uid(&mut self.uid_counter, prefix)
    }

    pub fn create_span(&mut self, text: &str, marks: Vec<Mark>, id: &str) -> Span {
        let span_id = if id.is_empty() { self.uid("s") } else { id.to_string() };
        Span { id: span_id, text: text.to_string(), marks }
    }

    pub fn create_block(&mut self, kind: &str, text: &str, id: &str) -> Block {
        let actual_kind = if BLOCK_TYPES.contains(&kind) { kind } else { "paragraph" };
        let block_id = if id.is_empty() { self.uid("b") } else { id.to_string() };
        let span = self.create_span(text, Vec::new(), "");
        let attrs = if actual_kind == "table" {
            json!({"rows": 1, "cols": 1, "cells": {}})
        } else {
            json!({})
        };
        Block { id: block_id, kind: actual_kind.to_string(), spans: vec![span], attrs }
    }

    pub fn create_comment(&mut self, block_id: &str, text: &str, author: &str, id: &str) -> Comment {
        let comment_id = if id.is_empty() { self.uid("c") } else { id.to_string() };
        Comment {
            id: comment_id,
            block_id: block_id.to_string(),
            text: text.to_string(),
            author: author.to_string(),
            created_at: self.clock,
        }
    }

    pub fn create_doc(&mut self) -> Doc {
        let span = self.create_span("", Vec::new(), "");
        let block_id = self.uid("b");
        let root = Block {
            id: block_id,
            kind: "paragraph".to_string(),
            spans: vec![span],
            attrs: json!({}),
        };
        Doc { schema_version: 1, blocks: vec![root], comments: Vec::new() }
    }

    pub fn ensure_doc(&mut self) {
        let (ok, _) = validate_doc(&self.state.doc);
        if !ok {
            let fresh = self.create_doc();
            self.state.doc = fresh;
        }
    }

    pub fn get_doc(&self) -> Doc {
        self.state.doc.clone()
    }

    pub fn validate_doc(&self, doc: &Doc) -> (bool, Vec<String>) {
        validate_doc(doc)
    }

    pub fn set_selection(&mut self, block_id: Option<&str>, offset: i64) {
        self.state.selection = Selection {
            block_id: block_id.map(|value| value.to_string()),
            offset: offset.max(0),
        };
    }

    pub fn local_note(&mut self) -> String {
        self.gb_calls += 1;
        "Synced with the server".to_string()
    }

    pub fn remember_author(&mut self, name: &str) {
        let author = if name.is_empty() { "You".to_string() } else { name.to_string() };
        if !self.state.authors.iter().any(|item| item == &author) {
            self.state.authors.push(author.clone());
        }
        self.state.undo.entry(author.clone()).or_insert_with(Vec::new);
        self.state.redo.entry(author).or_insert_with(Vec::new);
    }

    pub fn dispatch(&mut self, command: Command, author: &str) -> LogEntry {
        let inverse = inverse_for(&self.state.doc, &command);
        let seq = self.state.ops.len() as u64 + 1;
        let entry = LogEntry {
            seq,
            author: author.to_string(),
            timestamp: self.clock,
            kind: command.kind_name().to_string(),
            command: command.clone(),
            inverse,
        };
        self.remember_author(author);
        self.apply_command(&command);
        self.state.ops.push(entry.clone());
        match self.state.undo.get_mut(author) {
            Some(stack) => stack.push(seq),
            None => {
                self.state.undo.insert(author.to_string(), vec![seq]);
            }
        }
        self.state.redo.insert(author.to_string(), Vec::new());
        entry
    }

    pub fn insert(&mut self, after_id: Option<&str>, block: Block, author: &str) -> LogEntry {
        let after = after_id.map(|value| value.to_string());
        self.dispatch(Command::Insert { after_id: after, block }, author)
    }

    pub fn paste(&mut self, after_id: Option<&str>, blocks: Vec<Block>, author: &str) -> LogEntry {
        let after = after_id.map(|value| value.to_string());
        self.dispatch(Command::Paste { after_id: after, blocks }, author)
    }

    pub fn delete(&mut self, ids: Vec<String>, author: &str) -> LogEntry {
        self.dispatch(Command::Delete { ids }, author)
    }

    pub fn format(&mut self, span_ids: Vec<String>, mark: Mark, author: &str) -> LogEntry {
        self.dispatch(Command::Format { span_ids, mark }, author)
    }

    pub fn unformat(&mut self, span_ids: Vec<String>, mark: Mark, author: &str) -> LogEntry {
        self.dispatch(Command::Unformat { span_ids, mark }, author)
    }

    pub fn move_block(&mut self, id: &str, before: Option<&str>, author: &str) -> LogEntry {
        let before_id = before.map(|value| value.to_string());
        self.dispatch(Command::Move { id: id.to_string(), before_id }, author)
    }

    pub fn table(&mut self, block_id: &str, row: usize, col: usize, text: &str, author: &str) -> LogEntry {
        self.dispatch(
            Command::Table { block_id: block_id.to_string(), row, col, text: text.to_string() },
            author,
        )
    }

    pub fn comment(&mut self, comment: Comment, author: &str) -> LogEntry {
        self.dispatch(Command::Comment { comment }, author)
    }

    pub fn uncomment(&mut self, id: &str, author: &str) -> LogEntry {
        self.dispatch(Command::Uncomment { id: id.to_string() }, author)
    }

    pub fn replace(&mut self, id: &str, block: Block, author: &str) -> LogEntry {
        self.dispatch(Command::Replace { id: id.to_string(), block }, author)
    }

    pub fn split(&mut self, id: &str, offset: usize, right_id: &str, tail: &str, author: &str) -> LogEntry {
        self.dispatch(
            Command::Split {
                id: id.to_string(),
                offset,
                right_id: right_id.to_string(),
                tail_span_id: tail.to_string(),
            },
            author,
        )
    }

    pub fn merge(&mut self, id: &str, with_id: &str, author: &str) -> LogEntry {
        self.dispatch(
            Command::Merge { id: id.to_string(), with_id: with_id.to_string() },
            author,
        )
    }

    pub fn undo(&mut self, author: Option<&str>) -> Option<LogEntry> {
        let name = match author {
            Some(value) => value.to_string(),
            None => self.state.current_author.clone(),
        };
        self.remember_author(&name);
        let seq = match self.state.undo.get_mut(&name) {
            Some(stack) => match stack.pop() {
                Some(value) => value,
                None => return None,
            },
            None => return None,
        };
        let entry = self.find_op(seq)?;
        self.apply_command(&entry.inverse);
        match self.state.redo.get_mut(&name) {
            Some(stack) => stack.push(seq),
            None => {
                self.state.redo.insert(name, vec![seq]);
            }
        }
        Some(entry)
    }

    pub fn redo(&mut self, author: Option<&str>) -> Option<LogEntry> {
        let name = match author {
            Some(value) => value.to_string(),
            None => self.state.current_author.clone(),
        };
        self.remember_author(&name);
        let seq = match self.state.redo.get_mut(&name) {
            Some(stack) => match stack.pop() {
                Some(value) => value,
                None => return None,
            },
            None => return None,
        };
        let entry = self.find_op(seq)?;
        self.apply_command(&entry.command);
        match self.state.undo.get_mut(&name) {
            Some(stack) => stack.push(seq),
            None => {
                self.state.undo.insert(name, vec![seq]);
            }
        }
        Some(entry)
    }

    pub fn find_op(&self, seq: u64) -> Option<LogEntry> {
        self.state.ops.iter().find(|op| op.seq == seq).cloned()
    }

    pub fn history(&self) -> Vec<LogEntry> {
        self.state.ops.clone()
    }

    pub fn undo_depth(&self, author: &str) -> usize {
        match self.state.undo.get(author) {
            Some(stack) => stack.len(),
            None => 0,
        }
    }

    pub fn redo_depth(&self, author: &str) -> usize {
        match self.state.redo.get(author) {
            Some(stack) => stack.len(),
            None => 0,
        }
    }

    pub fn load_state(&mut self) {
        self.ensure_doc();
    }

    pub fn persist(&mut self) {
        let key = format!("docs2423:{}:state", self.doc_id);
        let ops: Vec<Value> = self
            .state
            .ops
            .iter()
            .map(|op| json!({"seq": op.seq, "author": op.author, "type": op.kind}))
            .collect();
        let payload = json!({
            "doc": doc_to_json(&self.state.doc),
            "ops": ops,
            "authors": self.state.authors.clone(),
            "currentAuthor": self.state.current_author.clone()
        });
        self.store.insert(key, payload.to_string());
    }

    pub fn preview_replace_inverse(
        &self,
        doc: &Doc,
        id: &str,
        replacement_id: &str,
    ) -> Option<Command> {
        let original = find_block(doc, id)?;
        Some(Command::Replace { id: replacement_id.to_string(), block: original.clone() })
    }

    pub fn normalize_paste(&mut self, text: &str) -> Vec<Block> {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut blocks: Vec<Block> = Vec::new();
        let mut buffer: Vec<String> = Vec::new();
        let flush = |model: &mut Model, blocks: &mut Vec<Block>, buffer: &mut Vec<String>| {
            if !buffer.is_empty() {
                let joined = buffer.join(" ");
                blocks.push(model.create_block("paragraph", &joined, ""));
                buffer.clear();
            }
        };
        for raw in normalized.split('\n') {
            let line = raw.trim();
            if line.is_empty() {
                flush(self, &mut blocks, &mut buffer);
                continue;
            }
            if let Some(rest) = line.strip_prefix("# ") {
                flush(self, &mut blocks, &mut buffer);
                blocks.push(self.create_block("heading", rest, ""));
                continue;
            }
            if let Some(rest) = line.strip_prefix("- ") {
                flush(self, &mut blocks, &mut buffer);
                blocks.push(self.create_block("list", rest, ""));
                continue;
            }
            if let Some(rest) = line.strip_prefix("* ") {
                flush(self, &mut blocks, &mut buffer);
                blocks.push(self.create_block("list", rest, ""));
                continue;
            }
            buffer.push(line.to_string());
        }
        flush(self, &mut blocks, &mut buffer);
        if blocks.is_empty() {
            blocks.push(self.create_block("paragraph", "", ""));
        }
        blocks
    }

    pub fn apply_command(&mut self, command: &Command) {
        apply_to_doc(&mut self.state.doc, command, &mut self.uid_counter);
    }

    pub fn cell(&self, block_id: &str, row: usize, col: usize) -> String {
        cell_text(&self.state.doc, block_id, row, col)
    }
}
