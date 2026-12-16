//! Generate the Dev BotBook SUMMARY files for every supported locale.

use crate::editions_i18n::load;
use crate::json::J;
use crate::toc::{dev_output_path, locale_strings, render, validate_dev};
use crate::util::{read_strict, rel_posix, repo_root};
use std::fs;
use std::path::PathBuf;

const DEV_LABEL: &str = "gen_botbook_dev_toc";

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut stats = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--stats" => stats = true,
            other => {
                eprintln!("{DEV_LABEL}: error: unrecognized arguments: {other}");
                return 2;
            }
        }
    }
    let root = repo_root();
    let book = root.join("botbook").join("editions").join("dev");
    let toc = book.join("toc.json");
    let data = match load(&toc) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{DEV_LABEL}: {error}");
            return 1;
        }
    };
    let errors = validate_dev(&data);
    if !errors.is_empty() {
        eprintln!("{DEV_LABEL}: invalid toc.json");
        for error in errors {
            eprintln!("  - {error}");
        }
        return 1;
    }
    let locales = locale_strings(&data);
    let default = data
        .get("default_locale")
        .and_then(J::as_str)
        .unwrap_or("")
        .to_owned();
    let parts = data.get("parts").and_then(J::as_arr).unwrap_or(&[]);
    let page_count: usize = parts
        .iter()
        .map(|part| {
            part.get("pages")
                .and_then(J::as_arr)
                .map_or(0, <[J]>::len)
        })
        .sum();
    if stats {
        println!("locales: {} ({})", locales.len(), locales.join(", "));
        println!("parts: {}", parts.len());
        println!("pages: {page_count}");
        println!("summary files: {}", locales.len());
        return 0;
    }
    let mut stale: Vec<PathBuf> = Vec::new();
    for locale in &locales {
        let path = dev_output_path(&book, locale, &default);
        let rendered = match render(&data, locale) {
            Ok(rendered) => rendered,
            Err(error) => {
                eprintln!("{DEV_LABEL}: {error}");
                return 1;
            }
        };
        if check {
            let current = read_strict(&path).ok();
            if current.as_deref() != Some(rendered.as_str()) {
                stale.push(path);
            }
            continue;
        }
        if let Err(error) = fs::write(&path, rendered) {
            eprintln!("{DEV_LABEL}: {error}");
            return 1;
        }
        println!("wrote {}", rel_posix(&path, &root));
    }
    if check {
        if !stale.is_empty() {
            eprintln!("{DEV_LABEL}: stale SUMMARY files");
            for path in &stale {
                eprintln!("  - {}", rel_posix(path, &root));
            }
            return 1;
        }
        println!("{DEV_LABEL}: {} SUMMARY files up to date", locales.len());
    }
    0
}
