//! Line-level diff between two `SKILL.md` documents (#3090).
//!
//! The diff is what makes a learned skill reviewable: the reviewer sees which
//! lines a later run changed before accepting the rewrite. It is computed with
//! a longest-common-subsequence walk over the two line lists, so the output is
//! a plain unified diff with no external dependency.

use serde::{Deserialize, Serialize};

/// Above this many lines on either side the diff degrades to a wholesale
/// replacement, so a pathological body cannot cost quadratic memory.
const MAX_DIFF_LINES: usize = 600;

/// What a diff line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    /// Unchanged.
    Context,
    /// Only in the proposed document.
    Added,
    /// Only in the stored document.
    Removed,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
}

/// A visible diff between a stored skill and the one a run proposes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDiff {
    pub added: usize,
    pub removed: usize,
    /// Steps a later run edited, carried alongside the line diff.
    pub edited_steps: Vec<u32>,
    pub lines: Vec<DiffLine>,
}

impl SkillDiff {
    /// True when nothing would change, so a proposal is a no-op.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added == 0 && self.removed == 0
    }

    /// Renders the diff as unified text (`+` added, `-` removed, ` ` context).
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = String::new();
        for line in &self.lines {
            let marker = match line.kind {
                DiffKind::Context => ' ',
                DiffKind::Added => '+',
                DiffKind::Removed => '-',
            };
            text.push(marker);
            text.push_str(&line.text);
            text.push('\n');
        }
        text
    }
}

/// Diffs a stored document against a proposed one. `previous` is `None` for a
/// first proposal, which shows the whole body as added.
#[must_use]
pub fn line_diff(previous: Option<&str>, proposed: &str, edited_steps: &[u32]) -> SkillDiff {
    let old: Vec<&str> = previous
        .map(|text| text.lines().collect())
        .unwrap_or_default();
    let new: Vec<&str> = proposed.lines().collect();
    let lines = if old.len() > MAX_DIFF_LINES || new.len() > MAX_DIFF_LINES {
        coarse_diff(&old, &new)
    } else {
        lcs_diff(&old, &new)
    };
    let added = lines
        .iter()
        .filter(|line| line.kind == DiffKind::Added)
        .count();
    let removed = lines
        .iter()
        .filter(|line| line.kind == DiffKind::Removed)
        .count();
    SkillDiff {
        added,
        removed,
        edited_steps: edited_steps.to_vec(),
        lines,
    }
}

/// Fallback for oversized documents: every stored line is removed and every
/// proposed line added.
fn coarse_diff(old: &[&str], new: &[&str]) -> Vec<DiffLine> {
    let mut lines = Vec::with_capacity(old.len() + new.len());
    for text in old {
        lines.push(DiffLine {
            kind: DiffKind::Removed,
            text: (*text).to_string(),
        });
    }
    for text in new {
        lines.push(DiffLine {
            kind: DiffKind::Added,
            text: (*text).to_string(),
        });
    }
    lines
}

/// Longest-common-subsequence line diff.
fn lcs_diff(old: &[&str], new: &[&str]) -> Vec<DiffLine> {
    let rows = old.len();
    let cols = new.len();
    let stride = cols + 1;
    let mut table = vec![0u32; (rows + 1) * stride];
    for i in (0..rows).rev() {
        for j in (0..cols).rev() {
            let index = i * stride + j;
            table[index] = if old[i] == new[j] {
                table[(i + 1) * stride + j + 1] + 1
            } else {
                table[(i + 1) * stride + j].max(table[i * stride + j + 1])
            };
        }
    }
    let mut lines: Vec<DiffLine> = Vec::with_capacity(rows + cols);
    let (mut i, mut j) = (0usize, 0usize);
    while i < rows && j < cols {
        let index = i * stride + j;
        if old[i] == new[j] {
            lines.push(DiffLine {
                kind: DiffKind::Context,
                text: old[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if table[(i + 1) * stride + j] >= table[i * stride + j + 1] {
            lines.push(DiffLine {
                kind: DiffKind::Removed,
                text: old[i].to_string(),
            });
            i += 1;
        } else {
            lines.push(DiffLine {
                kind: DiffKind::Added,
                text: new[j].to_string(),
            });
            j += 1;
        }
    }
    while i < rows {
        lines.push(DiffLine {
            kind: DiffKind::Removed,
            text: old[i].to_string(),
        });
        i += 1;
    }
    while j < cols {
        lines.push(DiffLine {
            kind: DiffKind::Added,
            text: new[j].to_string(),
        });
        j += 1;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_proposal_shows_the_whole_body_as_added() {
        let diff = line_diff(None, "a\nb\n", &[]);
        assert_eq!(diff.added, 2);
        assert_eq!(diff.removed, 0);
        assert!(!diff.is_empty());
        assert_eq!(diff.render(), "+a\n+b\n");
    }

    #[test]
    fn identical_documents_produce_no_changes() {
        let diff = line_diff(Some("a\nb\n"), "a\nb\n", &[]);
        assert!(diff.is_empty());
        assert_eq!(diff.lines.len(), 2);
        assert!(diff.lines.iter().all(|line| line.kind == DiffKind::Context));
    }

    #[test]
    fn an_edited_line_is_a_replace_pair() {
        let diff = line_diff(Some("keep\nold\n"), "keep\nnew\n", &[2]);
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.added, 1);
        assert_eq!(diff.edited_steps, vec![2]);
        assert_eq!(diff.render(), " keep\n-old\n+new\n");
    }

    #[test]
    fn an_insertion_keeps_the_surrounding_context() {
        let diff = line_diff(Some("a\nc\n"), "a\nb\nc\n", &[]);
        assert_eq!(diff.render(), " a\n+b\n c\n");
    }

    #[test]
    fn a_removal_is_reported() {
        let diff = line_diff(Some("a\nb\nc\n"), "a\nc\n", &[]);
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.added, 0);
        assert!(diff.render().contains("-b"));
    }

    #[test]
    fn an_empty_document_against_content_is_all_added() {
        let diff = line_diff(Some(""), "x\n", &[]);
        assert_eq!(diff.added, 1);
        assert_eq!(diff.removed, 0);
    }
}
