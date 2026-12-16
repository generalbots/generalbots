//! Static checks for the built Astro BotBook site.

#[path = "verify_site/page.rs"]
mod page;
#[path = "verify_site/paths.rs"]
mod paths;

use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const BOOKS: [(&str, usize); 4] = [("lite", 60), ("standard", 60), ("ops", 60), ("dev", 56)];
const FORBIDDEN: [&str; 3] = [
    "migrated into the new BotBook structure",
    "[[TITLE]]",
    "This chapter connects the concept to the current Rust modules",
];

fn legacy_slug(path: &str) -> String {
    if path == "README.md" {
        "index".to_string()
    } else if let Some(parent) = path.strip_suffix("/README.md") {
        format!("{parent}/index")
    } else {
        path.strip_suffix(".md").unwrap_or(path).to_string()
    }
}

fn owner_rows(ledger: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let content = match fs::read_to_string(ledger) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(err.into()),
    };
    let data: Value = serde_json::from_str(&content)?;
    let mut rows = BTreeMap::new();
    if let Some(owners) = data.get("owners") {
        let entries = owners
            .as_object()
            .ok_or("ledger owners must be an object")?;
        for (key, paths) in entries {
            let (book, slug) = key.split_once('/').unwrap_or((key, ""));
            let href = format!("/{book}/en/{slug}.html");
            for path in paths
                .as_array()
                .ok_or("ledger owner paths must be an array")?
            {
                let path = path.as_str().ok_or("ledger owner path must be a string")?;
                rows.insert(legacy_slug(path), href.clone());
            }
        }
    }
    Ok(rows)
}

fn match_value<'a>(pattern: &Regex, html: &'a str) -> Option<&'a str> {
    pattern.captures(html)?.get(1).map(|value| value.as_str())
}

#[derive(Default)]
struct Report {
    page_count: usize,
    titles: BTreeSet<String>,
    chapters: [usize; 4],
    legacy: usize,
    pointed: usize,
    owners: usize,
    shadowed: Vec<String>,
    errors: Vec<String>,
}

impl Report {
    fn check_pages(&mut self, dist: &Path) -> Result<BTreeMap<String, String>, Box<dyn Error>> {
        let slug_pattern = Regex::new(r#"data-page-slug="([^"]+)""#)?;
        let owner_pattern = Regex::new(r#"data-owner="([^"]+)""#)?;
        let mut rendered = BTreeMap::new();
        let pages = paths::html_pages(dist)?;
        self.page_count = pages.len();

        for path in pages {
            let rel = path.strip_prefix(dist)?;
            let content = fs::read(&path)
                .map_err(|err| io::Error::new(err.kind(), format!("{}: {err}", path.display())))?;
            let html = String::from_utf8_lossy(&content);
            let page = page::read(&html);
            let name = rel.display();
            if page.h1 != 1 {
                self.errors
                    .push(format!("{name}: expected one h1, found {}", page.h1));
            }
            if !html.contains("<meta name=\"viewport\"") {
                self.errors.push(format!("{name}: missing viewport meta"));
            }
            if !html.contains("lang=\"en\"") {
                self.errors.push(format!("{name}: missing lang=en"));
            }

            let parts: Vec<_> = rel.iter().collect();
            let top = parts
                .first()
                .and_then(|part| part.to_str())
                .unwrap_or_default();
            let book = BOOKS.iter().position(|(book, _)| *book == top);
            if let (Some(book), [_, language, _, _]) = (book, parts.as_slice()) {
                if *language == "en" {
                    self.chapters[book] += 1;
                    self.check_chapter(book, rel, &html, &page.body);
                }
            }
            if book.is_none()
                && !matches!(top, "assets" | "pagefind" | "books" | "reference")
                && rel != Path::new("index.html")
            {
                self.legacy += 1;
            }

            for needle in FORBIDDEN {
                if html.contains(needle) {
                    self.errors
                        .push(format!("{name}: contains forbidden text '{needle}'"));
                }
            }
            if let Some(slug) = match_value(&slug_pattern, &html) {
                let pointer = match_value(&owner_pattern, &html).unwrap_or_default();
                rendered.insert(slug.to_string(), pointer.to_string());
            }
            let title = page.title.split(" · ").next().unwrap_or_default();
            if !title.is_empty() {
                self.titles.insert(title.to_string());
            }

            let base = rel.parent().unwrap_or_else(|| Path::new(""));
            for href in &page.hrefs {
                if let Some(target) = paths::resolve(dist, base, href) {
                    if !target.try_exists()? {
                        self.errors.push(format!("{name}: broken link {href}"));
                    }
                }
            }
        }
        Ok(rendered)
    }

    fn check_chapter(&mut self, book: usize, rel: &Path, html: &str, body: &str) {
        let minimum = if BOOKS[book].0 == "lite" { 100 } else { 350 };
        let chars: usize = body
            .split_whitespace()
            .map(|word| word.chars().count() + 1)
            .sum::<usize>()
            .saturating_sub(1);
        if chars < minimum {
            self.errors.push(format!(
                "{}: chapter body is only {chars} chars",
                rel.display()
            ));
        }
        if !html.contains("data-pagefind-body") {
            self.errors
                .push(format!("{}: missing data-pagefind-body", rel.display()));
        }
    }

    fn check_layout(&mut self, dist: &Path) {
        for (index, (book, expected)) in BOOKS.iter().enumerate() {
            let actual = self.chapters[index];
            if actual != *expected {
                self.errors.push(format!(
                    "{book}: expected {expected} chapters, found {actual}"
                ));
            }
            if !dist.join(book).join("en/index.html").exists() {
                self.errors.push(format!("{book}: missing en landing page"));
            }
        }
        if !dist.join("reference/index.html").exists() {
            self.errors.push("reference/index.html missing".into());
        }
        if self.legacy < 700 {
            self.errors
                .push(format!("legacy reference has only {} pages", self.legacy));
        }
    }

    fn check_pointers(
        &mut self,
        rows: &BTreeMap<String, String>,
        rendered: &BTreeMap<String, String>,
    ) {
        self.owners = rows.len();
        for (slug, href) in rows {
            match rendered.get(slug) {
                Some(pointer) if pointer == href => self.pointed += 1,
                Some(pointer) => self.errors.push(format!(
                    "{slug}: owner pointer '{pointer}' != ledger '{href}'"
                )),
                None => self.shadowed.push(slug.clone()),
            }
        }
        for (slug, href) in rendered {
            if !href.is_empty() && !rows.contains_key(slug) {
                self.errors
                    .push(format!("{slug}: owner pointer to {href} but no ledger row"));
            }
        }
    }

    fn check_search(&mut self, dist: &Path) -> io::Result<()> {
        if !dist.join("pagefind/pagefind.js").exists() {
            self.errors.push("pagefind/pagefind.js missing".into());
        }
        let entry = dist.join("pagefind/pagefind-entry.json");
        if entry.exists() && !fs::read_to_string(entry)?.contains("\"en\"") {
            self.errors
                .push("pagefind entry does not list the en language".into());
        }
        Ok(())
    }

    fn print(&self) -> ExitCode {
        println!(
            "verify-site: {} HTML pages, {} unique page titles",
            self.page_count,
            self.titles.len()
        );
        for (index, (book, expected)) in BOOKS.iter().enumerate() {
            println!(
                "verify-site: {book}: {}/{expected} chapters",
                self.chapters[index]
            );
        }
        println!(
            "verify-site: legacy reference: {} recovered pages",
            self.legacy
        );
        println!(
            "verify-site: legacy pointers: {}/{} redistributed chapters",
            self.pointed, self.owners
        );
        for slug in &self.shadowed {
            println!("verify-site: note: {slug} is a ledger row but no page renders it");
        }
        if self.errors.is_empty() {
            println!("verify-site: OK (links, h1, lang, chapters, search index)");
            return ExitCode::SUCCESS;
        }
        println!("verify-site: FAILED with {} error(s)", self.errors.len());
        for error in self.errors.iter().take(40) {
            println!("  - {error}");
        }
        ExitCode::FAILURE
    }
}

fn verify(dist: &Path, ledger: &Path) -> Result<Report, Box<dyn Error>> {
    let mut report = Report::default();
    let rendered = report.check_pages(dist)?;
    report.check_layout(dist);
    report.check_pointers(&owner_rows(ledger)?, &rendered);
    report.check_search(dist)?;
    Ok(report)
}

fn main() -> ExitCode {
    let book = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../botbook");
    let mut args = env::args_os().skip(1);
    let dist = args
        .next()
        .map_or_else(|| book.join("site/dist"), PathBuf::from);
    let ledger = args
        .next()
        .map_or_else(|| book.join("editions/absorbed.json"), PathBuf::from);
    if args.next().is_some() {
        eprintln!("usage: verify-site [dist-directory [ownership-ledger]]");
        return ExitCode::FAILURE;
    }
    let dist = if dist.is_absolute() {
        Ok(dist)
    } else {
        env::current_dir().map(|cwd| cwd.join(dist))
    };
    match dist
        .map_err(Box::<dyn Error>::from)
        .and_then(|dist| verify(&dist, &ledger))
    {
        Ok(report) => report.print(),
        Err(err) => {
            eprintln!("verify-site: {err}");
            ExitCode::FAILURE
        }
    }
}
