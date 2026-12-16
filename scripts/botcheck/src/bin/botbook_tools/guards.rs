//! BotBook guards: traceability checks for SUMMARY, links, versions and ports.

use crate::guards_core::{Violation, ViolationKey};
use crate::guards_links::{check_links, check_summary};
use crate::guards_ports::{check_port_table, check_ports, check_versions};
use crate::json::py_repr_str;
use crate::util::{copy_dir_all, read_lossy, repo_root, TempDir};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

const LABEL: &str = "botbook_guards";

pub(crate) fn run_all(root: &Path, book: &Path) -> Result<Vec<Violation>, String> {
    let mut violations = check_summary(book)?;
    violations.extend(check_links(book)?);
    violations.extend(check_versions(root, book)?);
    violations.extend(check_ports(book)?);
    violations.extend(check_port_table(root)?);
    violations.sort_by(|left, right| {
        (&left.path, left.line, &left.kind).cmp(&(&right.path, right.line, &right.kind))
    });
    Ok(violations)
}

struct AllowEntry {
    kind: String,
    path: String,
    detail: String,
    reason: String,
}

struct Allowlist {
    entries: Vec<AllowEntry>,
}

impl Allowlist {
    fn contains(&self, key: &ViolationKey) -> bool {
        self.entries.iter().any(|entry| {
            &entry.kind == &key.0 && &entry.path == &key.1 && &entry.detail == &key.2
        })
    }

    fn key(&self, entry: &AllowEntry) -> ViolationKey {
        (
            entry.kind.clone(),
            entry.path.clone(),
            entry.detail.clone(),
        )
    }
}

fn load_allowlist(root: &Path) -> Result<Allowlist, String> {
    let path = root.join("botbook").join("guards-allowlist.txt");
    let mut entries: Vec<AllowEntry> = Vec::new();
    if !path.is_file() {
        return Ok(Allowlist { entries });
    }
    let text = read_lossy(&path)?;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() < 4 {
            continue;
        }
        let kind = parts[0].trim().to_owned();
        let path_value = parts[1].trim().to_owned();
        let detail = parts[2].trim().to_owned();
        let reason = parts[3].trim().to_owned();
        if let Some(existing) = entries
            .iter_mut()
            .find(|entry| entry.kind == kind && entry.path == path_value && entry.detail == detail)
        {
            existing.reason = reason;
        } else {
            entries.push(AllowEntry {
                kind,
                path: path_value,
                detail,
                reason,
            });
        }
    }
    Ok(Allowlist { entries })
}

fn write_allowlist(root: &Path, entries: &[AllowEntry]) -> Result<(), String> {
    let path = root.join("botbook").join("guards-allowlist.txt");
    let mut sorted: Vec<&AllowEntry> = entries.iter().collect();
    sorted.sort_by(|left, right| {
        (&left.kind, &left.path, &left.detail).cmp(&(&right.kind, &right.path, &right.detail))
    });
    let mut lines = vec![
        "# BotBook guard allowlist (#2082). Reviewed debt, not a mute button.".to_owned(),
        "# Format: kind|path|detail|reason — the file may only shrink.".to_owned(),
        String::new(),
    ];
    for entry in sorted {
        lines.push(format!(
            "{}|{}|{}|{}",
            entry.kind, entry.path, entry.detail, entry.reason
        ));
    }
    fs::write(&path, format!("{}\n", lines.join("\n")))
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn format_key_list(keys: &[ViolationKey]) -> String {
    let parts: Vec<String> = keys
        .iter()
        .map(|(kind, path, detail)| {
            format!(
                "({}, {}, {})",
                py_repr_str(kind),
                py_repr_str(path),
                py_repr_str(detail)
            )
        })
        .collect();
    format!("[{}]", parts.join(", "))
}

fn self_test(root: &Path) -> i32 {
    let book_root = root.join("botbook").join("src");
    let temp = match TempDir::new("botbook-guards-") {
        Ok(temp) => temp,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let book = temp.path().join("src");
    if let Err(error) = copy_dir_all(&book_root, &book) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    let extra = book.join("extra");
    if let Err(error) = fs::create_dir_all(&extra) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    if let Err(error) = fs::write(extra.join("good.md"), "# Good\n\nBody text.\n") {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    if let Err(error) = fs::write(
        extra.join("empty.md"),
        "# Empty\n\nFiller body text long enough to pass the length gate.\n",
    ) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    let cases = [
        ("LINK_MISSING", "extra/bad-link.md", "# Bad link\n\nSee [missing](./does-not-exist.md).\n"),
        ("BAD_ANCHOR", "extra/bad-anchor.md", "# Bad anchor\n\nSee [wrong](./good.md#nope).\n"),
        ("VERSION_DRIFT", "extra/bad-version.md", "# Bad version\n\nGeneral Bots v6.4.0 shipped this.\n"),
        ("VERSION_DRIFT_BARE", "extra/bad-bare-version.md", "# Bad bare version\n\n7.0.0 shipped this.\n"),
        ("PORT_DRIFT", "extra/bad-port.md", "# Bad port\n\nThe botserver listens on port 9999.\n"),
        ("SUMMARY_EMPTY", "extra/empty.md", "# Empty\n"),
    ];
    let summary_path = book.join("SUMMARY.md");
    let mut summary = match read_lossy(&summary_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    summary.push_str("\n- [Good](./extra/good.md)\n- [Empty](./extra/empty.md)\n");
    for (_, rel, _) in &cases {
        summary.push_str(&format!("- [Injected](./{rel})\n"));
    }
    if let Err(error) = fs::write(&summary_path, summary) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    let baseline: HashSet<ViolationKey> = match run_all(root, &book) {
        Ok(violations) => violations.iter().map(Violation::key).collect(),
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let mut failures = Vec::new();
    for (kind, rel, body) in cases {
        let target = book.join(rel);
        if let Some(parent) = target.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
        }
        if let Err(error) = fs::write(&target, body) {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
        let fresh: HashSet<ViolationKey> = match run_all(root, &book) {
            Ok(violations) => violations
                .iter()
                .map(Violation::key)
                .filter(|key| !baseline.contains(key))
                .collect(),
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
        };
        let expected = kind.replace("_BARE", "");
        if !fresh.iter().any(|key| key.0 == expected) {
            failures.push(format!("{kind}: injected defect not reported"));
        }
        if kind != "SUMMARY_EMPTY" {
            let _ = fs::remove_file(&target);
        }
    }
    let leftover: Vec<ViolationKey> = match run_all(root, &book) {
        Ok(violations) => {
            let mut keys: Vec<ViolationKey> = violations
                .iter()
                .map(Violation::key)
                .filter(|key| !baseline.contains(key) && key.0 != "SUMMARY_EMPTY")
                .collect();
            keys.sort();
            keys.dedup();
            keys
        }
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    if !leftover.is_empty() {
        failures.push(format!("clean tree reports {}", format_key_list(&leftover)));
    }
    for failure in &failures {
        println!("self-test FAIL: {failure}");
    }
    println!(
        "self-test: {} cases, {} failure(s)",
        6,
        failures.len()
    );
    if failures.is_empty() { 0 } else { 1 }
}

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut prune = false;
    let mut self_test_flag = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--prune" => prune = true,
            "--self-test" => self_test_flag = true,
            other => {
                eprintln!("{LABEL}: error: unrecognized arguments: {other}");
                return 2;
            }
        }
    }
    let root = repo_root();
    if self_test_flag {
        return self_test(&root);
    }
    let book = root.join("botbook").join("src");
    let violations = match run_all(&root, &book) {
        Ok(violations) => violations,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let allow = match load_allowlist(&root) {
        Ok(allow) => allow,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let new: Vec<&Violation> = violations
        .iter()
        .filter(|item| !allow.contains(&item.key()))
        .collect();
    let violation_keys: HashSet<ViolationKey> =
        violations.iter().map(Violation::key).collect();
    let stale: Vec<ViolationKey> = allow
        .entries
        .iter()
        .map(|entry| allow.key(entry))
        .filter(|key| !violation_keys.contains(key))
        .collect();
    if prune {
        let stale_set: HashSet<ViolationKey> = stale.iter().cloned().collect();
        let remaining: Vec<AllowEntry> = allow
            .entries
            .into_iter()
            .filter(|entry| {
                !stale_set.contains(&(
                    entry.kind.clone(),
                    entry.path.clone(),
                    entry.detail.clone(),
                ))
            })
            .collect();
        if let Err(error) = write_allowlist(&root, &remaining) {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
        println!("pruned {} allowlist row(s)", stale.len());
        return 0;
    }
    for item in &new {
        println!("{}", item.render());
    }
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for item in &violations {
        *kinds.entry(item.kind.clone()).or_insert(0) += 1;
    }
    let summary = if kinds.is_empty() {
        "none".to_owned()
    } else {
        kinds
            .iter()
            .map(|(kind, count)| format!("{kind}={count}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!(
        "{LABEL}: {} known, {} new, {} stale allowlist row(s) — {summary}",
        violations.len(),
        new.len(),
        stale.len()
    );
    for (kind, path, detail) in stale.iter().take(10) {
        println!("  stale: {kind}|{path}|{detail} (run --prune)");
    }
    if check && !new.is_empty() {
        println!("{LABEL}: FAIL (fix the pages or add a reviewed allowlist row)");
        return 1;
    }
    0
}
