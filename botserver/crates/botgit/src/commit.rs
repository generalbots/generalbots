//! Commit execution for the Source Control dialog (#4503).
//!
//! Selected-file commits run against a temporary index seeded from `HEAD`,
//! so staging never touches the real index. Any staging failure aborts before
//! `git commit`, and unrelated staged work stays in the real index. After a
//! successful commit the selected paths are synchronized to the new `HEAD`
//! with a path-limited index reset.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value};

use crate::command::run_git_with_env;
use crate::path_guard::{ensure_git_path_contained, validate_git_path};

const GIT_INDEX_FILE: &str = "GIT_INDEX_FILE";

pub type GitRunner<'a> =
    dyn Fn(&str, &[&str], Option<(&str, &str)>) -> Result<String, String> + 'a;

#[derive(Debug)]
pub enum CommitError {
    InvalidPath(String),
}

struct TempIndex {
    path: PathBuf,
}

impl TempIndex {
    fn new() -> Result<Self, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!("gb-git-index-{}-{unique}.tmp", std::process::id());
        let path = std::env::temp_dir().join(name);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|error| {
                format!("could not clear temporary index {}: {error}", path.display())
            })?;
        }
        Ok(Self { path })
    }

    fn as_str(&self) -> Result<&str, String> {
        self.path
            .to_str()
            .ok_or_else(|| "temporary git index path is not valid UTF-8".to_string())
    }
}

impl Drop for TempIndex {
    fn drop(&mut self) {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                log::warn!(
                    "could not remove temporary git index {}: {error}",
                    self.path.display()
                );
            }
        }
    }
}

fn failure_body(error: String, add: String) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("add".into(), Value::String(add));
    body.insert("status".into(), Value::String("failure".into()));
    body.insert("error".into(), Value::String(error));
    body
}

fn success_body(add: String, output: String) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("add".into(), Value::String(add));
    body.insert("status".into(), Value::String("success".into()));
    body.insert("output".into(), Value::String(output.trim().to_string()));
    body
}

fn run_commit(
    repo: &str,
    message: &str,
    add: String,
    env: Option<(&str, &str)>,
    run: &GitRunner<'_>,
) -> Map<String, Value> {
    let args = [
        "-c",
        "user.name=Vibe Agent",
        "-c",
        "user.email=vibe@gbo.local",
        "commit",
        "-m",
        message,
    ];
    match run(repo, &args, env) {
        Ok(output) => success_body(add, output),
        Err(error) => failure_body(error, add),
    }
}

fn commit_selected(
    repo: &str,
    message: &str,
    staged: &[&str],
    run: &GitRunner<'_>,
) -> Map<String, Value> {
    let index = match TempIndex::new() {
        Ok(index) => index,
        Err(error) => return failure_body(error.clone(), error),
    };
    let index_path = match index.as_str() {
        Ok(path) => path,
        Err(error) => return failure_body(error.clone(), error),
    };
    let has_head = run(repo, &["rev-parse", "--verify", "--quiet", "HEAD"], None).is_ok();
    let seed_args: &[&str] = if has_head {
        &["read-tree", "HEAD"]
    } else {
        &["read-tree", "--empty"]
    };
    if let Err(error) = run(repo, seed_args, Some((GIT_INDEX_FILE, index_path))) {
        return failure_body(error.clone(), error);
    }

    let mut add_args: Vec<&str> = vec!["add", "--"];
    add_args.extend(staged.iter().copied());
    let add_output = match run(repo, &add_args, Some((GIT_INDEX_FILE, index_path))) {
        Ok(output) => output,
        Err(error) => return failure_body(error.clone(), error),
    };

    let commit_output = match run(
        repo,
        &[
            "-c",
            "user.name=Vibe Agent",
            "-c",
            "user.email=vibe@gbo.local",
            "commit",
            "-m",
            message,
        ],
        Some((GIT_INDEX_FILE, index_path)),
    ) {
        Ok(output) => output,
        Err(error) => return failure_body(error, add_output),
    };

    let mut reset_args: Vec<&str> = vec!["reset", "-q", "HEAD", "--"];
    reset_args.extend(staged.iter().copied());
    if let Err(error) = run(repo, &reset_args, None) {
        log::error!("git commit succeeded but selected index sync failed for {repo}: {error}");
        let mut body = failure_body(
            format!("Commit created but selected index sync failed: {error}"),
            add_output,
        );
        body.insert(
            "output".into(),
            Value::String(commit_output.trim().to_string()),
        );
        return body;
    }
    success_body(add_output, commit_output)
}

pub fn commit_request(
    repo: &str,
    message: &str,
    files: &[String],
    run: &GitRunner<'_>,
) -> Result<Map<String, Value>, CommitError> {
    let mut staged: Vec<&str> = Vec::with_capacity(files.len());
    for file in files {
        let safe = validate_git_path(file, false)
            .map_err(|error| CommitError::InvalidPath(format!("{file:?}: {error}")))?;
        ensure_git_path_contained(repo, safe)
            .map_err(|error| CommitError::InvalidPath(format!("{file:?}: {error}")))?;
        staged.push(safe);
    }
    let message = if message.trim().is_empty() {
        "wip".to_string()
    } else {
        message.trim().to_string()
    };
    if staged.is_empty() {
        let add = match run(repo, &["add", "-A"], None) {
            Ok(output) => output,
            Err(error) => return Ok(failure_body(error.clone(), error)),
        };
        return Ok(run_commit(repo, &message, add, None, run));
    }
    Ok(commit_selected(repo, &message, &staged, run))
}

pub fn run_git_command(
    repo: &str,
    args: &[&str],
    env: Option<(&str, &str)>,
) -> Result<String, String> {
    run_git_with_env(repo, args, env)
}

#[cfg(test)]
#[path = "selected_commit_tests.rs"]
mod selected_commit_tests;
