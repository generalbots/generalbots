//! Reviewed inventory for direct offline JavaScript regressions (#4167).
//!
//! Validation is static: it reads files and package/workflow metadata and never
//! imports or runs a candidate test.

mod sources;
#[cfg(test)]
mod tests;

use serde::Serialize;
use sources::{CatalogCase, EntryData, Execution};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const CANDIDATE_PREFIX: &str = "botui/ui/suite/tests/";
const CLASSIFICATIONS: &[&str] = &[
    "standalone-offline",
    "transitive-with-parent",
    "helper",
    "browser",
    "integration",
    "retired-with-replacement",
    "pending-review",
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Report {
    pub candidates: usize,
    pub reviewed: usize,
    pub scheduled: usize,
    pub pending_review: usize,
    pub npm_selected: usize,
    pub ci_selected: usize,
    pub botcheck_selected: usize,
    pub both_npm_ci: usize,
    pub npm_only: usize,
    pub ci_only: usize,
    pub neither_npm_ci: usize,
    pub package_direct_entries: usize,
    pub by_classification: BTreeMap<String, usize>,
    pub npm_only_paths: Vec<String>,
    pub ci_only_paths: Vec<String>,
    pub neither_paths: Vec<String>,
    pub retired_replacements: usize,
    pub retired_replacement_paths: Vec<String>,
}

pub fn is_candidate(path: &str) -> bool {
    match path.strip_prefix(CANDIDATE_PREFIX) {
        Some(name) => {
            !name.contains('/')
                && name.starts_with("issue_")
                && name.contains("offline")
                && name.ends_with(".js")
        }
        None => false,
    }
}

fn classify(entry: &EntryData) -> &str {
    entry.classification.as_str()
}

fn parse_execution(raw: &str) -> Result<Execution, String> {
    let mut execution = Execution::default();
    if raw.trim().is_empty() {
        return Err("execution must name a runner or 'none'".into());
    }
    for token in raw.split(',').map(str::trim) {
        if token.is_empty() {
            return Err("execution contains an empty token".into());
        }
        match token {
            "none" => {
                if execution.none {
                    return Err("duplicate execution token 'none'".into());
                }
                if execution.any() {
                    return Err("execution 'none' cannot be combined with a runner".into());
                }
                execution.none = true;
            }
            "npm" => {
                if execution.npm {
                    return Err("duplicate execution token 'npm'".into());
                }
                if execution.none {
                    return Err("execution 'none' cannot be combined with a runner".into());
                }
                execution.npm = true;
            }
            "ci" => {
                if execution.ci {
                    return Err("duplicate execution token 'ci'".into());
                }
                if execution.none {
                    return Err("execution 'none' cannot be combined with a runner".into());
                }
                execution.ci = true;
            }
            other => {
                if let Some(id) = other.strip_prefix("botcheck:") {
                    if id.is_empty()
                        || id.chars().any(char::is_whitespace)
                        || execution.botcheck.is_some()
                    {
                        return Err(format!("invalid botcheck execution token {other:?}"));
                    }
                    if execution.none {
                        return Err("execution 'none' cannot be combined with a runner".into());
                    }
                    execution.botcheck = Some(id.to_owned());
                } else {
                    return Err(format!("unknown execution token {other:?}"));
                }
            }
        }
    }
    if !execution.none && !execution.any() {
        return Err("execution must name a runner or 'none'".into());
    }
    if execution.none && execution.any() {
        return Err("execution 'none' cannot be combined with a runner".into());
    }
    Ok(execution)
}

fn validate_parents(
    root: &Path,
    entries: &BTreeMap<String, EntryData>,
    errors: &mut Vec<String>,
) {
    let mut parents = BTreeMap::<String, String>::new();
    for (path, entry) in entries {
        let parent = entry.parent.as_deref().map(sources::normalize_path);
        let parent = parent.filter(|value| !value.is_empty() && value.as_str() != "-");
        match parent {
            Some(parent) => {
                if !entries.contains_key(&parent) || !root.join(&parent).is_file() {
                    errors.push(format!("missing parent {parent} referenced by {path}"));
                }
                parents.insert(path.clone(), parent);
            }
            None if entry.disposition.trim() == "scheduled-by-parent" => {
                errors.push(format!(
                    "scheduled-by-parent offline entry requires a parent: {path}"
                ));
            }
            None if classify(entry) == "transitive-with-parent" => {
                errors.push(format!("transitive offline entry requires a parent: {path}"));
            }
            None => {}
        }
    }

    let mut reported = BTreeSet::new();
    for start in parents.keys() {
        let mut chain = Vec::<String>::new();
        let mut current = Some(start.as_str());
        while let Some(path) = current {
            if let Some(index) = chain.iter().position(|item| item == path) {
                let mut cycle = chain[index..].to_vec();
                let min_index = cycle
                    .iter()
                    .enumerate()
                    .min_by(|left, right| left.1.cmp(right.1))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                cycle.rotate_left(min_index);
                if let Some(first) = cycle.first().cloned() {
                    cycle.push(first);
                }
                let key = cycle.join(" -> ");
                if reported.insert(key.clone()) {
                    errors.push(format!("cyclic parent reference: {key}"));
                }
                break;
            }
            chain.push(path.to_owned());
            current = parents.get(path).map(String::as_str);
        }
    }
}

pub fn validate(root: &Path, paths: &[String]) -> Result<Report, String> {
    let manifest = sources::load_manifest(root)?;
    let normalized_paths: Vec<String> = paths
        .iter()
        .map(|path| sources::normalize_path(path))
        .collect();
    let candidates: BTreeSet<String> = normalized_paths
        .iter()
        .filter(|path| is_candidate(path.as_str()))
        .cloned()
        .collect();

    let package = sources::package_entries(root)?;
    let ci = sources::ci_entries(root)?;
    let catalog = sources::catalog_cases(root)?;
    let pending = sources::pending_entries(root)?;
    let replacements = sources::replacement_entries(root)?;

    let package_selected: BTreeSet<String> = package
        .iter()
        .filter(|path| is_candidate(path.as_str()))
        .cloned()
        .collect();
    let ci_selected: BTreeSet<String> = ci
        .iter()
        .filter(|path| is_candidate(path.as_str()))
        .cloned()
        .collect();
    let catalog_selected: BTreeSet<String> = catalog
        .iter()
        .map(|case: &CatalogCase| case.path.clone())
        .filter(|path| is_candidate(path.as_str()))
        .collect();
    let pending_selected: BTreeSet<String> = pending
        .iter()
        .filter(|path| is_candidate(path.as_str()))
        .cloned()
        .collect();

    let mut errors = Vec::<String>::new();
    for path in &candidates {
        if !root.join(path.as_str()).is_file() {
            errors.push(format!("missing offline regression candidate: {path}"));
        }
    }

    let mut entries = BTreeMap::<String, EntryData>::new();
    for entry in &manifest {
        let path = sources::normalize_path(&entry.path);
        if entries.contains_key(&path) {
            errors.push(format!("duplicate offline inventory path: {path}"));
            continue;
        }
        if !is_candidate(&path) {
            errors.push(format!("stale offline inventory entry: {path}"));
        } else if !root.join(path.as_str()).is_file() {
            errors.push(format!("stale offline inventory entry (missing file): {path}"));
        } else if !candidates.contains(&path) {
            errors.push(format!("stale offline inventory entry (not discovered): {path}"));
        }
        if !CLASSIFICATIONS.contains(&entry.classification.as_str()) {
            errors.push(format!(
                "unknown classification {:?} for {path}",
                entry.classification
            ));
        }
        let owner = entry.owner.trim();
        if owner.is_empty() || owner == "-" || owner.eq_ignore_ascii_case("unknown") {
            errors.push(format!("missing owner for {path}"));
        }
        let disposition = entry.disposition.trim();
        if disposition.is_empty() || disposition == "-" {
            errors.push(format!("missing disposition for {path}"));
        }
        match parse_execution(&entry.execution) {
            Ok(_) => {}
            Err(message) => errors.push(format!("invalid execution for {path}: {message}")),
        }
        entries.insert(path, entry.clone());
    }
    for path in &candidates {
        if !entries.contains_key(path) {
            errors.push(format!("unclassified offline regression candidate: {path}"));
        }
    }

    validate_parents(root, &entries, &mut errors);
    errors.extend(sources::validate_replacement_entries(
        root,
        &entries,
        &replacements,
    ));

    for path in &package {
        if !root.join(path.as_str()).is_file() {
            errors.push(format!("stale package test entry: {path}"));
        }
    }
    for path in &package_selected {
        if !candidates.contains(path) {
            errors.push(format!("stale package test entry: {path}"));
        }
    }
    for path in &ci_selected {
        if !candidates.contains(path) || !root.join(path.as_str()).is_file() {
            errors.push(format!("stale CI test entry: {path}"));
        }
    }
    for path in &catalog_selected {
        if !candidates.contains(path) || !root.join(path.as_str()).is_file() {
            errors.push(format!("stale botcheck catalog entry: {path}"));
        }
    }
    for path in &pending_selected {
        if !candidates.contains(path) || !root.join(path.as_str()).is_file() {
            errors.push(format!("stale pending catalog entry: {path}"));
        }
    }

    let catalog_by_path: BTreeMap<String, String> = catalog
        .iter()
        .filter(|case| is_candidate(&case.path))
        .map(|case| (case.path.clone(), case.id.clone()))
        .collect();

    for (path, entry) in &entries {
        let execution = match parse_execution(&entry.execution) {
            Ok(execution) => execution,
            Err(_) => continue,
        };
        if execution.npm != package_selected.contains(path) {
            errors.push(format!("inventory npm execution drift for {path}"));
        }
        if execution.ci != ci_selected.contains(path) {
            errors.push(format!("inventory CI execution drift for {path}"));
        }
        let catalog_id = catalog_by_path.get(path).map(String::as_str);
        if execution.botcheck.as_deref() != catalog_id {
            errors.push(format!("inventory botcheck execution drift for {path}"));
        }
        let scheduled = entry.disposition.trim() == "scheduled";
        if scheduled && !execution.any() {
            errors.push(format!("scheduled inventory entry has no runner: {path}"));
        }
        if !scheduled && execution.any() {
            errors.push(format!(
                "non-scheduled inventory entry still names a runner: {path}"
            ));
        }
    }

    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }

    let both: BTreeSet<String> = package_selected
        .intersection(&ci_selected)
        .cloned()
        .collect();
    let npm_only: Vec<String> = package_selected
        .difference(&ci_selected)
        .cloned()
        .collect();
    let ci_only: Vec<String> = ci_selected
        .difference(&package_selected)
        .cloned()
        .collect();
    let selected_either: BTreeSet<String> = package_selected
        .union(&ci_selected)
        .cloned()
        .collect();
    let neither: Vec<String> = candidates
        .difference(&selected_either)
        .cloned()
        .collect();

    let mut by_classification = BTreeMap::<String, usize>::new();
    let mut scheduled = 0;
    let mut pending_review = 0;
    for entry in entries.values() {
        *by_classification
            .entry(entry.classification.clone())
            .or_default() += 1;
        if matches!(
            entry.disposition.trim(),
            "scheduled" | "scheduled-by-parent"
        ) {
            scheduled += 1;
        }
        if entry.classification == "pending-review"
            || entry.disposition.trim() == "pending-review"
        {
            pending_review += 1;
        }
    }

    let retired_replacement_paths: Vec<String> = replacements
        .iter()
        .map(|item| sources::normalize_path(&item.former_path))
        .collect();

    Ok(Report {
        candidates: candidates.len(),
        reviewed: entries.len(),
        scheduled,
        pending_review,
        npm_selected: package_selected.len(),
        ci_selected: ci_selected.len(),
        botcheck_selected: catalog_selected.len(),
        both_npm_ci: both.len(),
        npm_only: npm_only.len(),
        ci_only: ci_only.len(),
        neither_npm_ci: neither.len(),
        package_direct_entries: package.len(),
        by_classification,
        npm_only_paths: npm_only,
        ci_only_paths: ci_only,
        neither_paths: neither,
        retired_replacements: replacements.len(),
        retired_replacement_paths,
    })
}

pub fn print_report(report: &Report, json: bool) -> Result<(), String> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(report).map_err(|error| error.to_string())?
        );
    } else {
        println!(
            "offline inventory: {} candidates reviewed ({} scheduled, {} pending review)",
            report.candidates, report.scheduled, report.pending_review
        );
        println!(
            "retired replacements: {} (reviewed Rust ports)",
            report.retired_replacements
        );
        println!(
            "selection: npm={} ci={} botcheck={} both={} npm-only={} ci-only={} neither={} (package entries={})",
            report.npm_selected,
            report.ci_selected,
            report.botcheck_selected,
            report.both_npm_ci,
            report.npm_only,
            report.ci_only,
            report.neither_npm_ci,
            report.package_direct_entries
        );
        for (classification, count) in &report.by_classification {
            println!("  {classification}: {count}");
        }
    }
    Ok(())
}
