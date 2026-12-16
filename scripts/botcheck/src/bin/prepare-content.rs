//! Generate the English Astro content, owner pointers, and navigation.

#[path = "prepare_content/data.rs"]
mod data;
#[path = "prepare_content/files.rs"]
mod files;
#[path = "prepare_content/legacy.rs"]
mod legacy;
#[path = "prepare_content/markdown.rs"]
mod markdown;

use data::{BookNav, Edition, Generated, NavFile};
use markdown::Markdown;
use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const BOOKS: [&str; 4] = ["lite", "standard", "ops", "dev"];
const LOCALE: &str = "en";

fn prepare(book_root: &Path) -> Result<()> {
    let site = book_root.join("site");
    let source = book_root.join("src");
    if source.is_dir() && !source.canonicalize()?.starts_with(book_root) {
        return Err(format!("{}: source tree resolves outside BotBook", source.display()).into());
    }
    let editions = book_root.join("editions");
    let markdown = Markdown::new()?;
    let mut generated = Vec::new();
    let mut catalog = Vec::new();

    for book in BOOKS {
        let toc: Edition = files::read_json(&editions.join(book).join("toc.json"))?;
        let titles = toc.titles();
        let first = toc
            .parts
            .iter()
            .find_map(|part| part.pages.first())
            .ok_or_else(|| format!("{book}: TOC has no pages"))?;
        let title = titles
            .get(first.slug.as_str())
            .ok_or_else(|| format!("{book}: first page missing from TOC titles"))?;
        let mut output = Generated::new(book, title);
        let known = titles.keys().copied().collect();
        for part in &toc.parts {
            output.start_part(&part.titles.en);
            for page in &part.pages {
                let raw = toc
                    .page_content
                    .get(page.slug.as_str())
                    .ok_or_else(|| format!("{book}: missing page_content for {}", page.slug))?;
                let body = markdown.edition(&raw.en, &page.slug, &known);
                let title = titles.get(page.slug.as_str()).ok_or("missing page title")?;
                output.add_page(&page.slug, title, &body, None, &markdown)?;
            }
        }
        catalog.push((book, toc));
        generated.push(output);
    }

    let (legacy, warnings) = legacy::generate(&source, &editions, &catalog, &markdown)?;
    files::sync_assets(&source.join("assets"), &site)?;
    let mut nav = Vec::new();
    for edition in generated {
        nav.push(write_book(&site, edition)?);
    }
    let [lite, standard, ops, dev] = nav.try_into().map_err(|_| "expected four editions")?;
    for warning in warnings {
        println!("{warning}");
    }
    let legacy = legacy.map(|book| write_book(&site, book)).transpose()?;
    let nav = NavFile::new(lite, standard, ops, dev, legacy);
    let serialized = serde_json::to_string_pretty(&nav)? + "\n";
    files::write_nav(&site, &serialized)?;
    println!("prepare-content: wrote src/data/nav.json");
    Ok(())
}

fn write_book(site: &Path, generated: Generated) -> Result<BookNav> {
    let Generated {
        nav,
        pages,
        pointer_count,
    } = generated;
    files::write_pages(site, nav.book, &pages)?;
    println!(
        "prepare-content: {}: {} pages, {} parts",
        nav.book,
        nav.page_count,
        nav.parts.len()
    );
    if pointer_count > 0 {
        println!("prepare-content: legacy: {pointer_count} chapters point at their owner page");
    }
    Ok(nav)
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let root = args.next().map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../botbook"),
        PathBuf::from,
    );
    if args.next().is_some() {
        eprintln!("usage: prepare-content [botbook-directory]");
        return ExitCode::FAILURE;
    }
    let result = root
        .canonicalize()
        .map_err(|err| -> Box<dyn Error> { format!("{}: {err}", root.display()).into() })
        .and_then(|root| prepare(&root));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("prepare-content: {err}");
            ExitCode::FAILURE
        }
    }
}
