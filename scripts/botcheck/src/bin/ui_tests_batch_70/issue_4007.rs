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

#[test]
fn notes_find_keyboard_search_navigation_and_read_only() {
    let mut checks = Checks::new();

    // Ctrl+F opens and focuses the search; the palette offers the same command.
    let mut env = NotesEnv::load();
    env.ctrl_f();
    checks.check(env.prevent_default, "browser find replaced");
    checks.check(!env.panel_hidden, "panel opened by Ctrl+F");
    checks.check(env.focus == Focus::Input, "input focused");
    checks.check(env.expanded, "find button aria-expanded true");
    checks.check(env.command_registered, "notes.find registered");
    checks.check(env.command_label == "notes-find", "command label key");
    checks.check(env.command_fallback == "Find notes", "command fallback");
    checks.check(env.command_shortcut == "Control+F", "command shortcut");
    checks.check(env.button_decorated, "button decorated");

    // Search ignores accents and case, marks every match and reports none.
    let mut env = opened("café");
    checks.check(env.matches.len() == 3, "two occurrences plus the uppercase menu");
    checks.check(env.count_text == "Match 1 of 3", "match count live");
    checks.check(env.focus == Focus::Input, "typing does not steal focus");
    checks.check(
        env.results_inner.contains("<mark>café</mark>"),
        "lower-case match marked",
    );
    checks.check(
        env.results_inner.contains("<mark>CAFÉ</mark>"),
        "upper-case match marked",
    );
    let first_key = env
        .matches
        .first()
        .map(|item| item.key.clone())
        .unwrap_or_default();
    checks.check(
        env.card_for(&first_key).map_or(false, |card| card.match_mark),
        "matching card outlined",
    );
    checks.check(
        env.card_for(&first_key)
            .map_or(false, |card| card.current_mark),
        "chosen card stronger",
    );
    env.search_input("CAFE");
    checks.check(env.matches.len() == 3, "unaccented upper-case matches too");
    checks.check(env.at == 0, "unaccented search resets current to first");
    env.search_input("zzz");
    checks.check(env.matches.is_empty(), "no matches for zzz");
    checks.check(env.count_text == "No notes match.", "empty search copy");
    checks.check(env.results_inner.is_empty(), "empty search rows cleared");
    checks.check(
        env.cards.iter().all(|card| !card.match_mark),
        "no stale outline",
    );
    checks.check(env.at == -1, "no current match");

    // Enter, next, previous and a result click open their own occurrence and wrap.
    let mut env = opened("café");
    let first = match env.matches.first() {
        Some(value) => value.clone(),
        None => model::Match {
            key: String::new(),
            start: 0,
            end: 0,
            text: String::new(),
        },
    };
    let first_index = char_index_of(CAFE, "café").unwrap_or(0);
    let second_index = char_index_of(CAFE, "Café").unwrap_or(0);
    checks.check(first.key == LONG_KEY, "first match is the long note");
    checks.check(first.start == first_index, "first match offset");
    let long_top = env
        .card_for(LONG_KEY)
        .and_then(|card| card.top)
        .unwrap_or(0);
    env.press("Enter", false);
    checks.check(
        env.focus == Focus::Editor(LONG_KEY.to_string()),
        "editor focused",
    );
    checks.check(
        env.card_for(LONG_KEY)
            .map_or(false, |card| card.selection_start == first_index),
        "first occurrence selected",
    );
    checks.check(
        env.board_scroll_top == (long_top - 16).max(0),
        "board scrolled to the card",
    );
    env.press("Enter", false);
    checks.check(env.at == 1, "second occurrence current");
    checks.check(
        env.card_for(LONG_KEY)
            .map_or(false, |card| card.selection_start == second_index),
        "second occurrence in the same note",
    );
    env.press("Enter", false);
    checks.check(env.at == 2, "third occurrence current");
    let menu_start = char_index_of(MENU, "CAFÉ").unwrap_or(0);
    checks.check(
        env.focus == Focus::Editor("1700000000012".to_string()),
        "menu editor focused",
    );
    checks.check(
        env.card_for("1700000000012")
            .map_or(false, |card| card.selection_start == menu_start),
        "menu occurrence selected",
    );
    env.press("Enter", false);
    checks.check(env.at == 0, "next wraps");
    checks.check(
        env.card_for(LONG_KEY)
            .map_or(false, |card| card.selection_start == first_index),
        "wrapped back to first occurrence",
    );
    env.press("Enter", true);
    checks.check(env.at == 2, "previous wraps");
    checks.check(env.count_text == "Match 3 of 3", "wrapped count");
    env.click_row(1);
    checks.check(env.at == 1, "row click selects second match");
    checks.check(
        env.card_for(LONG_KEY)
            .map_or(false, |card| card.selection_start == second_index),
        "row click selects second occurrence",
    );
    checks.check(
        env.result_rows
            .iter()
            .any(|(index, current)| *index == 1 && *current),
        "chosen row marked",
    );

    // Searching writes nothing: coordinates, stacking, storage and undo stay.
    let mut env = opened("budget");
    let before = env.notes.clone();
    let shape: Vec<(String, Option<i32>, Option<i32>, i32)> = env
        .cards
        .iter()
        .map(|card| (card.key.clone(), card.left, card.top, card.z))
        .collect();
    let undo_before = env.undo_size;
    env.press("Enter", false);
    env.press("Enter", false);
    env.click_row(0);
    checks.check(env.notes == before, "store untouched");
    checks.check(env.undo_size == undo_before, "no undo entry");
    let after_shape: Vec<(String, Option<i32>, Option<i32>, i32)> = env
        .cards
        .iter()
        .map(|card| (card.key.clone(), card.left, card.top, card.z))
        .collect();
    checks.check(after_shape == shape, "no card moved or restacked");

    // List view keeps the query, excerpts and jump; clearing and reopening is safe.
    let mut env = NotesEnv::load();
    env.set_list(true);
    env.open_find();
    env.search_input("café");
    env.press("Enter", false);
    checks.check(
        env.card_for(LONG_KEY)
            .map_or(false, |card| card.selection_start == first_index),
        "list view jump selects the exact occurrence",
    );
    checks.check(env.query == "café", "list view keeps query");
    checks.check(env.result_rows.len() == 3, "excerpts survive the view");
    env.render();
    checks.check(env.query == "café", "re-render keeps the query");
    checks.check(
        env.card_for(LONG_KEY).map_or(false, |card| card.match_mark),
        "re-render re-applies the outline",
    );
    checks.check(
        !env.board_inner.contains("position:absolute"),
        "list view stays a list",
    );
    let undo_before = env.undo_size;
    env.move_note(LONG_KEY, 500, 320);
    env.escape();
    env.set_list(false);
    env.click_find_button();
    checks.check(env.input_value.is_empty(), "reopening starts with an empty query");
    checks.check(
        env.cards.iter().all(|card| !card.match_mark),
        "no stale marks after reopen",
    );
    checks.check(env.undo_size == undo_before, "no undo entry from find");
    checks.check(
        env.card_for(LONG_KEY).and_then(|card| card.left) == Some(500),
        "the moved note keeps its place",
    );
    let moved = env
        .notes
        .iter()
        .find(|note| note.key() == LONG_KEY)
        .map(|note| note.x);
    checks.check(moved == Some(500), "stored x follows the move");

    // Escape closes, clears the query and returns focus to the source.
    let mut env = opened("café");
    env.press("Enter", false);
    checks.check(
        env.focus == Focus::Editor(LONG_KEY.to_string()),
        "the note owns focus after a jump",
    );
    env.escape();
    checks.check(env.prevent_default, "Escape consumed by find");
    checks.check(env.panel_hidden, "panel hidden after Escape");
    checks.check(!env.expanded, "aria-expanded false after Escape");
    checks.check(env.input_value.is_empty(), "input cleared");
    checks.check(env.count_text.is_empty(), "count cleared");
    checks.check(env.results_inner.is_empty(), "results cleared");
    checks.check(
        env.cards.iter().all(|card| !card.match_mark),
        "marks cleared",
    );
    checks.check(env.focus == Focus::FindButton, "focus back on find button");
    env.click_find_button();
    checks.check(!env.panel_hidden, "reopening shows the panel");
    let height = env.board_min_height.clone();
    env.search_input("café");
    env.press("Escape", false);
    checks.check(env.panel_hidden, "Escape in the input closes too");
    checks.check(env.board_min_height == height, "board height unchanged");

    // Hidden mode shows no snippets and sends nothing to Chat.
    let mut env = NotesEnv::load();
    env.set_hidden(true);
    env.open_find();
    env.search_input("café");
    checks.check(env.results_inner.is_empty(), "no stale excerpts while hidden");
    checks.check(
        env.count_text == "Show the board to see search results.",
        "hidden count copy",
    );
    checks.check(env.matches.len() == 3, "matches still known");
    checks.check(
        env.cards.iter().all(|card| !card.match_mark),
        "no outlines while hidden",
    );
    env.set_hidden(false);
    env.search_input("café");
    checks.check(env.result_rows.len() == 3, "showing the board restores excerpts");
    checks.check(env.chat_calls == 0, "Chat never opened by search");

    // A read-only server note can be found and never edited.
    let mut env = NotesEnv::load();
    let server_notes = vec![
        Note {
            id: Some("ro-1".to_string()),
            text: "Read-only brief mentions the café patio".to_string(),
            color: "#bfdbfe".to_string(),
            ts: 1700000099000,
            x: 16,
            y: 16,
            role: "viewer".to_string(),
            mine: false,
        },
        Note {
            id: Some("ed-1".to_string()),
            text: "Café order for the team".to_string(),
            color: "#d9f99d".to_string(),
            ts: 1700000098000,
            x: 256,
            y: 16,
            role: "editor".to_string(),
            mine: false,
        },
    ];
    env.sync_server(server_notes);
    checks.check(env.server_mode, "server mode active");
    checks.check(
        env.card_for("ro-1").map_or(false, |card| card.read_only),
        "viewer note is read-only",
    );
    let before = env.notes_rows_json();
    let seen = env.fetch_calls.len();
    env.open_find();
    env.search_input("café");
    env.press("Enter", false);
    let matched = match env.matches.first() {
        Some(value) => value.clone(),
        None => model::Match {
            key: String::new(),
            start: 0,
            end: 0,
            text: String::new(),
        },
    };
    let target = env.card_for(&matched.key);
    checks.check(
        target.map_or(false, |card| card.selection_start == matched.start),
        "range selected",
    );
    checks.check(
        target.map_or(false, |card| card.focused),
        "read-only editor focused",
    );
    checks.check(
        target.map_or(false, |card| card.read_only == (matched.key == "ro-1")),
        "read-only provenance follows the note",
    );
    let writes: Vec<(String, String)> = env
        .fetch_calls
        .iter()
        .skip(seen)
        .filter(|(_, method)| method != "GET")
        .cloned()
        .collect();
    checks.check(writes.is_empty(), "no request writes");
    checks.check(env.notes_rows_json() == before, "server list unchanged");

    // The shipped notes page keeps its old toolbar behaviour.
    let mut env = NotesEnv::load();
    env.set_list(true);
    checks.check(env.list_mode, "list view still toggles");
    env.set_hidden(true);
    checks.check(env.hidden_board, "hide board still toggles");
    env.set_hidden(false);
    checks.check(!env.hidden_board, "hide board toggles back");
    checks.check(env.panel_hidden, "find starts closed");

    checks.finish("4007_notes_find_behaviour");
}
