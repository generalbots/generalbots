use super::data::{Edition, Generated, Owner};
use super::files;
use super::markdown::{self, Markdown};
use super::{Result, LOCALE};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Ledger {
    #[serde(default, deserialize_with = "decode_owners")]
    owners: Vec<(String, Vec<String>)>,
}

fn decode_owners<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<(String, Vec<String>)>, D::Error> {
    struct InOrder;
    impl<'de> Visitor<'de> for InOrder {
        type Value = Vec<(String, Vec<String>)>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an object mapping edition URLs to legacy source paths")
        }

        fn visit_map<M: MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut rows: Self::Value = Vec::new();
            while let Some((key, paths)) = map.next_entry::<String, Vec<String>>()? {
                if let Some((_, prior)) = rows.iter_mut().find(|(prior, _)| prior == &key) {
                    *prior = paths;
                } else {
                    rows.push((key, paths));
                }
            }
            Ok(rows)
        }
    }
    deserializer.deserialize_map(InOrder)
}

struct LegacyPage {
    source: PathBuf,
    relative: String,
    slug: String,
    title: String,
}

struct Part {
    title: String,
    pages: Vec<LegacyPage>,
}

pub(super) fn generate(
    source: &Path,
    editions: &Path,
    catalog: &[(&str, Edition)],
    markdown: &Markdown,
) -> Result<(Option<Generated>, Vec<String>)> {
    let summary = source.join("SUMMARY.md");
    if !summary.is_file() {
        return Ok((None, Vec::new()));
    }
    let source = source.canonicalize()?;
    if !summary.canonicalize()?.starts_with(&source) {
        return Err(format!(
            "{}: summary resolves outside the source tree",
            summary.display()
        )
        .into());
    }
    let text =
        fs::read_to_string(&summary).map_err(|err| format!("{}: {err}", summary.display()))?;
    let (owners, warnings) = load_owners(&editions.join("absorbed.json"), catalog)?;
    let parts = summary_parts(&source, &text, markdown);
    let known = parts
        .iter()
        .flat_map(|part| &part.pages)
        .map(|page| page.slug.as_str())
        .collect();
    let mut result = Generated::new("legacy", "Reference");
    result.pointer_count = owners.len();
    for part in &parts {
        result.start_part(&part.title);
        for page in &part.pages {
            let raw = fs::read(&page.source)
                .map_err(|err| format!("{}: {err}", page.source.display()))?;
            let raw = markdown::newlines(&String::from_utf8_lossy(&raw));
            let body = markdown.legacy(&raw, &page.source, &source, &known);
            result.add_page(
                &page.slug,
                &page.title,
                &body,
                owners.get(&page.relative),
                markdown,
            )?;
        }
    }
    Ok((Some(result), warnings))
}

fn load_owners(
    path: &Path,
    catalog: &[(&str, Edition)],
) -> Result<(BTreeMap<String, Owner>, Vec<String>)> {
    if !path.is_file() {
        return Ok((
            BTreeMap::new(),
            vec![
                "prepare-content: botbook/editions/absorbed.json missing; no owner pointers"
                    .to_string(),
            ],
        ));
    }
    let ledger: Ledger = files::read_json(path)?;
    let editions: BTreeMap<_, _> = catalog
        .iter()
        .map(|(book, toc)| (*book, toc.titles()))
        .collect();
    let mut result = BTreeMap::new();
    let mut warnings = Vec::new();
    for (key, paths) in ledger.owners {
        let (book, slug) = key.split_once('/').unwrap_or((&key, ""));
        let Some(title) = editions.get(book).and_then(|pages| pages.get(slug)) else {
            warnings.push(format!(
                "prepare-content: owner {key} has no page in {book}; no pointer"
            ));
            continue;
        };
        for source in paths {
            result.insert(
                source,
                Owner {
                    book: book.to_string(),
                    title: title.to_string(),
                    href: format!("/{book}/{LOCALE}/{slug}.html"),
                },
            );
        }
    }
    Ok((result, warnings))
}

fn summary_parts(source: &Path, text: &str, markdown: &Markdown) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut part_title = "Front matter";
    let mut start_part = true;
    let text = markdown::newlines(text);
    for line in markdown::lines(&text) {
        if let Some(heading) = markdown.summary_heading(line) {
            start_part = true;
            if !heading.to_lowercase().starts_with("summary") {
                part_title = heading;
            }
            continue;
        }
        let Some((title, target)) = markdown.summary_link(line) else {
            continue;
        };
        if target.starts_with("http://") || target.starts_with("https://") {
            continue;
        }
        let Ok(path) = source
            .join(target.trim_start_matches(['.', '/']))
            .canonicalize()
        else {
            continue;
        };
        if !path.is_file() || path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let Ok(relative) = path.strip_prefix(source) else {
            continue;
        };
        let relative = relative
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let Some(slug) = relative.strip_suffix(".md") else {
            continue;
        };
        let slug = if slug == "README" {
            "index".to_string()
        } else if let Some(directory) = slug.strip_suffix("/README") {
            format!("{directory}/index")
        } else {
            slug.to_string()
        };
        if matches!(slug.as_str(), "index" | "books") || !seen.insert(slug.clone()) {
            continue;
        }
        if start_part {
            parts.push(Part {
                title: part_title.to_string(),
                pages: Vec::new(),
            });
            start_part = false;
        }
        if let Some(part) = parts.last_mut() {
            part.pages.push(LegacyPage {
                source: path,
                relative,
                slug,
                title: title.to_string(),
            });
        }
    }
    parts
}
