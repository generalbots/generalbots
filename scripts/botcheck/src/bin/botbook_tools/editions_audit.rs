//! Audit the redistribution ledger of legacy BotBook chapters into editions.

use crate::editions_i18n::{
    atlas_root, load, stage_locale, validate_edition_registry, validate_summary_links,
};
use crate::json::{py_repr_j, py_repr_list, py_repr_str, J};
use crate::util::{read_lossy, rel_posix, repo_root, sorted_dir_entries, TempDir};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

const LABEL: &str = "editions_audit";
const EDITION_IDS: [&str; 4] = ["lite", "standard", "ops", "dev"];
const GENERATED_PREFIXES: [&str; 3] = [
    "08-rest-api-tools/generated/",
    "04-basic-scripting/generated/",
    "12-ecosystem-reference/schema/",
];

fn published_chapters(root: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let summary = root.join("botbook").join("src").join("SUMMARY.md");
    let text = read_lossy(&summary)?;
    let pattern = Regex::new(r"\]\(\./?([^)#\s]+?\.md)(?:#[^)]*)?\)")
        .map_err(|error| error.to_string())?;
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        for captures in pattern.captures_iter(line) {
            if let Some(value) = captures.get(1) {
                let rel = value.as_str().to_owned();
                if seen.insert(rel.clone()) {
                    order.push(rel);
                }
            }
        }
    }
    let generated = order
        .iter()
        .filter(|rel| GENERATED_PREFIXES.iter().any(|prefix| rel.starts_with(prefix)))
        .cloned()
        .collect();
    Ok((order, generated))
}

fn edition_pages(root: &Path) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    let mut pages = BTreeMap::new();
    for edition in EDITION_IDS {
        let path = root
            .join("botbook")
            .join("editions")
            .join(edition)
            .join("toc.json");
        let data = load(&path)?;
        let mut edition_map = BTreeMap::new();
        let parts = data
            .get("parts")
            .and_then(J::as_arr)
            .ok_or_else(|| format!("{}: missing parts", path.display()))?;
        for part in parts {
            let entries = part
                .get("pages")
                .and_then(J::as_arr)
                .ok_or_else(|| format!("{}: missing pages", path.display()))?;
            for page in entries {
                let slug = page
                    .get("slug")
                    .and_then(J::as_str)
                    .ok_or_else(|| format!("{}: page missing slug", path.display()))?;
                let title = page
                    .get("titles")
                    .and_then(|titles| titles.get("en"))
                    .and_then(J::as_str)
                    .ok_or_else(|| format!("{}: page missing titles.en", path.display()))?;
                edition_map.insert(slug.to_owned(), title.to_owned());
            }
        }
        pages.insert(edition.to_owned(), edition_map);
    }
    Ok(pages)
}

fn audit(root: &Path, check: bool, quiet: bool, ledger_path: &Path) -> i32 {
    if !ledger_path.is_file() {
        eprintln!(
            "{LABEL}: {} is missing",
            rel_posix(ledger_path, root)
        );
        return 1;
    }
    let ledger = match fs::read_to_string(ledger_path)
        .map_err(|error| error.to_string())
        .and_then(|text| J::parse(&text).map_err(|error| error.to_string()))
    {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let canonical: Vec<String> = EDITION_IDS.iter().map(|value| (*value).to_owned()).collect();
    let declared = ledger.get("editions");
    let declared_ok = match declared {
        Some(J::Arr(values)) if values.len() == EDITION_IDS.len() => values
            .iter()
            .zip(EDITION_IDS.iter())
            .all(|(value, expected)| value.as_str() == Some(*expected)),
        _ => false,
    };
    if !declared_ok {
        let actual = declared.map_or_else(|| "None".to_owned(), py_repr_j);
        let message = format!(
            "{LABEL}: FAIL — absorbed.json editions must be exactly {}, got {actual}",
            py_repr_list(&canonical)
        );
        if !quiet {
            println!("{message}");
        }
        return 1;
    }

    let mut owners: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(entries) = ledger.get("owners").and_then(J::as_obj) {
        for (key, value) in entries {
            let rels = value
                .as_arr()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            owners.push((key.clone(), rels));
        }
    }
    owners.sort_by(|left, right| left.0.cmp(&right.0));
    let mut book_scope_set: BTreeSet<String> = BTreeSet::new();
    if let Some(entries) = ledger.get("book_scope").and_then(J::as_obj) {
        for (key, _) in entries {
            book_scope_set.insert(key.clone());
        }
    }
    let pages = match edition_pages(root) {
        Ok(pages) => pages,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };

    let (order, generated) = match published_chapters(root) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let generated_set: HashSet<String> = generated.iter().cloned().collect();
    let narrative: Vec<String> = order
        .iter()
        .filter(|rel| !generated_set.contains(*rel))
        .cloned()
        .collect();
    let narrative_set: HashSet<String> = narrative.iter().cloned().collect();
    let mut problems: Vec<String> = Vec::new();
    let mut owner_of: HashMap<String, String> = HashMap::new();
    let mut counts: HashMap<String, usize> = EDITION_IDS
        .iter()
        .map(|edition| ((*edition).to_owned(), 0usize))
        .collect();
    let edition_list = py_repr_list(&canonical);

    for (key, rels) in &owners {
        let (edition, page) = match key.split_once('/') {
            Some((left, right)) => (left, right),
            None => (key.as_str(), ""),
        };
        let Some(edition_pages) = pages.get(edition) else {
            problems.push(format!(
                "BAD_EDITION {key}: {} is not one of {edition_list}",
                py_repr_str(edition)
            ));
            continue;
        };
        if !edition_pages.contains_key(page) {
            problems.push(format!(
                "BAD_TARGET {key}: {edition} has no page {}",
                py_repr_str(page)
            ));
            continue;
        }
        if let Some(count) = counts.get_mut(edition) {
            *count += rels.len();
        }
        for rel in rels {
            if let Some(existing) = owner_of.get(rel) {
                problems.push(format!(
                    "DUPLICATE {rel}: listed under {existing} and {key}"
                ));
                continue;
            }
            if book_scope_set.contains(rel) {
                problems.push(format!(
                    "DUPLICATE {rel}: listed under {key} and as book-scope"
                ));
                continue;
            }
            if !narrative_set.contains(rel) {
                let why = if generated_set.contains(rel) {
                    "generated page"
                } else {
                    "not published in SUMMARY.md"
                };
                problems.push(format!("STALE {key}: {rel} is {why}"));
                continue;
            }
            owner_of.insert(rel.clone(), key.clone());
        }
    }
    for rel in &narrative {
        if !owner_of.contains_key(rel) && !book_scope_set.contains(rel) {
            problems.push(format!("UNASSIGNED {rel}: published chapter with no owner"));
        }
    }
    for rel in &book_scope_set {
        if !narrative_set.contains(rel) {
            problems.push(format!(
                "STALE book_scope: {rel} is not a published narrative chapter"
            ));
        }
    }
    if quiet {
        return if problems.is_empty() { 0 } else { 1 };
    }
    println!(
        "{LABEL}: {} narrative chapters ({} published, {} generated), {} assigned, {} book-scope, {} owner pages",
        narrative.len(),
        order.len(),
        generated.len(),
        owner_of.len(),
        book_scope_set.len(),
        owners.len()
    );
    for edition in EDITION_IDS {
        let count = counts.get(edition).copied().unwrap_or(0);
        let page_count = pages.get(edition).map_or(0, BTreeMap::len);
        println!(
            "  {edition:<9} {count:>4} chapters -> {page_count} edition pages"
        );
    }
    for problem in &problems {
        println!("{problem}");
    }
    if !problems.is_empty() {
        println!("{LABEL}: FAIL ({} problem(s))", problems.len());
        return if check { 1 } else { 0 };
    }
    println!("{LABEL}: OK — every narrative chapter has exactly one owner");
    0
}

fn self_test(root: &Path) -> i32 {
    let ledger = root
        .join("botbook")
        .join("editions")
        .join("absorbed.json");
    let temp = match TempDir::new("botbook-editions-audit-test-") {
        Ok(temp) => temp,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let path = temp.path().join("absorbed.json");
    let original_text = match fs::read_to_string(&ledger) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let data = match J::parse(&original_text) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let mut failures = Vec::new();
    let cases = [
        ("missing", vec!["dev"]),
        ("stale", vec!["lite", "standard", "ops", "dev", "future"]),
    ];
    for (label, editions) in cases {
        let mut mutated = data.clone();
        mutated.set(
            "editions",
            J::Arr(editions.iter().map(|value| J::Str((*value).to_owned())).collect()),
        );
        if let Err(error) = fs::write(&path, mutated.compact(true)) {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
        if audit(root, true, true, &path) == 0 {
            failures.push(label.to_owned());
        }
    }
    if let Err(error) = fs::write(&path, data.compact(true)) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    if audit(root, true, true, &path) != 0 {
        failures.push("valid".to_owned());
    }
    if !failures.is_empty() {
        println!("self-test FAIL: {}", failures.join(", "));
        return 1;
    }
    println!(
        "self-test: registry guard rejects missing/stale editions and accepts the canonical set"
    );
    0
}

fn preflight(root: &Path, quiet: bool) -> i32 {
    let editions = root.join("botbook").join("editions");
    let mut problems: Vec<String> = validate_edition_registry(&editions)
        .unwrap_or_else(|error| vec![error])
        .into_iter()
        .map(|problem| format!("registry: {problem}"))
        .collect();
    let entries = match sorted_dir_entries(&editions) {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let mut combinations = 0;
    for edition in entries {
        let toc = edition.join("toc.json");
        if !toc.is_file() {
            continue;
        }
        let data = match load(&toc) {
            Ok(data) => data,
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
        };
        let book = data.get("book").and_then(J::as_str).unwrap_or("").to_owned();
        let locales: Vec<String> = data
            .get("locales")
            .and_then(J::as_arr)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| entry.get("code").and_then(J::as_str))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        for locale in locales {
            combinations += 1;
            let temp = match TempDir::new(&format!(
                "botbook-preflight-{book}-{locale}-"
            )) {
                Ok(temp) => temp,
                Err(error) => {
                    problems.push(format!("{book}/{locale}: OSError: {error}"));
                    continue;
                }
            };
            let result = stage_locale(&data, &edition, &locale, temp.path(), &atlas_root(root))
                .and_then(|()| validate_summary_links(temp.path()));
            match result {
                Ok(missing) => {
                    if !missing.is_empty() {
                        let listed = missing.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                        problems.push(format!(
                            "{book}/{locale}: missing staged links: {listed}"
                        ));
                    }
                }
                Err(error) => {
                    problems.push(format!("{book}/{locale}: {error}"));
                }
            }
        }
    }
    if !quiet {
        println!("{LABEL}: preflighted {combinations} edition/locale inputs");
        for problem in &problems {
            println!("{problem}");
        }
        println!(
            "{LABEL}: {}",
            if problems.is_empty() {
                "PREFLIGHT OK"
            } else {
                "PREFLIGHT FAIL"
            }
        );
    }
    if problems.is_empty() { 0 } else { 1 }
}

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut quiet = false;
    let mut self_test_flag = false;
    let mut preflight_flag = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--quiet" => quiet = true,
            "--self-test" => self_test_flag = true,
            "--preflight" => preflight_flag = true,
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
    if preflight_flag {
        return preflight(&root, quiet);
    }
    let ledger = root
        .join("botbook")
        .join("editions")
        .join("absorbed.json");
    audit(&root, check, quiet, &ledger)
}
