//! CSV contract tests (#3144): round-trip fidelity, deterministic output and
//! the caps that keep a list export from becoming an unbounded allocation.

use super::csv_io::*;
use serde_json::json;

#[test]
fn csv_round_trip_preserves_quotes_commas_and_newlines() {
    let headers = vec!["Title".to_string(), "Notes".to_string()];
    let rows = vec![vec![
        "Asset, \"main\"".to_string(),
        "line one\nline two".to_string(),
    ]];
    let bytes = render(&headers, &rows).expect("render");
    let parsed = parse(&bytes).expect("parse");
    assert_eq!(parsed.headers, headers);
    assert_eq!(parsed.rows, rows);
}

#[test]
fn render_is_deterministic_with_lf_endings() {
    let headers = vec!["A".to_string(), "B".to_string()];
    let rows = vec![vec!["1".to_string(), "2".to_string()]];
    let first = render(&headers, &rows).expect("first");
    let second = render(&headers, &rows).expect("second");
    assert_eq!(first, second);
    assert!(!first.windows(2).any(|pair| pair == b"\r\n"));
    assert!(first.ends_with(b"\n"));
}

#[test]
fn parse_refuses_duplicate_and_empty_headers() {
    assert_eq!(
        parse(b"A,B\n1,2\n").expect("valid").headers,
        vec!["A".to_string(), "B".to_string()]
    );
    assert_eq!(parse(b"A,A\n1,2\n").unwrap_err(), CsvError::DuplicateHeader);
    assert_eq!(parse(b"A,\n1,2\n").unwrap_err(), CsvError::MissingHeader);
    assert_eq!(parse(b"").unwrap_err(), CsvError::MissingHeader);
}

#[test]
fn parse_pads_a_short_record_instead_of_dropping_it() {
    let table = parse(b"A,B,C\n1,2\n").expect("valid");
    assert_eq!(table.rows, vec![vec![
        "1".to_string(),
        "2".to_string(),
        String::new()
    ]]);
}

#[test]
fn row_and_size_caps_are_enforced() {
    let too_many: Vec<Vec<String>> = (0..=MAX_CSV_ROWS)
        .map(|index| vec![index.to_string()])
        .collect();
    let mut body = String::from("A\n");
    for row in &too_many {
        body.push_str(&row[0]);
        body.push('\n');
    }
    assert_eq!(parse(body.as_bytes()).unwrap_err(), CsvError::TooManyRows);

    let oversized = vec![0u8; MAX_CSV_BYTES + 1];
    assert_eq!(parse(&oversized).unwrap_err(), CsvError::TooLarge);
}

#[test]
fn a_nul_in_a_cell_is_refused() {
    assert_eq!(parse(b"A\nbad\0cell\n").unwrap_err(), CsvError::InvalidCell);
}

#[test]
fn a_bom_header_is_cleaned() {
    let mut bytes = Vec::from("\u{feff}Title".as_bytes());
    bytes.extend_from_slice(b"\nAsset\n");
    let table = parse(&bytes).expect("valid");
    assert_eq!(table.headers, vec!["Title".to_string()]);
}

#[test]
fn complex_graph_values_collapse_to_a_readable_cell() {
    assert_eq!(
        cell_from_json(&json!({ "LookupValue": "Alice", "LookupId": 4 })),
        "Alice"
    );
    assert_eq!(
        cell_from_json(&json!([{ "LookupValue": "Alice" }, { "LookupValue": "Bob" }])),
        "Alice; Bob"
    );
    assert_eq!(cell_from_json(&json!(true)), "true");
    assert_eq!(cell_from_json(&json!(null)), "");
}

#[test]
fn an_empty_table_still_renders_its_header() {
    let bytes = render(&["Title".to_string()], &[]).expect("render");
    assert_eq!(bytes, b"Title\n");
    assert!(render(&[], &[]).is_err());
    assert!(cell_too_long(&"x".repeat(MAX_CELL_CHARS + 1)));
}
