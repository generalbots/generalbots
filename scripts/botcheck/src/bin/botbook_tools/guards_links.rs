//! SUMMARY and link guards.

use crate::guards_core::{page_files, violation, Violation, ALLOWED_ORPHANS};
use crate::util::{read_lossy, rel_posix};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn slugify(heading: &str) -> Result<String, String> {
    let text = heading.trim().to_lowercase().replace('`', "");
    let strip = Regex::new(r"[^\w\s-]").map_err(|error| error.to_string())?;
    let text = strip.replace_all(&text, "").into_owned();
    let spaces = Regex::new(r"\s+").map_err(|error| error.to_string())?;
    Ok(spaces.replace_all(&text, "-").into_owned())
}

pub(crate) fn published(book: &Path) -> Result<HashSet<String>, String> {
    let summary = book.join("SUMMARY.md");
    let text = if summary.is_file() {
        read_lossy(&summary)?
    } else {
        String::new()
    };
    let pattern = Regex::new(r"\]\((\./[^)#]+)\)").map_err(|error| error.to_string())?;
    let mut out = HashSet::new();
    for captures in pattern.captures_iter(&text) {
        if let Some(value) = captures.get(1) {
            let target = value.as_str();
            if target.len() >= 2 {
                out.insert(target[2..].to_owned());
            }
        }
    }
    Ok(out)
}

pub(crate) fn skip_target(target: &str) -> bool {
    ["http://", "https://", "mailto:", "#", "/"]
        .iter()
        .any(|prefix| target.starts_with(prefix))
}

pub(crate) fn check_summary(book: &Path) -> Result<Vec<Violation>, String> {
    let summary = book.join("SUMMARY.md");
    if !summary.is_file() {
        return Ok(vec![violation(
            "SUMMARY_MISSING",
            "botbook/src/SUMMARY.md",
            1,
            "SUMMARY.md",
            "file is absent",
        )]);
    }
    let link_re = Regex::new(r"\]\(([^)\s]+)\)").map_err(|error| error.to_string())?;
    let body_space = Regex::new(r"\s+").map_err(|error| error.to_string())?;
    let mut out = Vec::new();
    let text = read_lossy(&summary)?;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        for captures in link_re.captures_iter(line) {
            let Some(target_match) = captures.get(1) else {
                continue;
            };
            let target = target_match.as_str();
            if skip_target(target) {
                continue;
            }
            let path = if let Some(relative) = target.strip_prefix("./") {
                book.join(relative)
            } else {
                summary
                    .parent()
                    .map_or_else(|| PathBuf::from(target), |parent| parent.join(target))
            };
            let rel = if path != book && path.starts_with(book) {
                format!("botbook/src/{}", rel_posix(&path, book))
            } else {
                target.to_owned()
            };
            if !path.is_file() {
                out.push(violation(
                    "SUMMARY_MISSING",
                    &rel,
                    number,
                    target,
                    format!("chapter target {target} does not exist"),
                ));
                continue;
            }
            let body_text = read_lossy(&path)?;
            let body = body_space.replace_all(&body_text, "");
            if body.chars().count() < 40 {
                out.push(violation(
                    "SUMMARY_EMPTY",
                    &rel,
                    number,
                    target,
                    format!("chapter {target} has no body text"),
                ));
            }
        }
    }
    Ok(out)
}

pub(crate) fn resolved_path(raw: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(raw) {
        return canonical;
    }
    let base = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    crate::util::lexical_absolute(&base, raw)
}

pub(crate) fn relative_posix(relative: &Path) -> String {
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn check_links(book: &Path) -> Result<Vec<Violation>, String> {
    let known = published(book)?;
    let link_re = Regex::new(r"\]\(([^)\s]+)\)").map_err(|error| error.to_string())?;
    let heading_re = Regex::new(r"^(#{1,6})\s+(.*)$").map_err(|error| error.to_string())?;
    let pages = page_files(book);
    let mut headings: HashMap<String, HashSet<String>> = HashMap::new();
    for path in &pages {
        let rel = rel_posix(path, book);
        let text = read_lossy(path)?;
        let mut slugs = HashSet::new();
        for line in text.lines() {
            if let Some(captures) = heading_re.captures(line) {
                if let Some(heading) = captures.get(2) {
                    slugs.insert(slugify(heading.as_str())?);
                }
            }
        }
        headings.insert(rel, slugs);
    }
    let book_resolved = resolved_path(book);
    let mut out = Vec::new();
    for path in &pages {
        let rel = rel_posix(path, book);
        let text = read_lossy(path)?;
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            for captures in link_re.captures_iter(line) {
                let Some(target_match) = captures.get(1) else {
                    continue;
                };
                let target = target_match.as_str();
                if skip_target(target) {
                    continue;
                }
                let (file_part, anchor) = match target.split_once('#') {
                    Some((left, right)) => (left, right),
                    None => (target, ""),
                };
                if file_part.is_empty() {
                    continue;
                }
                let raw = path
                    .parent()
                    .map_or_else(|| PathBuf::from(file_part), |parent| parent.join(file_part));
                let resolved = resolved_path(&raw);
                let key = resolved
                    .strip_prefix(&book_resolved)
                    .ok()
                    .map(relative_posix);
                if !resolved.exists() {
                    out.push(violation(
                        "LINK_MISSING",
                        &format!("botbook/src/{rel}"),
                        number,
                        target,
                        format!("link target {target} does not exist"),
                    ));
                    continue;
                }
                if let Some(key_value) = &key {
                    if key_value.ends_with(".md")
                        && !known.contains(key_value)
                        && !ALLOWED_ORPHANS.contains(&key_value.as_str())
                    {
                        out.push(violation(
                            "LINK_UNPUBLISHED",
                            &format!("botbook/src/{rel}"),
                            number,
                            target,
                            format!("link target {target} is not in SUMMARY.md"),
                        ));
                        continue;
                    }
                }
                if !anchor.is_empty() {
                    if let Some(key_value) = &key {
                        if let Some(slugs) = headings.get(key_value) {
                            if !slugs.contains(anchor) {
                                out.push(violation(
                                    "BAD_ANCHOR",
                                    &format!("botbook/src/{rel}"),
                                    number,
                                    target,
                                    format!("anchor #{anchor} not found in {file_part}"),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}
