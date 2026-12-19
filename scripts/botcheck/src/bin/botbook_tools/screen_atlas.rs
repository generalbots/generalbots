//! Generate localized SVG screen-reference variants.

use crate::json::{py_repr_str, J};
use crate::util::{read_strict, rel_posix, repo_root};
use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const LABEL: &str = "gen_screen_atlas_i18n";

fn load(path: &Path) -> Result<J, String> {
    let text = read_strict(path)?;
    J::parse(&text).map_err(|error| format!("{error}"))
}

fn render(template: &str, labels: &J, screen_id: &str) -> Result<String, String> {
    let pattern = Regex::new(r"\{\{([^{}]+)\}\}").map_err(|error| error.to_string())?;
    let mut out = String::new();
    let mut last = 0usize;
    for captures in pattern.captures_iter(template) {
        let Some(full) = captures.get(0) else {
            continue;
        };
        let Some(key_match) = captures.get(1) else {
            continue;
        };
        out.push_str(template.get(last..full.start()).unwrap_or(""));
        let key = key_match.as_str();
        let Some(value) = labels.get(key) else {
            return Err(format!(
                "KeyError: {}",
                py_repr_str(&format!(
                    "{screen_id}: missing label {}",
                    py_repr_str(key)
                ))
            ));
        };
        let Some(text) = value.as_str() else {
            return Err("TypeError: label value must be a string".to_owned());
        };
        out.push_str(text);
        last = full.end();
    }
    out.push_str(template.get(last..).unwrap_or(""));
    if out.contains("{{") || out.contains("}}") {
        return Err(format!("ValueError: {screen_id}: unresolved placeholder"));
    }
    Ok(out)
}

pub fn run(args: &[String]) -> i32 {
    let mut check = false;
    let mut stats = false;
    for arg in args {
        match arg.as_str() {
            "--check" => check = true,
            "--stats" => stats = true,
            other => {
                eprintln!("{LABEL}: error: unrecognized arguments: {other}");
                return 2;
            }
        }
    }
    let root = repo_root();
    let atlas = root
        .join("botbook")
        .join("src")
        .join("common")
        .join("screen-atlas");
    let screens_data = match load(&atlas.join("screens.json")) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let labels_data = match load(&atlas.join("labels.json")) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let locales: Vec<String> = match labels_data.get("locales").and_then(J::as_arr) {
        Some(entries) => entries
            .iter()
            .filter_map(|entry| entry.as_str().map(str::to_owned))
            .collect(),
        None => {
            eprintln!("{LABEL}: labels.json missing locales");
            return 1;
        }
    };
    let default_locale = match labels_data.get("default_locale") {
        Some(J::Str(value)) => value.as_str(),
        Some(_) => "",
        None => "en",
    };
    if !locales
        .iter()
        .any(|locale| locale.as_str() == default_locale)
    {
        eprintln!("{LABEL}: default_locale is not in locales");
        return 1;
    }
    let unique: HashSet<&String> = locales.iter().collect();
    if unique.len() != locales.len() {
        eprintln!("{LABEL}: duplicate locale");
        return 1;
    }
    let labels_by_locale = match labels_data.get("labels") {
        Some(labels) if labels.as_obj().is_some() => labels,
        _ => {
            eprintln!("{LABEL}: labels.json missing labels");
            return 1;
        }
    };
    for locale in &locales {
        if labels_by_locale.get(locale).is_none() {
            eprintln!(
                "{LABEL}: missing labels for {}",
                py_repr_str(locale)
            );
            return 1;
        }
    }
    let screens = screens_data
        .get("screens")
        .and_then(J::as_arr)
        .unwrap_or(&[]);
    if screens.is_empty() {
        eprintln!("{LABEL}: no screens");
        return 1;
    }
    if stats {
        println!("locales: {} ({})", locales.len(), locales.join(", "));
        println!("screens: {}", screens.len());
        println!("generated files: {}", screens.len() * locales.len());
        return 0;
    }
    let mut stale: Vec<PathBuf> = Vec::new();
    let mut generated = 0usize;
    for screen in screens {
        let Some(screen_id) = screen.get("id").and_then(J::as_str) else {
            eprintln!("{LABEL}: screen missing id");
            return 1;
        };
        let Some(template_name) = screen.get("template").and_then(J::as_str) else {
            eprintln!("{LABEL}: screen {screen_id} missing template");
            return 1;
        };
        let template = match read_strict(&atlas.join(template_name)) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
        };
        for locale in &locales {
            let Some(labels) = labels_by_locale.get(locale) else {
                eprintln!("{LABEL}: missing labels for {}", py_repr_str(locale));
                return 1;
            };
            let svg = match render(&template, labels, screen_id) {
                Ok(svg) => svg,
                Err(error) => {
                    if let Some(message) = error.strip_prefix("KeyError: ") {
                        eprintln!("{LABEL}: {message}");
                    } else if let Some(message) = error.strip_prefix("ValueError: ") {
                        eprintln!("{LABEL}: {message}");
                    } else {
                        eprintln!("{LABEL}: {error}");
                    }
                    return 1;
                }
            };
            let out = atlas.join("dist").join(locale).join(format!("{screen_id}.svg"));
            if check {
                let current = read_strict(&out).ok();
                if current.as_deref() != Some(svg.as_str()) {
                    stale.push(out);
                }
                continue;
            }
            if let Some(parent) = out.parent() {
                if let Err(error) = fs::create_dir_all(parent) {
                    eprintln!("{LABEL}: {error}");
                    return 1;
                }
            }
            if let Err(error) = fs::write(&out, svg) {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
            generated += 1;
            println!("wrote {}", rel_posix(&out, &root));
        }
    }
    if check {
        if !stale.is_empty() {
            eprintln!("{LABEL}: stale SVG files");
            for path in &stale {
                eprintln!("  - {}", rel_posix(path, &root));
            }
            return 1;
        }
        println!(
            "{LABEL}: {} localized SVGs up to date",
            screens.len() * locales.len()
        );
    } else {
        println!("{LABEL}: wrote {generated} localized SVGs");
    }
    0
}
