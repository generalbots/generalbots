//! Build every BotBook edition in every public locale.

use crate::editions_i18n::{
    build_locale, edition_ids, edition_paths_for_clean, edition_title, load,
    validate_edition_registry,
};
use crate::json::{py_repr_str, J};
use crate::util::{html_escape, rel_posix, repo_root};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const LABEL: &str = "build_botbook_editions_i18n";

fn has_mdbook() -> bool {
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&paths) {
        if dir.join("mdbook").is_file() {
            return true;
        }
    }
    false
}

fn locale_codes(data: &J) -> Vec<String> {
    data.get("locales")
        .and_then(J::as_arr)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|entry| entry.get("code").and_then(J::as_str))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn write_chooser(
    data: &J,
    out: &Path,
    heading: &str,
    intro: &str,
    back: &str,
    root: &Path,
) -> Result<(), String> {
    let book = data.get("book").and_then(J::as_str).unwrap_or("");
    let mut cards = String::new();
    if let Some(locales) = data.get("locales").and_then(J::as_arr) {
        for entry in locales {
            let code = entry.get("code").and_then(J::as_str).unwrap_or("");
            let name = entry.get("name").and_then(J::as_str).unwrap_or("");
            cards.push_str(&format!(
                "<a class=\"card\" href=\"/{book}/{code}/\"><strong>{}</strong><span>{code}</span></a>",
                html_escape(name)
            ));
        }
    }
    let heading = html_escape(heading);
    let intro = html_escape(intro);
    let back = html_escape(back);
    let mut page = String::new();
    page.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>");
    page.push_str(&heading);
    page.push_str("</title>\n<style>\n:root{color-scheme:dark}\n*{box-sizing:border-box}\nbody{margin:0;background:#050505;color:#ededed;font-family:Geist,system-ui,-apple-system,'Segoe UI',sans-serif}\nmain{max-width:980px;margin:0 auto;padding:72px 24px 56px}\n.eyebrow{margin:0 0 18px;color:#a1a1a1;font:600 12px 'Geist Mono',ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase}\nh1{margin:0;font-size:clamp(36px,6vw,64px);line-height:1;letter-spacing:-.05em;font-weight:600}\n.lede{margin:20px 0 40px;max-width:640px;color:#a1a1a1;font-size:18px;line-height:1.55}\n.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:12px}\n.card{display:flex;flex-direction:column;gap:22px;padding:20px;border:1px solid #262626;border-radius:14px;background:#0f0f0f;color:#ededed;text-decoration:none;transition:border-color .2s,background .2s,transform .2s}\n.card:hover{border-color:#f5b83d;background:#111111;transform:translateY(-2px)}\n.card strong{font-size:20px;font-weight:600;letter-spacing:-.02em}\n.card span{color:#737373;font:600 11px 'Geist Mono',ui-monospace,monospace;letter-spacing:.12em;text-transform:uppercase}\nfooter{margin-top:48px;padding-top:20px;border-top:1px solid #1f1f1f;color:#737373;font-size:13px;line-height:1.6}\na{color:#f5b83d}\n</style>\n</head>\n<body>\n<main>\n<p class=\"eyebrow\">General Bots</p>\n<h1>");
    page.push_str(&heading);
    page.push_str("</h1>\n<p class=\"lede\">");
    page.push_str(&intro);
    page.push_str("</p>\n<div class=\"grid\">");
    page.push_str(&cards);
    page.push_str("</div>\n<footer>");
    page.push_str(&back);
    page.push_str("</footer>\n</main>\n</body>\n</html>\n");
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(out, page).map_err(|error| format!("{}: {error}", out.display()))?;
    println!(
        "{LABEL}: wrote {}",
        rel_posix(out, root)
    );
    Ok(())
}

fn write_editions_portal(loaded: &[(J, PathBuf)], root: &Path) -> Result<(), String> {
    let mut cards = String::new();
    for (data, _edition) in loaded {
        let book = data.get("book").and_then(J::as_str).unwrap_or("");
        let title = edition_title(book).unwrap_or(book);
        cards.push_str(&format!(
            "<a class=\"card\" href=\"/{book}/\"><strong>{}</strong><span>{book}</span></a>",
            html_escape(title)
        ));
    }
    let mut page = String::new();
    page.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>General Bots documentation editions</title>\n<style>\n:root{color-scheme:dark}\n*{box-sizing:border-box}\nbody{margin:0;background:#050505;color:#ededed;font-family:Geist,system-ui,-apple-system,'Segoe UI',sans-serif}\nmain{max-width:980px;margin:0 auto;padding:72px 24px 56px}\n.eyebrow{margin:0 0 18px;color:#a1a1a1;font:600 12px 'Geist Mono',ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase}\nh1{margin:0;font-size:clamp(36px,6vw,64px);line-height:1;letter-spacing:-.05em;font-weight:600}\n.lede{margin:20px 0 40px;max-width:660px;color:#a1a1a1;font-size:18px;line-height:1.55}\n.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:12px}\n.card{display:flex;flex-direction:column;gap:22px;padding:20px;border:1px solid #262626;border-radius:14px;background:#0f0f0f;color:#ededed;text-decoration:none;transition:border-color .2s,background .2s,transform .2s}\n.card:hover{border-color:#f5b83d;background:#111111;transform:translateY(-2px)}\n.card strong{font-size:20px;font-weight:600;letter-spacing:-.02em}\n.card span{color:#737373;font:600 11px 'Geist Mono',ui-monospace,monospace;letter-spacing:.12em;text-transform:uppercase}\nfooter{margin-top:48px;padding-top:20px;border-top:1px solid #1f1f1f;color:#737373;font-size:13px;line-height:1.6}\na{color:#f5b83d}\n</style>\n</head>\n<body>\n<main>\n<p class=\"eyebrow\">General Bots</p>\n<h1>Documentation editions</h1>\n<p class=\"lede\">Four books, one platform. Choose the edition that matches the work you are doing today.</p>\n<div class=\"grid\">");
    page.push_str(&cards);
    page.push_str(
        "</div>\n<footer><a href=\"/\">Current full reference book</a></footer>\n</main>\n</body>\n</html>\n",
    );
    let out = root
        .join("botbook")
        .join("book")
        .join("books")
        .join("index.html");
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(&out, page).map_err(|error| format!("{}: {error}", out.display()))?;
    println!("{LABEL}: wrote {}", rel_posix(&out, root));
    Ok(())
}

pub fn run(args: &[String]) -> i32 {
    let mut edition_arg: Option<String> = None;
    let mut locale_arg: Option<String> = None;
    let mut clean = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--clean" {
            clean = true;
        } else if arg == "--edition" || arg == "--locale" {
            index += 1;
            let Some(value) = args.get(index) else {
                eprintln!("{LABEL}: error: argument {arg}: expected one argument");
                return 2;
            };
            if arg == "--edition" {
                edition_arg = Some(value.clone());
            } else {
                locale_arg = Some(value.clone());
            }
        } else if let Some(value) = arg.strip_prefix("--edition=") {
            edition_arg = Some(value.to_owned());
        } else if let Some(value) = arg.strip_prefix("--locale=") {
            locale_arg = Some(value.to_owned());
        } else {
            eprintln!("{LABEL}: error: unrecognized arguments: {arg}");
            return 2;
        }
        index += 1;
    }

    let root = repo_root();
    let editions = root.join("botbook").join("editions");
    let registry_problems = match validate_edition_registry(&editions) {
        Ok(problems) => problems,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    if !registry_problems.is_empty() {
        for problem in registry_problems {
            eprintln!("{LABEL}: {problem}");
        }
        return 1;
    }
    if !has_mdbook() {
        eprintln!("{LABEL}: mdbook is not installed (need 0.5.x)");
        return 1;
    }
    let all_ids = match edition_ids(&editions) {
        Ok(ids) => ids,
        Err(error) => {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    };
    let mut ids = all_ids;
    if let Some(requested) = &edition_arg {
        if !ids.contains(requested) {
            eprintln!(
                "{LABEL}: unknown edition {}",
                py_repr_str(requested)
            );
            return 1;
        }
        ids = vec![requested.clone()];
    }
    if clean {
        if let Err(error) = edition_paths_for_clean(&root, &ids) {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    }

    let mut loaded: Vec<(J, PathBuf)> = Vec::new();
    for edition_id in &ids {
        let edition = editions.join(edition_id);
        let toc = edition.join("toc.json");
        match load(&toc) {
            Ok(data) => loaded.push((data, edition)),
            Err(error) => {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
        }
    }

    let mut failures = 0;
    for (data, edition) in &loaded {
        let book = data.get("book").and_then(J::as_str).unwrap_or("");
        let mut locales = locale_codes(data);
        if let Some(requested) = &locale_arg {
            if !locales.contains(requested) {
                eprintln!(
                    "{LABEL}: {book}: unknown locale {}",
                    py_repr_str(requested)
                );
                return 1;
            }
            locales = vec![requested.clone()];
        }
        for locale in &locales {
            if build_locale(&root, data, edition, locale, LABEL) != 0 {
                failures += 1;
            }
        }
        if locale_arg.is_none() {
            let title = edition_title(book).unwrap_or(book);
            let out = root
                .join("botbook")
                .join("book")
                .join(book)
                .join("index.html");
            if let Err(error) = write_chooser(
                data,
                &out,
                title,
                "Choose your language. One canonical source, ten localized editions.",
                "Preview scaffold. Chapters are being migrated from the legacy BotBook.",
                &root,
            ) {
                eprintln!("{LABEL}: {error}");
                return 1;
            }
        }
    }
    if failures > 0 {
        return 1;
    }
    if edition_arg.is_none() && locale_arg.is_none() {
        if let Err(error) = write_editions_portal(&loaded, &root) {
            eprintln!("{LABEL}: {error}");
            return 1;
        }
    }
    println!("{LABEL}: built {} edition(s)", loaded.len());
    0
}
