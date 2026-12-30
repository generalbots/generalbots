use super::notes_find_model as model;
use super::notes_find_model::{char_index_of, Focus, Note, NotesEnv, CAFE, LONG_KEY, MENU};
use super::support::{read_repo, regex, strip_css_comments, suite, Checks, LOCALES};
use std::collections::BTreeMap;

const KEYS: [&str; 10] = [
    "notes-find",
    "notes-find-label",
    "notes-find-placeholder",
    "notes-find-count",
    "notes-find-none",
    "notes-find-prev",
    "notes-find-next",
    "notes-find-close",
    "notes-find-results",
    "notes-find-hidden",
];

fn catalog(locale: &str) -> BTreeMap<String, String> {
    let text = read_repo(&format!("botlib/locales/{locale}/apps.ftl"));
    let mut map = BTreeMap::new();
    if let Some(re) = regex(r"(?m)^(notes-find[\w-]*) = (.*)$") {
        for caps in re.captures_iter(&text) {
            let key = caps.get(1).map(|m| m.as_str().to_string());
            let value = caps.get(2).map(|m| m.as_str().to_string());
            if let (Some(key), Some(value)) = (key, value) {
                map.insert(key, value);
            }
        }
    }
    map
}

fn placeholders(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(re) = regex(r"\{[a-z]+\}") {
        for found in re.find_iter(value) {
            let text = found.as_str();
            if text.len() > 2 {
                out.push(text[1..text.len() - 1].to_string());
            }
        }
    }
    out.sort();
    out
}

fn opened(query: &str) -> NotesEnv {
    let mut env = NotesEnv::load();
    env.open_find();
    env.search_input(query);
    env
}

#[test]
fn notes_find_markup_styles_and_catalogs() {
    let mut checks = Checks::new();
    let html = suite("notes/notes.html");
    checks.matches(
        &html,
        r#"id="notesFind"[^>]*data-gb-command="notes\.find""#,
        "palette command on the button",
    );
    checks.matches(
        &html,
        r#"id="notesFindCount"[^>]*role="status"[^>]*aria-live="polite""#,
        "live count",
    );
    checks.matches(
        &html,
        r#"id="notesFindResults"[^>]*role="listbox""#,
        "results listbox",
    );
    for id in ["notesFindPanel", "notesFindInput", "notesFindResults"] {
        let needle = format!("id=\"{id}\"");
        checks.check(
            html.matches(&needle).count() == 1,
            format!("exactly one {id}"),
        );
    }
    checks.contains(&html, "/suite/notes/modules/18_find.js", "module loaded");
    checks.contains(&html, "/suite/notes/notes-find.css", "stylesheet loaded");
    let find_source = suite("notes/modules/18_find.js");
    checks.contains(&find_source, "window.GBNotesFind", "find module exports its API");
    checks.contains(&find_source, "if (window.GBNotesFind)", "find attach is idempotent");
    checks.contains(&find_source, "COMMAND_ID = \"notes.find\"", "palette command id");
    checks.contains(&find_source, "is-find-current", "find marks the current card");
    checks.contains(&find_source, "Match {current} of {total}", "live count copy");

    let css_raw = suite("notes/notes-find.css");
    let css = strip_css_comments(&css_raw);
    checks.rejects(&css, r"#[0-9a-fA-F]{3,8}\b", "no ad-hoc colours");
    checks.check(
        css.contains("min-height: 44px") && css.contains("min-width: 44px"),
        "44 px targets",
    );
    checks.check(
        css.contains("@media (max-width: 550px)"),
        "compact window rule",
    );
    checks.check(
        css.contains("overflow-y: auto"),
        "results scroll inside the panel",
    );
    checks.rejects(
        &css,
        r"(?m)(^|[^-])width:\s*\d+px",
        "no fixed panel width",
    );

    let en = catalog("en");
    for key in KEYS {
        checks.check(
            en.get(key).map_or(false, |value| !value.is_empty()),
            format!("en is missing {key}"),
        );
    }
    let expected = placeholders(en.get("notes-find-count").map_or("", String::as_str));
    checks.check(expected == vec!["current", "total"], "count placeholders");
    for locale in LOCALES {
        let map = catalog(locale);
        for key in KEYS {
            checks.check(
                map.get(key).map_or(false, |value| !value.is_empty()),
                format!("{locale} is missing {key}"),
            );
        }
        checks.check(
            placeholders(map.get("notes-find-count").map_or("", String::as_str)) == expected,
            format!("{locale} placeholders"),
        );
        checks.check(
            placeholders(map.get("notes-find-placeholder").map_or("", String::as_str)).is_empty(),
            format!("{locale} placeholder params"),
        );
    }
    checks.check(
        catalog("pt-BR")
            .get("notes-find")
            .map_or(false, |value| !value.is_empty()),
        "pt-BR has a label",
    );
    checks.finish("4007_notes_find_assets");
}


#[path = "notes_find_keyboard_search_navigation_and_read_only.rs"]
mod notes_find_keyboard_search_navigation_and_read_only;
