//! App-local git backend for the Editor workspace.
//!
//! Every command runs through `SafeCommand` with the workspace root as its
//! working directory and only validated relative pathspecs. No network or
//! remote operation is performed here: status, diff and local commit only.

use botsecurity_core::command_guard::SafeCommand;
use serde::Serialize;
use std::fs;
use std::path::Path;

use crate::workspace;

const AUTHOR_NAME: &str = "General Bots Editor";
const AUTHOR_EMAIL: &str = "editor@general-bots.local";
const MAX_DIFF_BYTES: u64 = 2 * 1024 * 1024;
const MAX_COMMIT_MESSAGE_CHARS: usize = 2000;

#[derive(Debug, Clone, Serialize)]
pub struct GitFileStatus {
    pub file: String,
    pub path: String,
    pub status: String,
    pub letter: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitStatusOutcome {
    pub branch: Option<String>,
    pub files: Vec<GitFileStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitDiffOutcome {
    pub file: String,
    pub diff: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitCommitOutcome {
    pub hash: Option<String>,
    pub output: String,
}

fn with_git(root: &Path, args: &[&str]) -> Result<SafeCommand, String> {
    let mut cmd = SafeCommand::new("git")
        .map_err(|e| e.to_string())?
        .allow_path(root.to_path_buf());
    cmd = cmd.working_dir(root).map_err(|e| e.to_string())?;
    for arg in args {
        cmd = cmd
            .trusted_arg(arg)
            .map_err(|e| format!("git {arg}: {e}"))?;
    }
    for (key, value) in [
        ("GIT_AUTHOR_NAME", AUTHOR_NAME),
        ("GIT_AUTHOR_EMAIL", AUTHOR_EMAIL),
        ("GIT_COMMITTER_NAME", AUTHOR_NAME),
        ("GIT_COMMITTER_EMAIL", AUTHOR_EMAIL),
    ] {
        cmd = cmd
            .trusted_env(key, value)
            .map_err(|e| format!("git env {key}: {e}"))?;
    }
    Ok(cmd)
}

pub fn run_git(root: &Path, args: &[&str]) -> Result<String, String> {
    let cmd = with_git(root, args)?;
    let output = cmd.execute().map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        let message = if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        };
        return Err(message);
    }
    Ok(stdout)
}

pub fn is_repo(root: &Path) -> bool {
    root.join(".git").exists() && run_git(root, &["rev-parse", "--git-dir"]).is_ok()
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

pub fn parse_porcelain_z(output: &str) -> Vec<GitFileStatus> {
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
        let letter = status_letter(status).to_string();
        entries.push(GitFileStatus {
            file: path.to_string(),
            path: path.to_string(),
            status: status.to_string(),
            letter,
        });
        if code.starts_with('R') || code.starts_with('C') {
            let _ = records.next();
        }
    }
    entries
}

pub fn status(root: &Path) -> Result<GitStatusOutcome, String> {
    let branch = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let output = run_git(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    Ok(GitStatusOutcome {
        branch,
        files: parse_porcelain_z(&output),
    })
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0) || std::str::from_utf8(bytes).is_err()
}

fn new_file_diff(file: &str, text: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("diff --git a/{file} b/{file}\n"));
    out.push_str("new file mode 100644\n");
    out.push_str("--- /dev/null\n");
    out.push_str(&format!("+++ b/{file}\n"));
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    out.push_str(&format!("@@ -0,0 +1,{} @@\n", lines.len()));
    for line in lines {
        if let Some(content) = line.strip_suffix('\n') {
            out.push('+');
            out.push_str(content);
            out.push('\n');
        } else {
            out.push('+');
            out.push_str(line);
            out.push_str("\n\\ No newline at end of file\n");
        }
    }
    out
}

fn plain_diff(file: &str, state: &str) -> GitDiffOutcome {
    GitDiffOutcome {
        file: file.to_string(),
        diff: String::new(),
        state: state.to_string(),
        error: None,
    }
}

fn error_diff(file: &str, error: String) -> GitDiffOutcome {
    GitDiffOutcome {
        file: file.to_string(),
        diff: String::new(),
        state: "error".to_string(),
        error: Some(error),
    }
}

fn untracked_diff(root: &Path, file: &str) -> GitDiffOutcome {
    let path = root.join(file);
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => return plain_diff(file, "unavailable"),
    };
    if !metadata.is_file() {
        return plain_diff(file, "unavailable");
    }
    if metadata.len() == 0 {
        return plain_diff(file, "empty");
    }
    if metadata.len() > MAX_DIFF_BYTES {
        return plain_diff(file, "oversized");
    }
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => return plain_diff(file, "unavailable"),
    };
    if bytes.is_empty() {
        return plain_diff(file, "empty");
    }
    if looks_binary(&bytes) {
        return plain_diff(file, "binary");
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return plain_diff(file, "binary"),
    };
    GitDiffOutcome {
        file: file.to_string(),
        diff: new_file_diff(file, &text),
        state: "text".to_string(),
        error: None,
    }
}

pub fn diff(root: &Path, file: &str) -> GitDiffOutcome {
    if workspace::is_internal_path(file) || file.trim().is_empty() {
        return error_diff(file, "invalid path".to_string());
    }
    let path = root.join(file);
    if let Ok(metadata) = fs::metadata(&path) {
        if metadata.is_file() && metadata.len() > MAX_DIFF_BYTES {
            return plain_diff(file, "oversized");
        }
    }
    let untracked = match run_git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z", "--", file],
    ) {
        Ok(output) => output.split('\0').any(|entry| entry == file),
        Err(e) => return error_diff(file, e),
    };
    if untracked {
        return untracked_diff(root, file);
    }
    let diff_text = match run_git(root, &["diff", "--no-color", "HEAD", "--", file]) {
        Ok(text) => text,
        Err(head_error) => match run_git(root, &["diff", "--no-color", "--", file]) {
            Ok(text) => text,
            Err(_) => return error_diff(file, head_error),
        },
    };
    if diff_text.trim().is_empty() {
        if !path.exists() {
            return plain_diff(file, "unavailable");
        }
        return plain_diff(file, "unchanged");
    }
    if diff_text.starts_with("Binary files ") || diff_text.starts_with("GIT binary patch") {
        return plain_diff(file, "binary");
    }
    GitDiffOutcome {
        file: file.to_string(),
        diff: diff_text,
        state: "text".to_string(),
        error: None,
    }
}

fn clean_files(files: &[String]) -> Result<Vec<String>, String> {
    let mut cleaned = Vec::with_capacity(files.len());
    for file in files {
        let trimmed = file.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('/')
            || trimmed.starts_with('\\')
            || trimmed.contains('\0')
            || workspace::is_internal_path(trimmed)
            || trimmed.split(['/', '\\']).any(|segment| segment == "..")
        {
            return Err(format!("invalid commit path {file:?}"));
        }
        cleaned.push(trimmed.replace('\\', "/"));
    }
    Ok(cleaned)
}

pub fn commit(
    root: &Path,
    message: &str,
    files: &[String],
) -> Result<GitCommitOutcome, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("commit message is required".to_string());
    }
    if message.chars().count() > MAX_COMMIT_MESSAGE_CHARS {
        return Err("commit message is too long".to_string());
    }
    if message.contains('\0') {
        return Err("commit message contains a NUL byte".to_string());
    }
    let cleaned = clean_files(files)?;
    let message_path = root.join(".git").join("gb-editor-commit-message");
    fs::create_dir_all(root.join(".git"))
        .map_err(|e| format!("create .git directory: {e}"))?;
    fs::write(&message_path, message)
        .map_err(|e| format!("write commit message: {e}"))?;
    let result = (|| -> Result<GitCommitOutcome, String> {
        if cleaned.is_empty() {
            run_git(root, &["add", "-A"])?;
        } else {
            let mut args = vec!["add", "--"];
            args.extend(cleaned.iter().map(String::as_str));
            run_git(root, &args)?;
        }
        let mut commit_args = vec!["commit", "-F", ".git/gb-editor-commit-message"];
        if !cleaned.is_empty() {
            commit_args.push("--");
            commit_args.extend(cleaned.iter().map(String::as_str));
        }
        let output = run_git(root, &commit_args)?;
        let hash = run_git(root, &["rev-parse", "--short", "HEAD"])
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        Ok(GitCommitOutcome {
            hash,
            output: output.trim().to_string(),
        })
    })();
    if let Err(e) = fs::remove_file(&message_path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            log::warn!("boteditor could not remove commit message file: {e}");
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{parse_porcelain_z, status_letter};

    #[test]
    fn porcelain_z_keeps_exact_untracked_leaf_paths() {
        let entries = parse_porcelain_z("?? src/new.rs\0 M README.md\0R  new.rs\0old.rs\0");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].file, "src/new.rs");
        assert_eq!(entries[0].status, "untracked");
        assert_eq!(entries[1].status, "modified");
        assert_eq!(entries[2].status, "renamed");
    }

    #[test]
    fn status_letters_match_status_names() {
        assert_eq!(status_letter("untracked"), "U");
        assert_eq!(status_letter("modified"), "M");
        assert_eq!(status_letter("added"), "A");
        assert_eq!(status_letter("deleted"), "D");
    }
}
