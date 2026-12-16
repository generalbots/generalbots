//! Parsing for `git status --porcelain=v1 -z --untracked-files=all` (#4504).
//!
//! Plain porcelain v1 collapses a new directory into a single `?? tests/`
//! row. `--untracked-files=all` plus `-z` yields one exact, unquoted leaf path
//! per untracked file, retaining `.gitignore` rules. Rename/copy records carry
//! a second NUL-terminated original path that must be skipped.

use std::collections::HashMap;

use crate::command::run_git;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: String,
    pub status: String,
    pub letter: String,
}

fn status_name(code: &str) -> &'static str {
    if code == "??" {
        return "untracked";
    }
    if code.contains('D') {
        return "deleted";
    }
    if code.starts_with('R') || code.starts_with('C') {
        return "renamed";
    }
    if code.contains('A') {
        return "added";
    }
    if code.contains('M') {
        return "modified";
    }
    "changed"
}

fn status_letter(status: &str) -> &'static str {
    match status {
        "untracked" => "U",
        "added" => "A",
        "deleted" => "D",
        "renamed" => "R",
        _ => "M",
    }
}

pub fn parse_porcelain_z(output: &str) -> Vec<StatusEntry> {
    let mut entries = Vec::new();
    let mut records = output.split('\0');
    while let Some(record) = records.next() {
        if record.len() < 4 {
            continue;
        }
        let Some(code) = record.get(..2) else {
            continue;
        };
        let Some(path) = record.get(3..) else {
            continue;
        };
        if path.is_empty() || code == "!!" {
            continue;
        }
        let status = status_name(code);
        entries.push(StatusEntry {
            path: path.to_string(),
            letter: status_letter(status).to_string(),
            status: status.to_string(),
        });
        if code.starts_with('R') || code.starts_with('C') {
            // The original path follows as its own NUL-terminated record.
            let _ = records.next();
        }
    }
    entries
}

/// Enumerate every changed file as an exact leaf path. `--untracked-files=all`
/// retains ignore rules while expanding untracked directories into files.
pub fn collect_status(repo: &str) -> Result<Vec<StatusEntry>, String> {
    let out = run_git(
        repo,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    Ok(parse_porcelain_z(&out))
}

pub fn status_letter_map(entries: &[StatusEntry]) -> HashMap<String, String> {
    entries
        .iter()
        .map(|entry| (entry.path.clone(), entry.letter.clone()))
        .collect()
}
