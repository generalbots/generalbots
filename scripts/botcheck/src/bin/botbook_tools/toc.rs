//! Generate per-locale SUMMARY files for the Dev book and every edition.

use crate::editions_i18n::code_key;
use crate::json::{py_repr_j, py_repr_list, py_repr_str, J};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

struct LocaleCode {
    key: String,
    plain: Option<String>,
    rendered: String,
}

fn rendered_value(value: Option<&J>) -> String {
    match value {
        Some(item) => py_repr_j(item),
        None => "None".to_owned(),
    }
}

fn locale_codes(data: &J) -> Vec<LocaleCode> {
    let Some(entries) = data.get("locales").and_then(J::as_arr) else {
        return Vec::new();
    };
    let mut codes = Vec::new();
    for entry in entries {
        let value = match entry {
            J::Obj(_) => entry.get("code"),
            _ => None,
        };
        codes.push(LocaleCode {
            key: code_key(value),
            plain: value.and_then(J::as_str).map(str::to_owned),
            rendered: rendered_value(value),
        });
    }
    codes
}

pub(crate) fn locale_strings(data: &J) -> Vec<String> {
    locale_codes(data)
        .into_iter()
        .filter_map(|code| code.plain)
        .collect()
}

fn part_id_repr(part: &J) -> String {
    rendered_value(part.get("id"))
}

fn page_id_repr(page: &J) -> String {
    rendered_value(page.get("id"))
}

fn has_title(titles: &J, code: &LocaleCode) -> bool {
    code.plain
        .as_deref()
        .and_then(|name| titles.get(name))
        .is_some_and(J::is_truthy)
}

fn unknown_locales(titles: &J, codes: &[LocaleCode]) -> Vec<String> {
    let known: HashSet<&str> = codes
        .iter()
        .filter_map(|code| code.plain.as_deref())
        .collect();
    let mut extra: Vec<String> = titles
        .as_obj()
        .map(|entries| {
            entries
                .iter()
                .filter(|(key, _)| !known.contains(key.as_str()))
                .map(|(key, _)| key.clone())
                .collect()
        })
        .unwrap_or_default();
    extra.sort();
    extra
}

fn wrong_locale_set(titles: &J, codes: &[LocaleCode]) -> bool {
    if codes.iter().any(|code| code.plain.is_none()) {
        return true;
    }
    let code_set: HashSet<&str> = codes
        .iter()
        .filter_map(|code| code.plain.as_deref())
        .collect();
    let title_entries = match titles.as_obj() {
        Some(entries) => entries,
        None => return true,
    };
    if title_entries.len() != code_set.len() {
        return true;
    }
    title_entries
        .iter()
        .any(|(key, _)| !code_set.contains(key.as_str()))
}

pub(crate) fn validate_dev(data: &J) -> Vec<String> {
    let mut errors = Vec::new();
    let codes = locale_codes(data);
    if codes.is_empty() {
        return vec!["toc.json: no locales".to_owned()];
    }
    let unique: HashSet<&String> = codes.iter().map(|code| &code.key).collect();
    if unique.len() != codes.len() {
        errors.push("toc.json: duplicate locale code".to_owned());
    }
    let default = data.get("default_locale");
    let default_key = code_key(default);
    if !codes.iter().any(|code| code.key == default_key) {
        errors.push(format!(
            "toc.json: default_locale {} is not in locales",
            rendered_value(default)
        ));
    }
    let empty = J::Obj(Vec::new());
    let mut part_ids = HashSet::new();
    let mut slugs = HashSet::new();
    let mut page_count = 0usize;
    let parts = data.get("parts").and_then(J::as_arr).unwrap_or(&[]);
    for part in parts {
        let part_repr = part_id_repr(part);
        let part_id = part.get("id");
        if !part_id.is_some_and(J::is_truthy) {
            errors.push("toc.json: part without id".to_owned());
        } else {
            let key = part_id.map(|value| value.compact(true)).unwrap_or_default();
            if !part_ids.insert(key) {
                errors.push(format!("toc.json: duplicate part id {part_repr}"));
            }
        }
        let titles = part.get("titles").unwrap_or(&empty);
        for code in &codes {
            if !has_title(titles, code) {
                errors.push(format!(
                    "toc.json: part {part_repr} missing title for {}",
                    code.rendered
                ));
            }
        }
        let extra = unknown_locales(titles, &codes);
        if !extra.is_empty() {
            errors.push(format!(
                "toc.json: part {part_repr} has unknown locales {}",
                py_repr_list(&extra)
            ));
        }
        for page in part
            .get("pages")
            .and_then(J::as_arr)
            .unwrap_or(&[])
        {
            page_count += 1;
            let page_repr = page_id_repr(page);
            let page_id = page.get("id");
            let slug = page.get("slug");
            if !page_id.is_some_and(J::is_truthy) {
                errors.push(format!(
                    "toc.json: page without id in {part_repr}"
                ));
            }
            if !slug.is_some_and(J::is_truthy) {
                errors.push(format!("toc.json: page {page_repr} missing slug"));
            } else {
                let slug_text = slug
                    .map(|value| match value {
                        J::Str(text) => text.clone(),
                        other => other.compact(true),
                    })
                    .unwrap_or_default();
                if !slugs.insert(slug_text) {
                    errors.push(format!(
                        "toc.json: duplicate slug {}",
                        rendered_value(slug)
                    ));
                }
            }
            let ptitles = page.get("titles").unwrap_or(&empty);
            for code in &codes {
                if !has_title(ptitles, code) {
                    errors.push(format!(
                        "toc.json: page {page_repr} missing title for {}",
                        code.rendered
                    ));
                }
            }
            let pextra = unknown_locales(ptitles, &codes);
            if !pextra.is_empty() {
                errors.push(format!(
                    "toc.json: page {page_repr} has unknown locales {}",
                    py_repr_list(&pextra)
                ));
            }
        }
    }
    if page_count == 0 {
        errors.push("toc.json: no pages".to_owned());
    }
    errors
}

pub(crate) fn validate_edition(data: &J, label: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let codes = locale_codes(data);
    if codes.is_empty() {
        return vec![format!("{label}: no locales")];
    }
    let unique: HashSet<&String> = codes.iter().map(|code| &code.key).collect();
    if unique.len() != codes.len() {
        errors.push(format!("{label}: duplicate locale code"));
    }
    let default = data.get("default_locale");
    let default_key = code_key(default);
    if !codes.iter().any(|code| code.key == default_key) {
        errors.push(format!(
            "{label}: default_locale {} is not in locales",
            rendered_value(default)
        ));
    }
    let empty = J::Obj(Vec::new());
    let mut part_ids = HashSet::new();
    let mut slugs = HashSet::new();
    let parts = data.get("parts").and_then(J::as_arr).unwrap_or(&[]);
    for part in parts {
        let part_repr = part_id_repr(part);
        let part_id = part.get("id");
        if !part_id.is_some_and(J::is_truthy) {
            errors.push(format!("{label}: part without id"));
        } else {
            let key = part_id.map(|value| value.compact(true)).unwrap_or_default();
            if !part_ids.insert(key) {
                errors.push(format!("{label}: duplicate part id {part_repr}"));
            }
        }
        let titles = part.get("titles").unwrap_or(&empty);
        for code in &codes {
            if !has_title(titles, code) {
                errors.push(format!(
                    "{label}: part {part_repr} missing title for {}",
                    code.rendered
                ));
            }
        }
        if wrong_locale_set(titles, &codes) {
            errors.push(format!(
                "{label}: part {part_repr} has wrong locale set"
            ));
        }
        for page in part
            .get("pages")
            .and_then(J::as_arr)
            .unwrap_or(&[])
        {
            let page_repr = page_id_repr(page);
            let page_id = page.get("id");
            let slug = page.get("slug");
            if !page_id.is_some_and(J::is_truthy) {
                errors.push(format!(
                    "{label}: page without id in {part_repr}"
                ));
            }
            if !slug.is_some_and(J::is_truthy) {
                errors.push(format!("{label}: page {page_repr} missing slug"));
            } else {
                let slug_text = slug
                    .map(|value| match value {
                        J::Str(text) => text.clone(),
                        other => other.compact(true),
                    })
                    .unwrap_or_default();
                if !slugs.insert(slug_text) {
                    errors.push(format!(
                        "{label}: duplicate slug {}",
                        rendered_value(slug)
                    ));
                }
            }
            let ptitles = page.get("titles").unwrap_or(&empty);
            for code in &codes {
                if !has_title(ptitles, code) {
                    errors.push(format!(
                        "{label}: page {page_repr} missing title for {}",
                        code.rendered
                    ));
                }
            }
            if wrong_locale_set(ptitles, &codes) {
                errors.push(format!(
                    "{label}: page {page_repr} has wrong locale set"
                ));
            }
        }
    }
    let has_parts = data.get("parts").is_some_and(J::is_truthy);
    if !has_parts {
        errors.push(format!("{label}: no parts"));
    }
    errors
}

pub(crate) fn render(data: &J, locale: &str) -> Result<String, String> {
    let mut lines = vec!["# Summary".to_owned(), String::new()];
    let parts = data
        .get("parts")
        .and_then(J::as_arr)
        .ok_or_else(|| "KeyError: 'parts'".to_owned())?;
    for part in parts {
        let title = part
            .get("titles")
            .and_then(|titles| titles.get(locale))
            .and_then(J::as_str)
            .ok_or_else(|| format!("KeyError: {}", py_repr_str(locale)))?;
        lines.push(format!("# {title}"));
        lines.push(String::new());
        let pages = part
            .get("pages")
            .and_then(J::as_arr)
            .ok_or_else(|| "KeyError: 'pages'".to_owned())?;
        for page in pages {
            let page_title = page
                .get("titles")
                .and_then(|titles| titles.get(locale))
                .and_then(J::as_str)
                .ok_or_else(|| format!("KeyError: {}", py_repr_str(locale)))?;
            let slug = page
                .get("slug")
                .and_then(J::as_str)
                .ok_or_else(|| "KeyError: 'slug'".to_owned())?;
            lines.push(format!("- [{page_title}]({slug}.md)"));
        }
        lines.push(String::new());
    }
    Ok(format!("{}\n", lines.join("\n").trim_end()))
}

pub(crate) fn dev_output_path(book: &Path, locale: &str, default: &str) -> PathBuf {
    if locale == default {
        book.join("SUMMARY.md")
    } else {
        book.join(format!("SUMMARY.{locale}.md"))
    }
}

pub(crate) fn edition_output_path(edition: &Path, locale: &str, default: &str) -> PathBuf {
    if locale == default {
        edition.join("SUMMARY.md")
    } else {
        edition.join(format!("SUMMARY.{locale}.md"))
    }
}
