//! Shared BotBook edition registry, locale staging and SUMMARY validation.

use crate::json::{py_repr_j, py_repr_str, J};
use crate::util::{
    copy_dir_all, glob_edition_tocs, read_strict, TempDir,
};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const SUMMARY_LINK_RE: &str = r"\]\(([^)#\s]+\.md)(?:#[^)]*)?\)";

pub fn load(path: &Path) -> Result<J, String> {
    let text = read_strict(path)?;
    J::parse(&text).map_err(|error| error.to_string())
}

pub fn edition_title(book: &str) -> Option<&'static str> {
    match book {
        "lite" => Some("GB Lite"),
        "standard" => Some("General Bots"),
        "ops" => Some("Running General Bots"),
        "dev" => Some("General Bots for developers"),
        _ => None,
    }
}

pub fn expected_editions() -> [&'static str; 4] {
    ["lite", "standard", "ops", "dev"]
}

pub fn edition_ids(editions: &Path) -> Result<Vec<String>, String> {
    let tocs = glob_edition_tocs(editions);
    let mut ids = Vec::new();
    for toc in tocs {
        let parent = toc
            .parent()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        if let Some(id) = parent {
            ids.push(id);
        }
    }
    ids.sort();
    Ok(ids)
}

pub fn validate_edition_registry(editions: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let mut seen_books: BTreeMap<String, String> = BTreeMap::new();
    let mut registered: BTreeSet<String> = BTreeSet::new();
    let tocs = glob_edition_tocs(editions);
    for toc in tocs {
        let edition_id = toc
            .parent()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let data = match fs::read_to_string(&toc) {
            Ok(text) => match J::parse(&text) {
                Ok(value) => value,
                Err(error) => {
                    problems.push(format!("{edition_id}: invalid toc.json: {error}"));
                    continue;
                }
            },
            Err(error) => {
                problems.push(format!("{edition_id}: invalid toc.json: {error}"));
                continue;
            }
        };
        let book = match data.get("book") {
            Some(J::Str(value)) if !value.is_empty() => value.clone(),
            _ => {
                problems.push(format!("{edition_id}: missing book id"));
                continue;
            }
        };
        registered.insert(edition_id.clone());
        if book != edition_id {
            problems.push(format!(
                "{edition_id}: book id {} does not match directory",
                py_repr_str(&book)
            ));
        }
        if let Some(existing) = seen_books.get(&book) {
            problems.push(format!(
                "{edition_id}: book id {} duplicates {existing}",
                py_repr_str(&book)
            ));
        } else {
            seen_books.insert(book.clone(), edition_id.clone());
        }
        if edition_title(&book).is_none() {
            problems.push(format!(
                "{edition_id}: no public title registered for {}",
                py_repr_str(&book)
            ));
        }
        let default = data.get("default_locale");
        let locales = data.get("locales");
        let codes: Vec<Option<&J>> = match locales {
            Some(J::Arr(entries)) => entries
                .iter()
                .map(|entry| match entry {
                    J::Obj(_) => entry.get("code"),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let valid_codes = matches!(locales, Some(J::Arr(_)))
            && !codes.is_empty()
            && codes.iter().all(|code| match code {
                Some(J::Str(text)) => !text.is_empty(),
                _ => false,
            });
        if !valid_codes {
            problems.push(format!("{edition_id}: locales must contain non-empty codes"));
        } else {
            let keys: Vec<String> = codes.iter().map(|code| code_key(*code)).collect();
            let unique: BTreeSet<&String> = keys.iter().collect();
            if keys.len() != unique.len() {
                problems.push(format!("{edition_id}: duplicate locale code"));
            }
            let default_key = code_key(default);
            if !keys.contains(&default_key) {
                let rendered = default.map_or_else(|| "None".to_owned(), py_repr_j);
                problems.push(format!(
                    "{edition_id}: default locale {rendered} is not registered"
                ));
            }
        }
        if !valid_codes {
            let default_key = code_key(default);
            let keys: Vec<String> = codes.iter().map(|code| code_key(*code)).collect();
            if !keys.contains(&default_key) {
                let rendered = default.map_or_else(|| "None".to_owned(), py_repr_j);
                problems.push(format!(
                    "{edition_id}: default locale {rendered} is not registered"
                ));
            }
        }
    }
    let expected: BTreeSet<String> = expected_editions()
        .iter()
        .map(|value| (*value).to_owned())
        .collect();
    for edition in expected.difference(&registered) {
        problems.push(format!("{edition}: missing toc.json"));
    }
    for edition in registered.difference(&expected) {
        problems.push(format!("{edition}: unexpected public edition"));
    }
    Ok(problems)
}

pub fn code_key(value: Option<&J>) -> String {
    match value {
        None => "None".to_owned(),
        Some(J::Str(text)) => format!("S:{text}"),
        Some(other) => format!("J:{}", other.compact(true)),
    }
}

pub fn summary_path(edition: &Path, locale: &str, default: &str) -> PathBuf {
    if locale == default {
        edition.join("SUMMARY.md")
    } else {
        edition.join(format!("SUMMARY.{locale}.md"))
    }
}

pub fn write_book_toml(path: &Path, locale: &str, title: &str, book: &str) -> Result<(), String> {
    let content = format!(
        "[book]\ntitle = \"{title}\"\nauthors = [\"General Bots Team\"]\nlanguage = \"{locale}\"\nsrc = \"src\"\n\n[build]\nbuild-dir = \"book\"\n\n[output.html]\ndefault-theme = \"light\"\npreferred-dark-theme = \"navy\"\nsite-url = \"/{book}/{locale}/\"\n"
    );
    fs::write(path, content).map_err(|error| format!("{}: {error}", path.display()))
}

fn key_error(key: &str) -> String {
    format!("KeyError: {}", py_repr_str(key))
}

fn value_error(message: &str) -> String {
    format!("TypeError: {message}")
}

fn field<'a>(value: &'a J, key: &str) -> Result<&'a J, String> {
    value.get(key).ok_or_else(|| key_error(key))
}

fn index_field<'a>(value: &'a J, key: &str) -> Result<&'a J, String> {
    value.get(key).ok_or_else(|| key_error(key))
}

fn string_at<'a>(value: &'a J, key: &str) -> Result<&'a str, String> {
    match index_field(value, key)? {
        J::Str(text) => Ok(text),
        _ => Err(value_error(&format!("{key} must be a string"))),
    }
}

pub fn stage_locale(
    data: &J,
    edition: &Path,
    locale: &str,
    stage: &Path,
    atlas_root: &Path,
) -> Result<(), String> {
    let src = stage.join("src");
    fs::create_dir_all(&src).map_err(|error| format!("OSError: {error}"))?;
    let default = string_at(data, "default_locale")?;
    let summary = summary_path(edition, locale, default);
    fs::copy(&summary, src.join("SUMMARY.md")).map_err(|error| {
        format!(
            "FileNotFoundError: {} ({error})",
            summary.display()
        )
    })?;

    let source = edition.join("src");
    if source.exists() {
        copy_dir_all(&source, &src).map_err(|error| format!("OSError: {error}"))?;
    }

    let content = data.get("content").filter(|value| value.is_truthy());
    let parts = field(data, "parts")?
        .as_arr()
        .ok_or_else(|| value_error("parts must be a list"))?;
    for part in parts {
        let pages = field(part, "pages")?
            .as_arr()
            .ok_or_else(|| value_error("pages must be a list"))?;
        for page in pages {
            let slug = string_at(page, "slug")?;
            let target = src.join(format!("{slug}.md"));
            if target.exists() {
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| format!("OSError: {error}"))?;
            }
            let title = {
                let titles = field(page, "titles")?;
                string_at(titles, locale)?.to_owned()
            };
            let override_text = data
                .get("page_content")
                .and_then(|value| value.get(slug))
                .and_then(|value| value.get(locale))
                .filter(|value| value.is_truthy());
            let body = if let Some(override_value) = override_text {
                let Some(text) = override_value.as_str() else {
                    return Err(value_error("page_content override must be a string"));
                };
                format!("# {title}\n\n{text}\n")
            } else if let Some(content_value) = content {
                let intro = {
                    let intro_map = field(content_value, "intro")?;
                    string_at(intro_map, locale)?.replace("[[TITLE]]", &title)
                };
                let heading = {
                    let heading_map = field(content_value, "learn_heading")?;
                    string_at(heading_map, locale)?.to_owned()
                };
                let bullets = {
                    let bullets_map = field(content_value, "bullets")?;
                    let items = bullets_map.get(locale).and_then(J::as_arr).ok_or_else(|| {
                        key_error(locale)
                    })?;
                    let mut lines = Vec::new();
                    for item in items {
                        let item_text = item
                            .as_str()
                            .ok_or_else(|| value_error("bullet must be a string"))?;
                        lines.push(format!("- {item_text}"));
                    }
                    lines.join("\n")
                };
                format!("# {title}\n\n{intro}\n\n## {heading}\n\n{bullets}\n")
            } else {
                let preview = {
                    let notices = field(data, "notices")?;
                    let preview_map = field(notices, "preview")?;
                    string_at(preview_map, locale)?.to_owned()
                };
                format!(
                    "# {title}\n\n> {preview}\n\n## What this chapter will cover\n\nThis chapter is being migrated into the new BotBook structure.\n"
                )
            };
            fs::write(&target, body).map_err(|error| format!("OSError: {error}"))?;
        }
    }

    let atlas = atlas_root.join("dist").join(locale);
    if atlas.exists() {
        copy_dir_all(&atlas, &src.join("assets").join("screen-atlas"))
            .map_err(|error| format!("OSError: {error}"))?;
    }

    let book = string_at(data, "book")?;
    let title = edition_title(book).unwrap_or(book);
    write_book_toml(
        &stage.join("book.toml"),
        locale,
        &format!("{title} ({locale})"),
        book,
    )?;
    Ok(())
}

pub fn validate_summary_links(stage: &Path) -> Result<Vec<String>, String> {
    let summary = stage.join("src").join("SUMMARY.md");
    let text = read_strict(&summary).map_err(|error| format!("OSError: {error}"))?;
    let pattern = Regex::new(SUMMARY_LINK_RE).map_err(|error| error.to_string())?;
    let mut missing = Vec::new();
    for captures in pattern.captures_iter(&text) {
        if let Some(target) = captures.get(1) {
            let target = target.as_str();
            let candidate = summary
                .parent()
                .map_or_else(|| PathBuf::from(target), |parent| parent.join(target));
            if !candidate.is_file() {
                missing.push(target.to_owned());
            }
        }
    }
    Ok(missing)
}

pub fn atlas_root(root: &Path) -> PathBuf {
    root.join("botbook")
        .join("src")
        .join("common")
        .join("screen-atlas")
}

pub fn build_locale(
    root: &Path,
    data: &J,
    edition: &Path,
    locale: &str,
    label: &str,
) -> i32 {
    let book = data.get("book").and_then(J::as_str).unwrap_or("");
    let dest = root.join("botbook").join("book").join(book).join(locale);
    let temp = match TempDir::new(&format!("botbook-{book}-{locale}-")) {
        Ok(temp) => temp,
        Err(error) => {
            eprintln!("{label}: {book}/{locale}: {error}");
            return 1;
        }
    };
    let stage = temp.path();
    if let Err(error) = stage_locale(data, edition, locale, stage, &atlas_root(root)) {
        eprintln!("{label}: {book}/{locale}: {error}");
        return 1;
    }
    match validate_summary_links(stage) {
        Ok(missing) if !missing.is_empty() => {
            eprintln!(
                "{label}: {book}/{locale}: SUMMARY has {} missing link(s): {}",
                missing.len(),
                missing.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            );
            return 1;
        }
        Ok(_) => {}
        Err(error) => {
            eprintln!("{label}: {book}/{locale}: {error}");
            return 1;
        }
    }
    let status = Command::new("mdbook")
        .arg("build")
        .arg(stage)
        .arg("-d")
        .arg(&dest)
        .status();
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("{label}: mdbook build failed ({status})");
            return 1;
        }
        Err(error) => {
            eprintln!("{label}: mdbook build failed: {error}");
            return 1;
        }
    }
    if !dest.join("index.html").is_file() {
        eprintln!("{label}: {book}/{locale}: missing index");
        return 1;
    }
    if !crate::util::has_child_matching(&dest, "searchindex", ".js") {
        eprintln!("{label}: {book}/{locale}: missing search index");
        return 1;
    }
    let pages = crate::util::count_files_recursive(&dest, "html");
    println!("{label}: {book}/{locale}: {pages} HTML pages");
    0
}

pub fn edition_paths_for_clean(root: &Path, ids: &[String]) -> Result<(), String> {
    for id in ids {
        crate::util::remove_dir_all(&root.join("botbook").join("book").join(id));
    }
    Ok(())
}
