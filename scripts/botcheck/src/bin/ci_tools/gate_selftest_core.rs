use super::super::util::run_capture;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const TIMEOUT: u64 = 300;
pub(super) const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
pub(super) const CLEAN: i32 = 0;
pub(super) const VIOLATION: i32 = 1;

pub(super) fn root_dir() -> PathBuf {
    let joined = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&joined).unwrap_or(joined)
}

pub(super) fn scripts_dir() -> PathBuf {
    root_dir().join("scripts")
}

pub(super) fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

pub(super) fn env_map(items: &[(&str, String)]) -> HashMap<String, String> {
    items
        .iter()
        .map(|(key, value)| ((*key).to_string(), value.to_string()))
        .collect()
}

pub(super) fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

pub(super) fn gate(
    script: &str,
    args: &[String],
    cwd: Option<&Path>,
    env_overrides: &HashMap<String, String>,
) -> i32 {
    let script_path = scripts_dir().join(script);
    let mut argv = vec![script_path.to_string_lossy().into_owned()];
    argv.extend(args.iter().cloned());
    let cwd = match cwd {
        Some(path) => path.to_path_buf(),
        None => root_dir(),
    };
    match run_capture(
        "python3",
        &argv,
        Some(cwd.as_path()),
        env_overrides,
        Some(TIMEOUT),
    ) {
        Ok(capture) => capture.code.unwrap_or(-1),
        Err(error) => {
            eprintln!("self-test: cannot run {script}: {error}");
            99
        }
    }
}

pub(super) fn shell_gate(script: &str, args: &[String], cwd: &Path) -> i32 {
    let script_path = scripts_dir().join(script);
    let mut argv = vec![script_path.to_string_lossy().into_owned()];
    argv.extend(args.iter().cloned());
    match run_capture(
        "bash",
        &argv,
        Some(cwd),
        &HashMap::new(),
        Some(TIMEOUT),
    ) {
        Ok(capture) => capture.code.unwrap_or(-1),
        Err(error) => {
            eprintln!("self-test: cannot run {script}: {error}");
            99
        }
    }
}

pub(super) struct Case {
    pub(super) name: String,
    pub(super) failures: Vec<String>,
}

impl Case {
    pub(super) fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            failures: Vec::new(),
        }
    }

    pub(super) fn check(&mut self, label: &str, expected: i32, actual: i32) {
        if actual != expected {
            self.failures
                .push(format!("{label}: expected exit {expected}, got {actual}"));
        }
    }

    pub(super) fn finish(self) -> i32 {
        if !self.failures.is_empty() {
            for failure in &self.failures {
                eprintln!("self-test {}: {failure}", self.name);
            }
            eprintln!(
                "{} self-test: FAILED ({})",
                self.name,
                self.failures.len()
            );
            return 1;
        }
        println!(
            "{} self-test: ok (fails closed on a planted violation)",
            self.name
        );
        0
    }
}

