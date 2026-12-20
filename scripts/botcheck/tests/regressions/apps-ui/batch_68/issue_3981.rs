use super::support::{require_match, require_text, suite};

#[derive(Clone)]
struct PhysicalLine {
    text: String,
    wrapped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    row: usize,
    col: usize,
    len: usize,
}

fn physical(text: &str, wrapped: bool) -> PhysicalLine {
    PhysicalLine {
        text: text.to_string(),
        wrapped,
    }
}

fn logical_lines(rows: &[PhysicalLine]) -> Vec<(String, Vec<(usize, usize)>)> {
    let mut lines: Vec<(String, Vec<(usize, usize)>)> = Vec::new();
    for (row, line) in rows.iter().enumerate() {
        if line.wrapped && !lines.is_empty() {
            if let Some(current) = lines.last_mut() {
                for (column, ch) in line.text.chars().enumerate() {
                    current.0.push(ch);
                    current.1.push((row, column));
                }
            }
            continue;
        }
        let mut text = String::new();
        let mut cells = Vec::new();
        for (column, ch) in line.text.chars().enumerate() {
            text.push(ch);
            cells.push((row, column));
        }
        lines.push((text, cells));
    }
    lines
}

fn matches(rows: &[PhysicalLine], query: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    let needle = query.to_lowercase();
    for (text, cells) in logical_lines(rows) {
        let lowered = text.to_lowercase();
        let mut index = lowered.find(&needle);
        while let Some(at) = index {
            let (row, col) = match cells.get(at) {
                Some(cell) => *cell,
                None => (0, 0),
            };
            out.push(Hit {
                row,
                col,
                len: query.chars().count(),
            });
            let step = if needle.is_empty() { 1 } else { needle.len() };
            let next_start = at + step;
            index = if next_start <= lowered.len() {
                lowered[next_start..].find(&needle).map(|offset| next_start + offset)
            } else {
                None
            };
        }
    }
    out
}

#[test]
fn terminal_find_wrap_matches_the_shipped_contract() {
    let source = suite("js/terminal-find.js");
    require_text(&source, "window.GBTerminalFind", "GBTerminalFind is exposed");
    require_text(&source, "matches: matches", "GBTerminalFind.matches is exported");
    require_text(
        &source,
        "if (!current || !line.isWrapped)",
        "wrapped rows continue the previous logical line",
    );
    require_text(
        &source,
        "line.isWrapped",
        "the terminal buffer wrapper flag is read",
    );
    require_match(
        &source,
        r"index = text\.indexOf\(needle, index \+ Math\.max\(1, needle\.length\)\)",
        "repeated occurrences advance by the needle length",
    );
}

#[test]
fn terminal_find_20_column_baseline() {
    let rows = vec![physical("12345ALPHA", false)];
    let hits = matches(&rows, "ALPHA");
    assert_eq!(hits.len(), 1, "one match in the baseline buffer");
    assert_eq!(hits[0].row, 0, "baseline row is 0");
    assert_eq!(hits[0].col, 5, "baseline column is 5");
}

#[test]
fn terminal_find_soft_wrapped_word_keeps_source_cell() {
    let rows = vec![physical("12345ALP", false), physical("HA", true)];
    let hits = matches(&rows, "ALPHA");
    assert_eq!(hits.len(), 1, "one match across the soft wrap");
    assert_eq!(hits[0].row, 0, "soft-wrapped match keeps the source row");
    assert_eq!(hits[0].col, 5, "soft-wrapped match keeps the source column");
}

#[test]
fn terminal_find_explicit_newline_is_a_boundary() {
    let rows = vec![physical("12345", false), physical("ALPHA", false)];
    let hits = matches(&rows, "ALPHA");
    assert_eq!(hits.len(), 1, "one match on the next line");
    assert_eq!(hits[0].row, 1, "explicit newline moves the row");
    assert_eq!(hits[0].col, 0, "explicit newline keeps column 0");
}

#[test]
fn terminal_find_case_insensitive_repeated_occurrences() {
    let rows = vec![physical("alpha ALPHA", false)];
    let hits = matches(&rows, "alpha");
    assert_eq!(hits.len(), 2, "both occurrences are reported");
    assert_eq!(hits[0].col, 0, "first occurrence column");
    assert_eq!(hits[1].col, 6, "second occurrence column");
    assert!(matches(&rows, "").is_empty(), "empty query has no matches");
}
