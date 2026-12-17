//! Change, thread, anchor and mention operations for the Docs review model.

use super::review_types::*;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

impl ReviewModel {
    pub(crate) fn snapshot(&mut self, entry: UndoEntry) {
        self.state.undo_stack.push(entry);
        if self.state.undo_stack.len() > 20 {
            self.state.undo_stack.remove(0);
        }
        self.persist();
    }

    pub fn add_change(&mut self, input: ChangeInput) -> Change {
        let id = match input.id {
            Some(value) => value,
            None => self.uid("chg"),
        };
        let author = match input.author {
            Some(value) => value,
            None => self.me(),
        };
        let kind = match input.kind.as_deref() {
            Some(value) if matches!(value, "insert" | "delete" | "format") => value.to_string(),
            _ => "insert".to_string(),
        };
        let change = Change {
            id,
            author,
            time: fixed_time(),
            kind,
            before: stringify(input.before),
            after: stringify(input.after),
            anchor_id: input.anchor_id.unwrap_or_default(),
            offset: input.offset.unwrap_or(0),
            status: "open".to_string(),
            suggest_only: input.suggest_only,
        };
        self.state.changes.push(change.clone());
        self.persist();
        change
    }

    pub fn get_change(&self, id: &str) -> Option<&Change> {
        self.state.changes.iter().find(|change| change.id == id)
    }

    fn decide_change(&mut self, id: &str, reject: bool) -> bool {
        let index = match self.state.changes.iter().position(|c| c.id == id) {
            Some(index) => index,
            None => return false,
        };
        if self.state.changes[index].status != "open" {
            return false;
        }
        let prev_status = self.state.changes[index].status.clone();
        self.snapshot(UndoEntry::Item {
            collection: "changes".to_string(),
            id: id.to_string(),
            prev_status,
        });
        self.state.changes[index].status = if reject { "rejected" } else { "accepted" }.to_string();
        self.persist();
        true
    }

    pub fn accept_change(&mut self, id: &str) -> bool {
        self.decide_change(id, false)
    }

    pub fn reject_change(&mut self, id: &str) -> bool {
        self.decide_change(id, true)
    }

    pub fn undo(&mut self) -> bool {
        let entry = match self.state.undo_stack.pop() {
            Some(entry) => entry,
            None => return false,
        };
        match entry {
            UndoEntry::Item { collection, id, prev_status } => {
                if collection == "redlines" {
                    if let Some(op) = self
                        .state
                        .redlines
                        .iter_mut()
                        .find(|op| op.id.as_deref() == Some(id.as_str()))
                    {
                        op.status = Some(prev_status);
                    }
                } else if let Some(change) = self.state.changes.iter_mut().find(|c| c.id == id) {
                    change.status = prev_status;
                }
            }
            UndoEntry::Thread { id, prev_status } => {
                if let Some(thread) = self.state.threads.iter_mut().find(|t| t.id == id) {
                    thread.status = prev_status;
                }
            }
            UndoEntry::Bulk { collection, prev_statuses } => {
                if collection == "redlines" {
                    for op in self.state.redlines.iter_mut() {
                        let id = match op.id.as_deref() {
                            Some(value) => value,
                            None => continue,
                        };
                        if let Some(prev) = prev_statuses.get(id) {
                            op.status = Some(prev.clone());
                        }
                    }
                } else {
                    for change in self.state.changes.iter_mut() {
                        if let Some(prev) = prev_statuses.get(&change.id) {
                            change.status = prev.clone();
                        }
                    }
                }
            }
            UndoEntry::Signoff { prev_status } => {
                self.state.sign_off = prev_status;
            }
        }
        self.persist();
        true
    }

    pub fn accept_by_author(&mut self, author: &str) -> usize {
        self.decide_by_author(author, false)
    }

    pub fn reject_by_author(&mut self, author: &str) -> usize {
        self.decide_by_author(author, true)
    }

    fn decide_by_author(&mut self, author: &str, reject: bool) -> usize {
        let mut prev = BTreeMap::new();
        let mut count = 0usize;
        for change in self.state.changes.iter_mut() {
            if change.status == "open" && change.author == author {
                prev.insert(change.id.clone(), change.status.clone());
                change.status = if reject { "rejected" } else { "accepted" }.to_string();
                count += 1;
            }
        }
        if count == 0 {
            return 0;
        }
        self.snapshot(UndoEntry::Bulk {
            collection: "changes".to_string(),
            prev_statuses: prev,
        });
        self.persist();
        count
    }

    pub fn change_authors(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        for change in &self.state.changes {
            seen.insert(change.author.clone());
        }
        seen.into_iter().collect()
    }

    pub fn adjust_anchor(anchor: &Anchor, edits: &[Edit]) -> Anchor {
        let mut offset = anchor.offset;
        for edit in edits {
            if edit.anchor_id != anchor.anchor_id {
                continue;
            }
            if edit.at <= offset {
                offset = (offset + edit.delta).max(0);
            }
        }
        Anchor {
            anchor_id: anchor.anchor_id.clone(),
            offset,
        }
    }

    pub fn mentions(text: &str) -> Vec<String> {
        let rx = match Regex::new(r"@[\w.-]+") {
            Ok(rx) => rx,
            Err(_) => return Vec::new(),
        };
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for found in rx.find_iter(text) {
            let token = found.as_str();
            let name = &token[1..];
            if seen.insert(name.to_string()) {
                out.push(name.to_string());
            }
        }
        out
    }

    pub fn add_thread(&mut self, input: ThreadInput) -> Thread {
        let text = input.text.unwrap_or_default();
        let mentions = Self::mentions(&text);
        let id = match input.id {
            Some(value) => value,
            None => self.uid("thr"),
        };
        let author = match input.author {
            Some(value) => value,
            None => self.me(),
        };
        let first_text = match input.first_text {
            None | Some(Value::Null) => text.clone(),
            Some(Value::String(value)) => value,
            Some(other) => other.to_string(),
        };
        let thread = Thread {
            id,
            anchor_id: input.anchor_id.unwrap_or_default(),
            offset: input.offset.unwrap_or(0),
            quote: input.quote.unwrap_or_default(),
            first_text,
            author,
            time: fixed_time(),
            status: "open".to_string(),
            mentions,
            replies: Vec::new(),
        };
        self.state.threads.push(thread.clone());
        self.persist();
        thread
    }

    pub fn get_thread(&self, id: &str) -> Option<&Thread> {
        self.state.threads.iter().find(|thread| thread.id == id)
    }

    pub fn reply(&mut self, thread_id: &str, input: ReplyInput) -> Option<Reply> {
        let index = self
            .state
            .threads
            .iter()
            .position(|thread| thread.id == thread_id)?;
        let text = input.text.unwrap_or_default();
        let author = match input.author {
            Some(value) => value,
            None => self.me(),
        };
        let entry = Reply {
            id: self.uid("rep"),
            author,
            time: fixed_time(),
            mentions: Self::mentions(&text),
            text,
        };
        self.state.threads[index].replies.push(entry.clone());
        self.persist();
        Some(entry)
    }

    fn decide_thread(&mut self, id: &str, status: &str) -> bool {
        let index = match self.state.threads.iter().position(|t| t.id == id) {
            Some(index) => index,
            None => return false,
        };
        if self.state.threads[index].status == status {
            return false;
        }
        let prev_status = self.state.threads[index].status.clone();
        self.snapshot(UndoEntry::Thread { id: id.to_string(), prev_status });
        self.state.threads[index].status = status.to_string();
        self.persist();
        true
    }

    pub fn resolve_thread(&mut self, id: &str) -> bool {
        self.decide_thread(id, "resolved")
    }

    pub fn reopen_thread(&mut self, id: &str) -> bool {
        self.decide_thread(id, "open")
    }

    pub fn filter_threads(&self, filter: &str) -> Vec<Thread> {
        let me = self.me();
        self.state
            .threads
            .iter()
            .filter(|thread| match filter {
                "mine" => {
                    thread.author.as_str() == me.as_str()
                        || thread.replies.iter().any(|reply| reply.author.as_str() == me.as_str())
                }
                "mentions" => {
                    thread.mentions.iter().any(|name| name == &me)
                        || thread
                            .replies
                            .iter()
                            .any(|reply| reply.mentions.iter().any(|name| name == &me))
                }
                _ => thread.status == "open",
            })
            .cloned()
            .collect()
    }
}
