//! Shared helpers for the batch-04 Rust port of the offline `botui/tests` JS
//! checks. Everything here is std-only; the tests read repository fixtures
//! directly and reimplement the small JS/DOM/VM contracts in Rust.

pub mod drive_parse;
pub mod drive_preview_cases;
pub mod drive_render;
pub mod knowledge_toggle;
pub mod static_suites;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub fn find_repo_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("../.."));
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite").is_dir() && dir.join("scripts/botcheck").is_dir() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn read_rel(root: &Path, relative: &str) -> String {
    let path = root.join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "failed to read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn read_rel_all(root: &Path, relatives: &[&str]) -> String {
    relatives
        .iter()
        .map(|relative| read_rel(root, relative))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Mirrors the JS `between()` helper: empty when `start` is absent, and the
/// remainder of the source when `end` is absent after `start`.
pub fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let at = match src.find(start) {
        Some(index) => index,
        None => return "",
    };
    let after = at + start.len();
    match src[after..].find(end) {
        Some(offset) => &src[at..after + offset],
        None => &src[at..],
    }
}

pub struct Checks {
    pub passed: usize,
    pub failed: usize,
    pub failures: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self {
            passed: 0,
            failed: 0,
            failures: Vec::new(),
        }
    }

    pub fn check(&mut self, condition: bool, label: impl Into<String>) {
        if condition {
            self.passed += 1;
        } else {
            self.failed += 1;
            self.failures.push(label.into());
        }
    }

    pub fn check_with(&mut self, condition: bool, label: impl Into<String>, extra: impl Into<String>) {
        if condition {
            self.passed += 1;
        } else {
            self.failed += 1;
            self.failures
                .push(format!("{}\n  {}", label.into(), extra.into()));
        }
    }

    pub fn assert_clean(&self, suite: &str) {
        if self.failed == 0 {
            return;
        }
        assert!(
            false,
            "{suite}: {} passed, {} failed:\n- {}",
            self.passed,
            self.failed,
            self.failures.join("\n- ")
        );
    }
}

/// Mirrors the JS `ordered()` helper, including its `indexOf` semantics.
pub fn ordered(checks: &mut Checks, span: &str, markers: &[&str], label: &str) {
    let mut last: isize = -1;
    for marker in markers {
        let at = span
            .find(*marker)
            .map(|index| index as isize)
            .unwrap_or(-1);
        checks.check(
            at != -1,
            format!("{label} contains {marker}"),
        );
        checks.check(
            at > last,
            format!("{label} orders {marker} after the previous step"),
        );
        last = at;
    }
}
