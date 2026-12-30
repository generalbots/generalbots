use super::sheet_find_model::SheetFindModel;
use super::support::{require_absent, require_text, suite};

fn spans_of(value: &str, needle: &str, match_case: bool) -> Vec<(usize, usize, String)> {
    let mut app = SheetFindModel::new(&[("0,0", value)]);
    app.match_case = match_case;
    app.query = needle.to_string();
    app.scan();
    app.matches
        .iter()
        .map(|item| (item.start, item.end, item.slice()))
        .collect()
}

fn replace_all_value(value: &str, query: &str, replacement: &str, match_case: bool) -> String {
    let mut app = SheetFindModel::new(&[("0,0", value)]);
    app.match_case = match_case;
    app.query = query.to_string();
    app.replacement = replacement.to_string();
    app.replace_all();
    match app.values().get("0,0") {
        Some(value) => value.clone(),
        None => String::new(),
    }
}

#[test]
fn core_keeps_literal_search_contracts() {
    let core = suite("sheet/js/modules-sheet-advanced/20a_find_replace_core.js");
    require_text(&core, "function literals(text, needle, matchCase)", "literal search");
    require_text(&core, "#3894 — search the original string", "unicode offset guard");
    require_text(&core, "match.index + match[0].length", "original-string spans");
    require_absent(&core, r"toLowerCase\(\)", "search must not lowercase the cell");
    require_text(
        &core,
        r#"needle.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")"#,
        "query punctuation is escaped",
    );
}

#[test]
fn spans_are_original_string_offsets_when_dotted_capital_precedes_match() {
    let cases = [
        ("İstanbul Blue!", 9, 13),
        ("İBlueX", 1, 5),
        ("Blue!", 0, 4),
        ("😀 Blue 😀", 3, 7),
        ("cafe\u{0301} Blue", 6, 10),
        ("café Blue", 5, 9),
        ("Iğdır Blue", 6, 10),
    ];
    for (text, start, end) in cases {
        let spans = spans_of(text, "Blue", false);
        assert_eq!(spans.len(), 1, "{text:?} has one span");
        assert_eq!(spans[0].0, start, "{text:?} start");
        assert_eq!(spans[0].1, end, "{text:?} end");
        assert_eq!(spans[0].2, "Blue", "{text:?} slice is the real substring");
    }
}

#[test]
fn case_insensitive_spans_ignore_expanding_dotted_capital_outside_match() {
    let spans = spans_of("İstanbul blue!", "BLUE", false);
    assert_eq!(spans.len(), 1);
    assert_eq!((spans[0].0, spans[0].1), (9, 13));
    assert_eq!(spans[0].2, "blue");
}

#[test]
fn replace_all_keeps_every_character_around_the_match() {
    let cases = [
        ("Blue!", "Green!"),
        ("İstanbul Blue!", "İstanbul Green!"),
        ("İBlueX", "İGreenX"),
        ("Blue İBlueX Blue!", "Green İGreenX Green!"),
        ("İstanbul blue! İBLUE!", "İstanbul Green! İGreen!"),
        ("😀 Blue 😀", "😀 Green 😀"),
        ("café Blue", "café Green"),
        ("cafe\u{0301} Blue", "cafe\u{0301} Green"),
        ("ação Blue", "ação Green"),
        ("Iğdır Blue", "Iğdır Green"),
        ("Straße Blue", "Straße Green"),
    ];
    for (text, want) in cases {
        let after = replace_all_value(text, "Blue", "Green", false);
        assert_eq!(after, want, "{text:?} replacement");
    }
}

#[test]
fn regex_punctuation_in_query_is_literal_text() {
    assert_eq!(
        replace_all_value("a.b.c Blue (x)", ".", "-", false),
        "a-b-c Blue (x)"
    );
    assert_eq!(
        replace_all_value("a.b.c Blue (x)", "(x)", "[y]", false),
        "a.b.c Blue [y]"
    );
    assert_eq!(
        replace_all_value("a.b*c $& Blue", "*", "+", false),
        "a.b+c $& Blue"
    );
}

#[test]
fn match_case_still_only_replaces_exact_spelling() {
    assert_eq!(
        replace_all_value("Blue blue BLUE", "Blue", "Green", true),
        "Green blue BLUE"
    );
    assert_eq!(
        replace_all_value("Blue blue BLUE", "Blue", "Green", false),
        "Green Green Green"
    );
}

#[test]
fn single_replace_writes_original_neighbours_intact() {
    let mut app = SheetFindModel::new(&[("0,0", "İstanbul Blue!")]);
    app.query = "Blue".to_string();
    app.replacement = "Green".to_string();
    assert_eq!(app.scan(), 1, "one match is found");
    assert!(app.go(1), "the match is selected");
    assert!(app.replace_current(), "the write is acknowledged");
    assert_eq!(app.writes.len(), 1);
    assert_eq!(app.writes[0].0, "A1");
    assert_eq!(app.writes[0].1, "İstanbul Green!");
    assert_eq!((app.selected_row, app.selected_col), (0, 0));
    assert!(app.status.contains("Replaced 1 occurrences"));
}

#[test]
fn one_undo_restores_exact_original_strings() {
    let mut app = SheetFindModel::new(&[
        ("0,0", "İstanbul Blue!"),
        ("1,0", "İBlueX"),
    ]);
    app.query = "Blue".to_string();
    app.replacement = "Green".to_string();
    assert!(app.replace_all(), "Replace All succeeds");
    assert_eq!(
        app.values().get("0,0").map(String::as_str),
        Some("İstanbul Green!")
    );
    assert_eq!(
        app.values().get("1,0").map(String::as_str),
        Some("İGreenX")
    );
    assert_eq!(app.undo_snapshots.len(), 1, "one bulk undo entry is recorded");
    assert!(app.matches.is_empty(), "the rescan finds no Blue left");
    assert!(app.undo(), "one Undo is applied");
    assert_eq!(
        app.values().get("0,0").map(String::as_str),
        Some("İstanbul Blue!")
    );
    assert_eq!(
        app.values().get("1,0").map(String::as_str),
        Some("İBlueX")
    );
}

#[test]
fn literal_spans_cover_dotted_capital_and_regex_punctuation() {
    let literal = super::sheet_find_model::literal_spans("İstanbul Blue!", "Blue", false);
    assert_eq!(literal.len(), 1);
    assert_eq!((literal[0].start, literal[0].end), (9, 13));
    let literal_dot = super::sheet_find_model::literal_spans("a.b.c", ".", false);
    assert_eq!(literal_dot.len(), 2);
}
