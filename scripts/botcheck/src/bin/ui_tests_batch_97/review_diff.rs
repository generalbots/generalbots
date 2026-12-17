//! Redline, dashboard, permission and markup operations for the review model.

use super::review_types::*;
use regex::Regex;
use std::collections::BTreeMap;

impl ReviewModel {
    pub fn compute_redline(&mut self, left: &str, right: &str, author: Option<&str>) -> Vec<RedlineOp> {
        let a = split_lines(left);
        let b = split_lines(right);
        let author = match author {
            Some(value) => value.to_string(),
            None => self.me(),
        };
        let mut ops: Vec<RedlineOp> = Vec::new();
        if a.len() * b.len() > 160_000 {
            let delete = RedlineOp {
                id: Some(self.uid("hunk")),
                kind: "delete".to_string(),
                text: a.join("\n"),
                status: Some("open".to_string()),
                author: Some(author.clone()),
            };
            let insert = RedlineOp {
                id: Some(self.uid("hunk")),
                kind: "insert".to_string(),
                text: b.join("\n"),
                status: Some("open".to_string()),
                author: Some(author),
            };
            ops.push(delete);
            ops.push(insert);
            self.state.redlines = ops.clone();
            self.persist();
            return ops;
        }
        let mut table = vec![vec![0usize; b.len() + 1]; a.len() + 1];
        let mut i = a.len();
        while i > 0 {
            i -= 1;
            let mut j = b.len();
            while j > 0 {
                j -= 1;
                table[i][j] = if a[i] == b[j] {
                    table[i + 1][j + 1] + 1
                } else {
                    table[i + 1][j].max(table[i][j + 1])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                push_redline_op(&mut ops, "equal", &a[i]);
                i += 1;
                j += 1;
            } else if table[i + 1][j] >= table[i][j + 1] {
                push_redline_op(&mut ops, "delete", &a[i]);
                i += 1;
            } else {
                push_redline_op(&mut ops, "insert", &b[j]);
                j += 1;
            }
        }
        while i < a.len() {
            push_redline_op(&mut ops, "delete", &a[i]);
            i += 1;
        }
        while j < b.len() {
            push_redline_op(&mut ops, "insert", &b[j]);
            j += 1;
        }
        for index in 0..ops.len() {
            if ops[index].kind != "equal" {
                let id = self.uid("hunk");
                ops[index].id = Some(id);
                ops[index].status = Some("open".to_string());
                ops[index].author = Some(author.clone());
            }
        }
        self.state.redlines = ops.clone();
        self.persist();
        ops
    }

    pub fn hunks(&self) -> Vec<RedlineOp> {
        self.state
            .redlines
            .iter()
            .filter(|op| op.id.is_some())
            .cloned()
            .collect()
    }

    pub fn set_hunk_status(&mut self, id: &str, status: &str) {
        for op in self.state.redlines.iter_mut() {
            if op.id.as_deref() == Some(id) {
                op.status = Some(status.to_string());
            }
        }
    }

    fn decide_hunk(&mut self, id: &str, reject: bool) -> bool {
        let index = match self.state.redlines.iter().position(|op| {
            op.id.as_deref() == Some(id) && op.status.as_deref() == Some("open")
        }) {
            Some(index) => index,
            None => return false,
        };
        let prev_status = self.state.redlines[index]
            .status
            .clone()
            .unwrap_or_else(|| "open".to_string());
        self.snapshot(UndoEntry::Item {
            collection: "redlines".to_string(),
            id: id.to_string(),
            prev_status,
        });
        self.state.redlines[index].status =
            Some(if reject { "rejected" } else { "accepted" }.to_string());
        self.persist();
        true
    }

    pub fn accept_hunk(&mut self, id: &str) -> bool {
        self.decide_hunk(id, false)
    }

    pub fn reject_hunk(&mut self, id: &str) -> bool {
        self.decide_hunk(id, true)
    }

    pub fn merge_result(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        for op in &self.state.redlines {
            if op.kind == "equal" {
                out.push(op.text.clone());
            } else if op.kind == "delete" {
                if op.status.as_deref() != Some("accepted") {
                    out.push(op.text.clone());
                }
            } else if op.status.as_deref() == Some("accepted") {
                out.push(op.text.clone());
            }
        }
        out.join("\n")
    }

    pub fn compute_dashboard(&self) -> Dashboard {
        let mut by_author: BTreeMap<String, AuthorCounts> = BTreeMap::new();
        let mut total_open = 0usize;
        for change in &self.state.changes {
            let row = by_author
                .entry(change.author.clone())
                .or_insert(AuthorCounts {
                    open: 0,
                    accepted: 0,
                    rejected: 0,
                    total: 0,
                });
            row.total += 1;
            if change.status == "open" {
                row.open += 1;
                total_open += 1;
            } else if change.status == "accepted" {
                row.accepted += 1;
            } else {
                row.rejected += 1;
            }
        }
        let unresolved_threads = self
            .state
            .threads
            .iter()
            .filter(|thread| thread.status == "open")
            .count();
        let mut minutes = (self.now_ms - self.state.review_started_at) / 60_000;
        if minutes < 0 {
            minutes = 0;
        }
        Dashboard {
            by_author,
            total_open,
            unresolved_threads,
            time_in_review_minutes: minutes,
            sign_off: self.state.sign_off.clone(),
        }
    }

    pub fn set_sign_off(&mut self, status: &str) -> bool {
        if !matches!(status, "pending" | "approved" | "changes") {
            return false;
        }
        let prev_status = self.state.sign_off.clone();
        self.snapshot(UndoEntry::Signoff { prev_status });
        self.state.sign_off = status.to_string();
        self.persist();
        true
    }

    pub fn can(role: &str, capability: &str) -> bool {
        matches!(
            (role, capability),
            ("owner", "edit" | "suggest" | "comment" | "review" | "signoff" | "manage")
                | ("editor", "edit" | "suggest" | "comment" | "review")
                | ("commenter", "suggest" | "comment")
                | ("viewer", "comment")
        )
    }

    pub fn rich_text(text: &str) -> (Vec<MentionChip>, String) {
        let rx = match Regex::new(r"@[\w.-]+") {
            Ok(rx) => rx,
            Err(_) => return (Vec::new(), text.to_string()),
        };
        let chips = rx
            .find_iter(text)
            .map(|found| {
                let token = found.as_str();
                MentionChip {
                    mention: token[1..].to_string(),
                    text: token.to_string(),
                }
            })
            .collect();
        (chips, text.to_string())
    }

    pub fn render_markup(&mut self, anchor_ids: &[&str]) -> Margin {
        self.apply_mode_class();
        self.margins.clear();
        let mut balloons = Vec::new();
        for change in self.state.changes.clone() {
            if change.status != "open" {
                continue;
            }
            if !change.anchor_id.is_empty() && anchor_ids.contains(&change.anchor_id.as_str()) {
                self.anchor_marks
                    .insert(change.anchor_id.clone(), change.id.clone());
            }
            balloons.push(Balloon {
                id: change.id.clone(),
                kind: change.kind.clone(),
            });
        }
        let margin = Margin {
            aria_key: "docs-review-changes".to_string(),
            balloons,
        };
        self.margins.push(margin.clone());
        margin
    }
}
