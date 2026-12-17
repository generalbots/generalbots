//! Offline Rust port of eight `botui/tests` JS suites:
//! import limits, integrations catalog/status/drive search, research sources,
//! meet invites, player queue and canvas boot.
//!
//! The original JS tests either pin shipped source contracts or exercise
//! modules in a tiny DOM/VM sandbox. This port keeps the source contracts and
//! reimplements the fixtures/DOM/state machines in Rust: no node or python is
//! spawned and no network/browser is needed.


use regex::Regex;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[path = "ui_tests_batch_05/part_import_limits.rs"]
mod part_import_limits;
#[path = "ui_tests_batch_05/part_catalog_model.rs"]
mod part_catalog_model;
#[path = "ui_tests_batch_05/part_catalog_render.rs"]
mod part_catalog_render;
#[path = "ui_tests_batch_05/part_catalog_test.rs"]
mod part_catalog_test;
#[path = "ui_tests_batch_05/part_status.rs"]
mod part_status;
#[path = "ui_tests_batch_05/part_drive_search.rs"]
mod part_drive_search;
#[path = "ui_tests_batch_05/part_drive_research_tests.rs"]
mod part_drive_research_tests;
#[path = "ui_tests_batch_05/part_meet.rs"]
mod part_meet;
#[path = "ui_tests_batch_05/part_player_types.rs"]
mod part_player_types;
#[path = "ui_tests_batch_05/part_player_impl_a.rs"]
mod part_player_impl_a;
#[path = "ui_tests_batch_05/part_player_impl_b.rs"]
mod part_player_impl_b;
#[path = "ui_tests_batch_05/part_player_tests_a.rs"]
mod part_player_tests_a;
#[path = "ui_tests_batch_05/part_player_tests_b.rs"]
mod part_player_tests_b;
#[path = "ui_tests_batch_05/part_canvas.rs"]
mod part_canvas;

pub(crate) use part_import_limits::*;
pub(crate) use part_catalog_model::*;
pub(crate) use part_catalog_render::*;
pub(crate) use part_catalog_test::*;
pub(crate) use part_status::*;
pub(crate) use part_drive_search::*;
pub(crate) use part_drive_research_tests::*;
pub(crate) use part_meet::*;
pub(crate) use part_player_types::*;
pub(crate) use part_player_tests_a::*;
pub(crate) use part_player_tests_b::*;
pub(crate) use part_canvas::*;

fn repo_root() -> PathBuf {
    if let Some(manifest) = option_env!("CARGO_MANIFEST_DIR") {
        let base = Path::new(manifest).join("../..");
        if base.join("botui").exists() {
            return base;
        }
    }
    let mut cur = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if cur.join("botui").exists() && cur.join("botserver").exists() {
            return cur;
        }
        if !cur.pop() {
            return PathBuf::from(".");
        }
    }
}

fn read_repo(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            assert!(false, "cannot read {}: {err}", path.display());
            String::new()
        }
    }
}

fn regex_matches(pattern: &str, text: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(err) => {
            assert!(false, "invalid regex {pattern:?}: {err}");
            false
        }
    }
}

fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let at = match src.find(start) {
        Some(index) => index,
        None => return "",
    };
    let after_start = at + start.len();
    match src[after_start..].find(end) {
        Some(offset) => &src[at..after_start + offset],
        None => &src[at..],
    }
}

struct Checker {
    passed: usize,
    failures: Vec<String>,
}

impl Checker {
    fn new() -> Self {
        Self {
            passed: 0,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, condition: bool, label: &str) {
        if condition {
            self.passed += 1;
        } else {
            self.failures.push(format!("FAIL {label}"));
        }
    }

    fn contains(&mut self, haystack: &str, needle: &str, label: &str) {
        self.check(haystack.contains(needle), label);
    }

    fn finish(self) {
        if !self.failures.is_empty() {
            assert!(
                false,
                "{} failed ({} passed):\n{}",
                self.failures.len(),
                self.passed,
                self.failures.join("\n")
            );
        }
    }
}

fn check_ordered(checker: &mut Checker, span: &str, markers: &[&str], label: &str) {
    let mut last: Option<usize> = None;
    for marker in markers {
        match span.find(marker) {
            None => {
                checker.check(false, &format!("{label} contains {marker}"));
                checker.check(false, &format!("{label} orders {marker}"));
            }
            Some(at) => {
                checker.check(true, &format!("{label} contains {marker}"));
                let ordered = match last {
                    None => true,
                    Some(prev) => at > prev,
                };
                checker.check(ordered, &format!("{label} orders {marker}"));
                last = Some(at);
            }
        }
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn title_case(value: &str, fallback: &str) -> String {
    let source = if value.trim().is_empty() {
        fallback.to_string()
    } else {
        value.trim().to_string()
    };
    let spaced = match Regex::new(r"[-_]+") {
        Ok(re) => re.replace_all(&source, " ").to_string(),
        Err(err) => {
            assert!(false, "invalid title-case regex: {err}");
            source.clone()
        }
    };
    match Regex::new(r"\b\w") {
        Ok(re) => re
            .replace_all(&spaced, |caps: &regex::Captures| caps[0].to_uppercase())
            .to_string(),
        Err(err) => {
            assert!(false, "invalid title-case word regex: {err}");
            spaced
        }
    }
}

#[cfg(not(test))]
fn main() {}
