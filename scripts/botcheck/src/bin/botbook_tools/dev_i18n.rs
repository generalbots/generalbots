//! Build the Dev BotBook in every public locale.

use crate::editions_i18n::load;
use crate::json::J;
use crate::util::{
    copy_dir_all, count_files_recursive, has_child_matching, repo_root, TempDir,
};
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

const LABEL: &str = "build_botbook_dev_i18n";

fn key_error(key: &str) -> String {
    format!("KeyError: {}", crate::json::py_repr_str(key))
}

fn field<'a>(value: &'a J, key: &str) -> Result<&'a J, String> {
    value.get(key).ok_or_else(|| key_error(key))
}

fn string_field<'a>(value: &'a J, key: &str) -> Result<&'a str, String> {
    field(value, key)?
        .as_str()
        .ok_or_else(|| format!("TypeError: {key} must be a string"))
}

fn write_dev_book_toml(path: &Path, locale: &str, title: &str) -> Result<(), String> {
    let content = format!(
        "[book]\ntitle = \"{title}\"\nauthors = [\"General Bots Team\"]\nlanguage = \"{locale}\"\nsrc = \"src\"\n\n[build]\nbuild-dir = \"book\"\n\n[output.html]\ndefault-theme = \"light\"\npreferred-dark-theme = \"navy\"\nsite-url = \"/dev/{locale}/\"\n"
    );
    fs::write(path, content).map_err(|error| format!("{error}"))
}

fn stage_detail(data: &J, locale: &str, stage: &Path, root: &Path) -> Result<(), String> {
    let edition = root.join("botbook").join("editions").join("dev");
    let src = stage.join("src");
    fs::create_dir_all(&src).map_err(|error| error.to_string())?;
    let default = string_field(data, "default_locale")?;
    let summary = if locale == default {
        edition.join("SUMMARY.md")
    } else {
        edition.join(format!("SUMMARY.{locale}.md"))
    };
    fs::copy(&summary, src.join("SUMMARY.md")).map_err(|error| {
        format!("FileNotFoundError: {} ({error})", summary.display())
    })?;

    let source = edition.join("src");
    if source.exists() {
        copy_dir_all(&source, &src)?;
    }

    let preview = string_field(
        field(field(data, "notices")?, "preview")?,
        locale,
    )?
    .to_owned();
    let parts = field(data, "parts")?
        .as_arr()
        .ok_or_else(|| "TypeError: parts must be a list".to_owned())?;
    for part in parts {
        let pages = field(part, "pages")?
            .as_arr()
            .ok_or_else(|| "TypeError: pages must be a list".to_owned())?;
        for page in pages {
            let slug = string_field(page, "slug")?;
            let target = src.join(format!("{slug}.md"));
            if target.exists() {
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            let title = string_field(field(page, "titles")?, locale)?.to_owned();
            let body = format!(
                "# {title}\n\n> {preview}\n\n## What this chapter will cover\n\nThis chapter is being migrated into the new Dev structure.\n"
            );
            fs::write(&target, body).map_err(|error| error.to_string())?;
        }
    }

    let atlas = root
        .join("botbook")
        .join("src")
        .join("common")
        .join("screen-atlas")
        .join("dist")
        .join(locale);
    if atlas.exists() {
        copy_dir_all(&atlas, &src.join("assets").join("screen-atlas"))?;
    }

    write_dev_book_toml(
        &stage.join("book.toml"),
        locale,
        &format!("General Bots for developers ({locale})"),
    )
}

fn build_locale(data: &J, locale: &str, root: &Path) -> i32 {
    let dest = root
        .join("botbook")
        .join("book")
        .join("dev")
        .join(locale);
    let temp = match TempDir::new(&format!("botbook-dev-{locale}-")) {
        Ok(temp) => temp,
        Err(error) => {
            eprintln!("{LABEL}: {locale}: {error}");
            return 1;
        }
    };
    let stage = temp.path();
    if let Err(error) = stage_detail(data, locale, stage, root) {
        eprintln!("{LABEL}: {locale}: {error}");
        return 1;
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
            eprintln!("{LABEL}: {locale}: mdbook build failed ({status})");
            return 1;
        }
        Err(error) => {
            eprintln!("{LABEL}: {locale}: mdbook build failed: {error}");
            return 1;
        }
    }
    if !dest.join("index.html").is_file() {
        eprintln!("{LABEL}: {locale}: missing index.html");
        return 1;
    }
    if !has_child_matching(&dest, "searchindex-", ".js") {
        eprintln!("{LABEL}: {locale}: missing search index");
        return 1;
    }
    let pages = count_files_recursive(&dest, "html");
    println!("{LABEL}: {locale}: {pages} HTML pages");
    0
}

fn write_dev_index(data: &J, root: &Path) -> Result<(), String> {
    let mut cards = String::new();
    let locales = field(data, "locales")?
        .as_arr()
        .ok_or_else(|| "TypeError: locales must be a list".to_owned())?;
    for entry in locales {
        let code = string_field(entry, "code")?;
        let name = string_field(entry, "name")?;
        cards.push_str(&format!(
            "<a class=\"card\" href=\"/dev/{code}/\"><strong>{name}</strong><span>{code}</span></a>"
        ));
    }
    let mut html = String::new();
    html.push_str(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>General Bots for developers</title>\n<style>\n:root{color-scheme:dark}\n*{box-sizing:border-box}\nbody{margin:0;background:#050505;color:#ededed;font-family:Geist,system-ui,-apple-system,'Segoe UI',sans-serif}\nmain{max-width:980px;margin:0 auto;padding:72px 24px 56px}\n.eyebrow{margin:0 0 18px;color:#a1a1a1;font:600 12px 'Geist Mono',ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase}\nh1{margin:0;font-size:clamp(36px,6vw,64px);line-height:1;letter-spacing:-.05em;font-weight:600}\n.lede{margin:20px 0 40px;max-width:620px;color:#a1a1a1;font-size:18px;line-height:1.55}\n.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:12px}\n.card{display:flex;flex-direction:column;gap:22px;padding:20px;border:1px solid #262626;border-radius:14px;background:#0f0f0f;color:#ededed;text-decoration:none;transition:border-color .2s,background .2s,transform .2s}\n.card:hover{border-color:#f5b83d;background:#111111;transform:translateY(-2px)}\n.card strong{font-size:20px;font-weight:600;letter-spacing:-.02em}\n.card span{color:#737373;font:600 11px 'Geist Mono',ui-monospace,monospace;letter-spacing:.12em;text-transform:uppercase}\nfooter{margin-top:48px;padding-top:20px;border-top:1px solid #1f1f1f;color:#737373;font-size:13px;line-height:1.6}\na{color:#f5b83d}\n</style>\n</head>\n<body>\n<main>\n<p class=\"eyebrow\">General Bots</p>\n<h1>Developer book</h1>\n<p class=\"lede\">Choose your language. One canonical source, ten localized editions.</p>\n<div class=\"grid\">\n",
    );
    html.push_str(&cards);
    html.push_str(
        "\n</div>\n<footer>Preview scaffold. The chapters are being migrated from the legacy BotBook and reviewed against the current source tree.</footer>\n</main>\n</body>\n</html>\n",
    );
    let out = root.join("botbook").join("book").join("dev").join("index.html");
    fs::write(&out, html).map_err(|error| format!("{}: {error}", out.display()))?;
    println!("{LABEL}: wrote botbook/book/dev/index.html");
    Ok(())
}

fn has_mdbook() -> bool {
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&paths) {
        let candidate = dir.join("mdbook");
        if candidate.is_file() {
            return true;
        }
    }
    false
}

pub fn run(args: &[String]) -> i32 {
    let mut locale_arg: Option<String> = None;
    let mut clean = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--clean" {
            clean = true;
        } else if arg == "--locale" {
            index += 1;
            let Some(value) = args.get(index) else {
                eprintln!("{LABEL}: error: argument --locale: expected one argument");
                return 2;
            };
            locale_arg = Some(value.clone());
        } else if let Some(value) = arg.strip_prefix("--locale=") {
            locale_arg = Some(value.to_owned());
        } else {
            eprintln!("{LABEL}: error: unrecognized arguments: {arg}");
            return 2;
        }
        index += 1;
    }

    if !has_mdbook() {
        eprintln!("{LABEL}: mdbook is not installed (need 0.5.x)");
        return 1;
    }

    let root = repo_root();
    let toc = root
        .join("botbook")
        .join("editions")
        .join("dev")
        .join("toc.json");
    let data = match load(&toc) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let all_locales: Vec<String> = match data
        .get("locales")
        .and_then(J::as_arr)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.get("code").and_then(J::as_str))
                .map(str::to_owned)
                .collect()
        }) {
        Some(locales) => locales,
        None => Vec::new(),
    };
    let mut locales = all_locales;
    if let Some(requested) = &locale_arg {
        if !locales.contains(requested) {
            eprintln!(
                "{LABEL}: unknown locale {}",
                crate::json::py_repr_str(requested)
            );
            return 1;
        }
        locales = vec![requested.clone()];
    } else if clean {
        crate::util::remove_dir_all(&root.join("botbook").join("book").join("dev"));
    }

    let out = root.join("botbook").join("book").join("dev");
    if let Err(error) = fs::create_dir_all(&out) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    let mut failures = 0;
    for locale in &locales {
        if build_locale(&data, locale, &root) != 0 {
            failures += 1;
        }
    }
    if failures > 0 {
        return 1;
    }
    if let Err(error) = write_dev_index(&data, &root) {
        eprintln!("{LABEL}: {error}");
        return 1;
    }
    println!("{LABEL}: built {} locale(s)", locales.len());
    0
}
