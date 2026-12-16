//! Generate per-locale SUMMARY files for every BotBook edition.

use crate::editions_i18n::load;
use crate::json::{py_repr_str, J};
use crate::toc::{edition_output_path, locale_strings, render, validate_edition};
use crate::util::{glob_edition_tocs, read_strict, rel_posix, repo_root};
use std::fs;
use std::path::PathBuf;

const EDITION_LABEL: &str = "gen_botbook_edition_toc";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut stats = false;
    let mut edition_arg: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--check" {
            check = true;
        } else if arg == "--stats" {
            stats = true;
        } else if arg == "--edition" {
            index += 1;
            let Some(value) = args.get(index) else {
                eprintln!("{EDITION_LABEL}: error: argument --edition: expected one argument");
                return 2;
            };
            edition_arg = Some(value.clone());
        } else if let Some(value) = arg.strip_prefix("--edition=") {
            edition_arg = Some(value.to_owned());
        } else {
            eprintln!("{EDITION_LABEL}: error: unrecognized arguments: {arg}");
            return 2;
        }
        index += 1;
    }
    let root = repo_root();
    let editions = root.join("botbook").join("editions");
    let mut paths = glob_edition_tocs(&editions);
    if let Some(edition) = &edition_arg {
        let path = editions.join(edition).join("toc.json");
        if !path.exists() {
            eprintln!(
                "{EDITION_LABEL}: unknown edition {}",
                py_repr_str(edition)
            );
            return 1;
        }
        paths = vec![path];
    }
    if paths.is_empty() {
        eprintln!("{EDITION_LABEL}: no editions found");
        return 1;
    }
    let mut stale: Vec<PathBuf> = Vec::new();
    for path in &paths {
        let data = match load(path) {
            Ok(data) => data,
            Err(error) => {
                eprintln!("{EDITION_LABEL}: {error}");
                return 1;
            }
        };
        let label = path
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let errors = validate_edition(&data, &label);
        if !errors.is_empty() {
            eprintln!("{EDITION_LABEL}: {label}: invalid toc.json");
            for error in errors {
                eprintln!("  - {error}");
            }
            return 1;
        }
        let locales = locale_strings(&data);
        let parts = data.get("parts").and_then(J::as_arr).unwrap_or(&[]);
        let pages: usize = parts
            .iter()
            .map(|part| {
                part.get("pages")
                    .and_then(J::as_arr)
                    .map_or(0, <[J]>::len)
            })
            .sum();
        if stats {
            println!(
                "{label}: {} locales, {} parts, {pages} pages",
                locales.len(),
                parts.len()
            );
            continue;
        }
        let default = data
            .get("default_locale")
            .and_then(J::as_str)
            .unwrap_or("");
        let edition_dir = path.parent().unwrap_or(editions.as_path());
        for locale in &locales {
            let out = edition_output_path(edition_dir, locale, default);
            let rendered = match render(&data, locale) {
                Ok(rendered) => rendered,
                Err(error) => {
                    eprintln!("{EDITION_LABEL}: {error}");
                    return 1;
                }
            };
            if check {
                let current = read_strict(&out).ok();
                if current.as_deref() != Some(rendered.as_str()) {
                    stale.push(out);
                }
                continue;
            }
            if let Err(error) = fs::write(&out, rendered) {
                eprintln!("{EDITION_LABEL}: {error}");
                return 1;
            }
            println!("wrote {}", rel_posix(&out, &root));
        }
    }
    if check {
        if !stale.is_empty() {
            eprintln!("{EDITION_LABEL}: stale SUMMARY files");
            for out in &stale {
                eprintln!("  - {}", rel_posix(out, &root));
            }
            return 1;
        }
        println!(
            "{EDITION_LABEL}: {} edition(s) up to date",
            paths.len()
        );
    }
    0
}
