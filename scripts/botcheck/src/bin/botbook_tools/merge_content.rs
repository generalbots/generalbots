//! Merge content.en.p*.json part files into an edition's toc.json page_content.

use crate::json::{py_repr_list, J};
use crate::util::{glob_matching_files, repo_root, word_count};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;

const USAGE: &str = "Merge content.en.p*.json part files into an edition's toc.json page_content.\n\nUsage:\n    python3 scripts/merge_botbook_edition_content.py lite\n    python3 scripts/merge_botbook_edition_content.py standard ops dev lite\n\nReads botbook/editions/<book>/content.en.p*.json (slug -> English markdown),\nvalidates coverage against the TOC, writes page_content[slug][\"en\"], and keeps\na backup of the previous toc.json next to it.\n";

fn merge(root: &std::path::Path, book: &str) -> i32 {
    let edition = root.join("botbook").join("editions").join(book);
    let toc_path = edition.join("toc.json");
    let text = match fs::read_to_string(&toc_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("merge[{book}]: {error}");
            return 1;
        }
    };
    let mut data = match J::parse(&text) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("merge[{book}]: {error}");
            return 1;
        }
    };

    let mut toc_slugs: Vec<String> = Vec::new();
    let parts = match data.get("parts").and_then(J::as_arr) {
        Some(parts) => parts.to_vec(),
        None => {
            eprintln!("merge[{book}]: toc.json has no parts");
            return 1;
        }
    };
    for part in &parts {
        let Some(pages) = part.get("pages").and_then(J::as_arr) else {
            continue;
        };
        for page in pages {
            let Some(slug) = page.get("slug").and_then(J::as_str) else {
                eprintln!("merge[{book}]: page missing slug");
                return 1;
            };
            toc_slugs.push(slug.to_owned());
        }
    }
    let toc_set: HashSet<String> = toc_slugs.iter().cloned().collect();
    if toc_set.len() != toc_slugs.len() {
        eprintln!("{book}: duplicate slugs in TOC");
        return 1;
    }

    let mut bodies: BTreeMap<String, String> = BTreeMap::new();
    let part_files = glob_matching_files(&edition, "content.en.p", ".json");
    if part_files.is_empty() {
        eprintln!("merge[{book}]: no content.en.p*.json files found");
        return 1;
    }
    for path in part_files {
        let chunk_text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("merge[{book}]: {error}");
                return 1;
            }
        };
        let chunk = match J::parse(&chunk_text) {
            Ok(J::Obj(entries)) => entries,
            Ok(_) => {
                eprintln!(
                    "merge[{book}]: {} is not a JSON object",
                    path.display()
                );
                return 1;
            }
            Err(error) => {
                eprintln!("merge[{book}]: {error}");
                return 1;
            }
        };
        for (slug, body) in chunk {
            if bodies.contains_key(&slug) {
                eprintln!("merge[{book}]: {slug} defined twice");
                return 1;
            }
            if !toc_set.contains(&slug) {
                eprintln!("merge[{book}]: {slug} is not in the TOC");
                return 1;
            }
            let body_text = match body {
                J::Str(value) if !value.trim().is_empty() => value.trim().to_owned(),
                _ => {
                    eprintln!("merge[{book}]: {slug} has an empty body");
                    return 1;
                }
            };
            bodies.insert(slug, body_text);
        }
    }

    let mut missing: Vec<String> = toc_set
        .iter()
        .filter(|slug| !bodies.contains_key(*slug))
        .cloned()
        .collect();
    missing.sort();
    if !missing.is_empty() {
        eprintln!(
            "merge[{book}]: missing pages: {}",
            py_repr_list(&missing)
        );
        return 1;
    }

    let backup: PathBuf = std::path::Path::new("/tmp").join(format!("botbook-{book}-toc.json.bak"));
    if let Err(error) = fs::copy(&toc_path, &backup) {
        eprintln!("merge[{book}]: cannot back up toc.json: {error}");
        return 1;
    }

    if data.get("page_content").is_none() {
        data.set("page_content", J::Obj(Vec::new()));
    }
    let Some(page_content) = data.get_mut("page_content").and_then(J::ensure_obj) else {
        eprintln!("merge[{book}]: page_content is not an object");
        return 1;
    };
    let mut changed = 0usize;
    let mut words_before = 0usize;
    let mut words_after = 0usize;
    for slug in &toc_slugs {
        let Some(body) = bodies.get(slug) else {
            eprintln!("merge[{book}]: missing body for {slug}");
            return 1;
        };
        let index = match page_content.iter().position(|(key, _)| key == slug) {
            Some(index) => index,
            None => {
                page_content.push((slug.clone(), J::Obj(Vec::new())));
                page_content.len() - 1
            }
        };
        let Some(entry) = page_content.get_mut(index).map(|(_, value)| value) else {
            eprintln!("merge[{book}]: missing page_content entry for {slug}");
            return 1;
        };
        if !matches!(&*entry, J::Obj(_)) {
            eprintln!("merge[{book}]: page_content entry for {slug} is not an object");
            return 1;
        }
        let old = entry
            .get("en")
            .and_then(J::as_str)
            .unwrap_or("")
            .to_owned();
        words_before += word_count(&old);
        words_after += word_count(body);
        if old.trim() != body.as_str() {
            changed += 1;
        }
        entry.set("en", J::Str(body.clone()));
    }

    let output = format!("{}\n", data.pretty(false));
    if let Err(error) = fs::write(&toc_path, output) {
        eprintln!("merge[{book}]: {error}");
        return 1;
    }
    let mut counts: Vec<usize> = toc_slugs
        .iter()
        .filter_map(|slug| bodies.get(slug).map(|body| word_count(body)))
        .collect();
    counts.sort_unstable();
    if counts.is_empty() {
        eprintln!("merge[{book}]: TOC has no pages");
        return 1;
    }
    let minimum = counts[0];
    let median = counts[counts.len() / 2];
    let maximum = counts[counts.len() - 1];
    println!(
        "merge[{book}]: {} pages ({changed} changed), words {words_before} -> {words_after}, min {minimum} / median {median} / max {maximum} (backup: {})",
        bodies.len(),
        backup.display()
    );
    0
}

pub fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("{USAGE}");
        return 2;
    }
    let root = repo_root();
    for book in args {
        let code = merge(&root, book);
        if code != 0 {
            return code;
        }
    }
    0
}
