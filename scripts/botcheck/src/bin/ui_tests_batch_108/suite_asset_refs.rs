use super::support::{exists, read, repo_root, require_text};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;

const TASKS_DIR: &str = "botui/ui/suite/tasks";
const ASSET_PATTERN: &str = r"/suite/[A-Za-z0-9_./-]+\.(?:css|js)";

fn tasks_sources() -> Vec<String> {
    let directory = repo_root().join(TASKS_DIR);
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "read_dir {}: {error}", directory.display());
            return Vec::new();
        }
    };
    let name_rx = match Regex::new(r"\.(html|js|css)$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex: {error}");
            return Vec::new();
        }
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok().map(|value| value.file_name()))
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| name_rx.is_match(name))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| format!("{TASKS_DIR}/{name}"))
        .collect()
}

fn asset_refs() -> Vec<(String, String)> {
    let rx = match Regex::new(ASSET_PATTERN) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {ASSET_PATTERN}: {error}");
            return Vec::new();
        }
    };
    let mut refs = Vec::new();
    for rel in tasks_sources() {
        let src = read(&rel);
        assert!(!src.is_empty(), "non-empty Tasks source file: {rel}");
        for found in rx.find_iter(&src) {
            refs.push((rel.clone(), found.as_str().to_string()));
        }
    }
    refs
}

#[test]
fn every_local_suite_asset_referenced_by_tasks_app_exists() {
    let sources = tasks_sources();
    assert!(
        sources.contains(&format!("{TASKS_DIR}/tasks.html")),
        "non-vacuity: tasks.html must be part of the scanned Tasks sources"
    );

    let refs = asset_refs();
    assert!(
        refs.len() >= 20,
        "non-vacuity: expected at least 20 local asset references in the Tasks app, found {}",
        refs.len()
    );

    let mut checked: BTreeSet<String> = BTreeSet::new();
    let mut missing: Vec<String> = Vec::new();
    for (file, asset) in &refs {
        let repo_path = format!("botui/ui{asset}");
        if checked.contains(&repo_path) {
            continue;
        }
        checked.insert(repo_path.clone());
        if !exists(&repo_path) {
            missing.push(format!("{file} -> {repo_path}"));
        }
    }
    assert!(
        missing.is_empty(),
        "missing /suite/ CSS/JS assets referenced by the Tasks app ({} distinct paths checked):\n  {}",
        checked.len(),
        missing.join("\n  ")
    );
}

#[test]
fn tasks_stats_callers_use_registered_route_and_dead_paths_are_absent() {
    let callers = [
        format!("{TASKS_DIR}/tasks-toasts_b.js"),
        format!("{TASKS_DIR}/tasks-scoped-filters.js"),
    ];
    for rel in callers {
        let src = read(&rel);
        assert!(
            src.contains("buildUrl(\"/api/ui/tasks/stats\", false)"),
            "{rel} must build the registered stats route /api/ui/tasks/stats"
        );
        assert!(
            src.contains("fetch(statsUrl"),
            "{rel} must fetch the resolved stats route URL"
        );
        assert!(
            !src.contains("/api/tasks/stats/json"),
            "{rel} must not keep the dead /api/tasks/stats/json URL"
        );
        assert!(
            src.contains("response.text()"),
            "{rel} must read the HTMX HTML fragment with response.text()"
        );
        assert!(
            src.contains("parseTaskStatsFragment("),
            "{rel} must turn the stats fragment into real numbers"
        );
    }

    let state = read(&format!("{TASKS_DIR}/tasks-scoped-state.js"));
    require_text(
        &state,
        "function parseTaskStatsFragment(html)",
        "the shared stats-fragment parser must ship in tasks-scoped-state.js",
    );
    require_text(
        &state,
        "doc.querySelector(\".task-stats\")",
        "the parser must read the .task-stats fragment emitted by handle_ui_tasks_stats",
    );

    for rel in tasks_sources() {
        let src = read(&rel);
        assert!(
            !src.contains("/api/tasks/stats/json"),
            "{rel} still references the dead /api/tasks/stats/json endpoint"
        );
        assert!(
            !src.contains("tasks-scoped-log-detail-terminal.css"),
            "{rel} still references the removed tasks-scoped-log-detail-terminal.css"
        );
    }

    let html = read(&format!("{TASKS_DIR}/tasks.html"));
    require_text(
        &html,
        "tasks-scoped-log-detail.css",
        "tasks.html must still load the shipped tasks-scoped-log-detail.css",
    );
}
