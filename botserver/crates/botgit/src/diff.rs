//! Per-file diff classification for the Source Control dialog (#4504).
//!
//! Tracked files keep the working-tree diff against `HEAD`. Untracked text
//! files are rendered as additions against an empty base without staging or
//! touching the index. Empty, binary, unavailable, oversized, unchanged and
//! Git-error cases are reported separately instead of collapsing into an empty
//! diff.

use std::fs;
use std::path::Path;

use crate::command::run_git;

pub const MAX_DIFF_BYTES: u64 = 2 * 1024 * 1024;

pub struct FileDiff {
    pub diff: String,
    pub state: &'static str,
    pub error: Option<String>,
}

impl FileDiff {
    fn plain(state: &'static str) -> Self {
        Self {
            diff: String::new(),
            state,
            error: None,
        }
    }

    fn error(message: String) -> Self {
        Self {
            diff: String::new(),
            state: "error",
            error: Some(message),
        }
    }
}

fn looks_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0) || std::str::from_utf8(bytes).is_err()
}

fn is_untracked(repo: &str, file: &str) -> Result<bool, String> {
    let out = run_git(
        repo,
        &["ls-files", "--others", "--exclude-standard", "-z", "--", file],
    )?;
    Ok(out.split('\0').any(|entry| entry == file))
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

fn untracked_diff(repo: &str, file: &str) -> FileDiff {
    let path = Path::new(repo).join(file);
    let meta = match fs::metadata(&path) {
        Ok(meta) => meta,
        Err(_) => return FileDiff::plain("unavailable"),
    };
    if !meta.is_file() {
        return FileDiff::plain("unavailable");
    }
    if meta.len() == 0 {
        return FileDiff::plain("empty");
    }
    if meta.len() > MAX_DIFF_BYTES {
        return FileDiff::plain("oversized");
    }
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => return FileDiff::plain("unavailable"),
    };
    if bytes.is_empty() {
        return FileDiff::plain("empty");
    }
    if looks_binary(&bytes) {
        return FileDiff::plain("binary");
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => return FileDiff::plain("binary"),
    };
    FileDiff {
        diff: new_file_diff(file, &text),
        state: "text",
        error: None,
    }
}

fn tracked_diff(repo: &str, file: &str) -> FileDiff {
    let path = Path::new(repo).join(file);
    if let Ok(meta) = fs::metadata(&path) {
        if meta.is_file() && meta.len() > MAX_DIFF_BYTES {
            return FileDiff::plain("oversized");
        }
    }
    let diff = match run_git(repo, &["diff", "--no-color", "HEAD", "--", file]) {
        Ok(diff) => diff,
        Err(head_error) => match run_git(
            repo,
            &["diff", "--no-color", "--cached", "--", file],
        ) {
            Ok(diff) => diff,
            Err(cached_error) => {
                return FileDiff::error(if cached_error.is_empty() {
                    head_error
                } else {
                    cached_error
                });
            }
        },
    };
    if diff.trim().is_empty() {
        if !path.exists() {
            return FileDiff::plain("unavailable");
        }
        return FileDiff::plain("unchanged");
    }
    if diff.starts_with("Binary files ") || diff.starts_with("GIT binary patch") {
        return FileDiff::plain("binary");
    }
    FileDiff {
        diff,
        state: "text",
        error: None,
    }
}

pub fn build_file_diff(repo: &str, file: &str) -> FileDiff {
    match is_untracked(repo, file) {
        Ok(true) => untracked_diff(repo, file),
        Ok(false) => tracked_diff(repo, file),
        Err(error) => FileDiff::error(error),
    }
}
