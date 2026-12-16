use super::support::{read, regex, require_text, suite};
use std::cmp::Ordering;

const JS_MODULE: &str = "sheet/js/modules-sheet-advanced/11_sort.js";
const RUST_COMPARATOR: &str = "botserver/crates/botsheet/src/handlers/data_ops/sort_filter.rs";

#[derive(Clone, Debug)]
enum Typed {
    Number(f64),
    NonNumber,
}

#[derive(Clone, Debug)]
struct Cell {
    value: String,
    typed: Option<Typed>,
}

impl Cell {
    fn number(value: f64) -> Self {
        Self {
            value: format!("{value}"),
            typed: Some(Typed::Number(value)),
        }
    }

    fn text(value: &str) -> Self {
        Self {
            value: value.to_string(),
            typed: Some(Typed::NonNumber),
        }
    }

    fn bool_value(value: bool) -> Self {
        Self {
            value: if value { "TRUE" } else { "FALSE" }.to_string(),
            typed: Some(Typed::NonNumber),
        }
    }

    fn error(value: &str) -> Self {
        Self {
            value: value.to_string(),
            typed: Some(Typed::NonNumber),
        }
    }

    fn empty() -> Self {
        Self {
            value: String::new(),
            typed: None,
        }
    }

    fn untyped(value: &str) -> Self {
        Self {
            value: value.to_string(),
            typed: None,
        }
    }
}

#[derive(Clone, Debug)]
struct SortKey {
    rank: i32,
    number: Option<f64>,
    text: String,
}

fn numeric_text(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !regex(r"^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$")
        .is_match(trimmed)
    {
        return None;
    }
    let mut normalized = trimmed.to_string();
    if normalized.starts_with('+') {
        normalized = normalized[1..].to_string();
    }
    if normalized.ends_with('.') {
        normalized.pop();
    }
    if normalized.starts_with('.') {
        normalized = format!("0{normalized}");
    } else if normalized.starts_with("-.") {
        normalized = format!("-0{}", &normalized[1..]);
    }
    let value = normalized.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

fn sort_key(cell: &Cell) -> SortKey {
    let text = cell.value.clone();
    if let Some(Typed::Number(number)) = cell.typed.as_ref() {
        if number.is_finite() {
            return SortKey {
                rank: 0,
                number: Some(*number),
                text,
            };
        }
    }
    if let Some(number) = numeric_text(&text) {
        return SortKey {
            rank: 1,
            number: Some(number),
            text,
        };
    }
    if text.trim().is_empty() {
        return SortKey {
            rank: 3,
            number: None,
            text,
        };
    }
    SortKey {
        rank: 2,
        number: None,
        text,
    }
}

fn compare_cells(left: &Cell, right: &Cell) -> Ordering {
    let a = sort_key(left);
    let b = sort_key(right);
    if a.rank != b.rank {
        return a.rank.cmp(&b.rank);
    }
    if let (Some(x), Some(y)) = (a.number, b.number) {
        if x != y {
            return x.partial_cmp(&y).unwrap_or(Ordering::Equal);
        }
    }
    a.text.cmp(&b.text)
}

fn sign<F: FnOnce() -> Ordering>(compare: F) -> i32 {
    match compare() {
        Ordering::Less => -1,
        Ordering::Greater => 1,
        Ordering::Equal => 0,
    }
}

fn ids_after(rows: &[(Cell, &'static str)], ascending: bool) -> Vec<&'static str> {
    let mut indexed: Vec<(usize, &Cell, &'static str)> = rows
        .iter()
        .enumerate()
        .map(|(index, (cell, id))| (index, cell, *id))
        .collect();
    indexed.sort_by(|(a_index, a_cell, _), (b_index, b_cell, _)| {
        let key = compare_cells(a_cell, b_cell);
        if key != Ordering::Equal {
            if ascending {
                key
            } else {
                key.reverse()
            }
        } else {
            a_index.cmp(b_index)
        }
    });
    indexed.into_iter().map(|(_, _, id)| id).collect()
}

#[test]
fn source_rust_and_js_share_documented_total_order() {
    let js = suite(JS_MODULE);
    let rust = read(RUST_COMPARATOR);
    assert!(
        regex(r"enum SortClass\s*\{\s*Number,\s*NumericText,\s*Text,\s*Empty,").is_match(&rust),
        "Rust keeps Number < NumericText < Text < Empty"
    );
    require_text(&rust, "else { key.reverse() }", "Rust reverses only key comparison");
    require_text(&rust, "key.then_with(|| a.0.cmp(&b.0))", "Rust breaks ties on original position");
    require_text(&js, "if (key !== 0) return ascending ? key : -key;", "JS reverses only key comparison");
    require_text(&js, "return a.index - b.index;", "JS breaks ties on original row index");
    require_text(&js, "if (typed !== null) return { rank: 0, number: typed, text: text };", "typed numbers rank first");
    require_text(&js, "if (numeric !== null) return { rank: 1, number: numeric, text: text };", "numeric text rank second");
    require_text(&js, "if (text.trim() === \"\") return { rank: 3, number: null, text: text };", "empty cells rank last");
    require_text(&js, "return { rank: 2, number: null, text: text };", "plain text rank third");
}

#[test]
fn six_permutations_sort_number_numeric_text_and_single_order() {
    let values = [Cell::number(2.0), Cell::number(10.0), Cell::text("15")];
    let expected = ["A", "B", "C"];
    let permutations = [
        [0usize, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut ascending_ok = true;
    let mut descending_ok = true;
    for order in permutations {
        let rows: Vec<(Cell, &'static str)> = order
            .iter()
            .map(|index| (values[*index].clone(), expected[*index]))
            .collect();
        if ids_after(&rows, true) != expected.to_vec() {
            ascending_ok = false;
        }
        if ids_after(&rows, false) != vec!["C", "B", "A"] {
            descending_ok = false;
        }
    }
    assert!(ascending_ok, "all six permutations sort ascending as 2, 10, text 15");
    assert!(descending_ok, "all six permutations sort descending as text 15, 10, 2");
    assert_eq!(sign(|| compare_cells(&Cell::number(2.0), &Cell::number(10.0))), -1, "2 < 10");
    assert_eq!(sign(|| compare_cells(&Cell::number(10.0), &Cell::text("15"))), -1, "number 10 < numeric text 15");
    assert_eq!(sign(|| compare_cells(&Cell::text("15"), &Cell::number(2.0))), 1, "numeric text 15 > number 2");
}

#[test]
fn comparison_is_antisymmetric_and_transitive_across_every_class() {
    let cells = vec![
        Cell::number(2.0),
        Cell::number(10.0),
        Cell::text("7"),
        Cell::text("15"),
        Cell::untyped("15"),
        Cell::text("apple"),
        Cell::bool_value(true),
        Cell::error("#DIV/0!"),
        Cell::empty(),
    ];
    let antisymmetric = cells.iter().all(|left| {
        cells.iter().all(|right| {
            let forward = sign(|| compare_cells(left, right));
            let backward = sign(|| compare_cells(right, left));
            forward == -backward
        })
    });
    assert!(antisymmetric, "comparison is antisymmetric across every fixture pair");

    let mut sorted = cells.clone();
    sorted.sort_by(compare_cells);
    let transitive = sorted.iter().enumerate().all(|(index, left)| {
        sorted
            .iter()
            .skip(index + 1)
            .all(|right| compare_cells(left, right) != Ordering::Greater)
    });
    assert!(transitive, "comparison is transitive");
    let values: Vec<&str> = sorted.iter().map(|cell| cell.value.as_str()).collect();
    assert_eq!(
        values,
        vec!["2", "10", "7", "15", "15", "#DIV/0!", "TRUE", "apple", ""],
        "documented order: numbers, numeric text by value, text by code point, blanks"
    );
}

#[test]
fn numeric_looking_detection_is_independent_of_partner() {
    let mut cells = vec![
        Cell::text("-0.5"),
        Cell::text("5."),
        Cell::text("+1.5e2"),
        Cell::text("0x10"),
        Cell::text("1,5"),
        Cell::text("inf"),
        Cell::number(2.0),
        Cell::number(10.0),
        Cell::empty(),
    ];
    cells.sort_by(compare_cells);
    let values: Vec<&str> = cells.iter().map(|cell| cell.value.as_str()).collect();
    assert_eq!(
        values,
        vec!["2", "10", "-0.5", "5.", "+1.5e2", "0x10", "1,5", "inf", ""],
        "sign/decimal/exponent are numeric text; hex, comma and inf are plain text"
    );
}

#[test]
fn equal_keys_keep_original_row_order_in_both_directions() {
    let rows = vec![
        (Cell::number(5.0), "r1"),
        (Cell::number(2.0), "r2"),
        (Cell::number(5.0), "r3"),
        (Cell::text("5"), "r4"),
    ];
    let ascending = ids_after(&rows, true);
    let descending = ids_after(&rows, false);
    assert_eq!(ascending, vec!["r2", "r1", "r3", "r4"], "ascending keeps tied r1 before r3");
    assert_eq!(descending, vec!["r4", "r1", "r3", "r2"], "descending keeps tied order r1 before r3");
    assert_eq!(ids_after(&rows, true), ascending, "re-running ascending returns identical order");
}
