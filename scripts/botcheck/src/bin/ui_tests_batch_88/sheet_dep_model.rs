use super::support::{read, require_text};
use regex::Regex;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cell {
    pub(super) value: String,
    pub(super) formula: Option<String>,
}

pub(super) fn formula(text: &str) -> Cell {
    Cell {
        value: "stale".to_string(),
        formula: Some(text.to_string()),
    }
}

pub(super) fn literal(text: &str) -> Cell {
    Cell {
        value: text.to_string(),
        formula: None,
    }
}

#[derive(Clone, Debug)]
pub(super) struct Sheet {
    pub(super) name: String,
    pub(super) data: std::collections::BTreeMap<String, Cell>,
}

impl Sheet {
    pub(super) fn new(name: &str, cells: &[(&str, Cell)]) -> Self {
        let mut data = std::collections::BTreeMap::new();
        for (key, cell) in cells {
            data.insert((*key).to_string(), cell.clone());
        }
        Self { name: name.to_string(), data }
    }
}

pub(super) fn cell_id(sheet: &str, row: usize, col: usize) -> String {
    format!("{sheet}!{row},{col}")
}

pub(super) fn split_cell(key: &str) -> Option<(String, usize, usize)> {
    let bang = key.find('!')?;
    let sheet = key[..bang].to_string();
    let pair = &key[bang + 1..];
    let (row, col) = pair.split_once(',')?;
    Some((sheet, row.parse::<usize>().ok()?, col.parse::<usize>().ok()?))
}

pub(super) fn column_index(letters: &str) -> usize {
    let mut value = 0usize;
    for ch in letters.to_uppercase().chars() {
        value = value * 26 + (ch as usize) - 64;
    }
    value.saturating_sub(1)
}

pub(super) fn parse_cell(token: &str) -> Option<(usize, usize)> {
    let bytes = token.as_bytes();
    let mut at = 0usize;
    if at < bytes.len() && bytes[at] == b'$' {
        at += 1;
    }
    let letters_start = at;
    while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
        at += 1;
    }
    let letters = &token[letters_start..at];
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    if at < bytes.len() && bytes[at] == b'$' {
        at += 1;
    }
    if at >= bytes.len() || !(b'1'..=b'9').contains(&bytes[at]) {
        return None;
    }
    let digits_start = at;
    while at < bytes.len() && bytes[at].is_ascii_digit() {
        at += 1;
    }
    if at != bytes.len() {
        return None;
    }
    let row = token[digits_start..at].parse::<usize>().ok()?;
    Some((row - 1, column_index(letters)))
}

pub(super) fn parse_key(key: &str) -> Option<(usize, usize)> {
    let (row, col) = key.split_once(',')?;
    Some((row.parse::<usize>().ok()?, col.parse::<usize>().ok()?))
}

pub(super) fn refs_of(formula_text: &str, owner: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if !formula_text.starts_with('=') {
        return out;
    }
    let quoted = match Regex::new(r#""[^"]*""#) {
        Ok(re) => re.replace_all(formula_text, "").to_string(),
        Err(_) => formula_text.to_string(),
    };
    let token_re = match Regex::new(
        r#"(?:[A-Za-z_][A-Za-z0-9_]*!)?\$?[A-Za-z]{1,3}\$?[1-9][0-9]*(?::\$?[A-Za-z]{1,3}\$?[1-9][0-9]*)?"#,
    ) {
        Ok(re) => re,
        Err(_) => return out,
    };
    for matched in token_re.find_iter(&quoted) {
        let token = matched.as_str();
        let (sheet, cell_ref) = match token.find('!') {
            Some(bang) => (token[..bang].to_lowercase(), &token[bang + 1..]),
            None => (owner.to_string(), token),
        };
        let mut parts = cell_ref.split(':');
        let start = match parts.next().and_then(parse_cell) {
            Some(value) => value,
            None => continue,
        };
        let end = match parts.next() {
            Some(text) => match parse_cell(text) {
                Some(value) => value,
                None => continue,
            },
            None => start,
        };
        let row_start = start.0.min(end.0);
        let row_end = start.0.max(end.0);
        let col_start = start.1.min(end.1);
        let col_end = start.1.max(end.1);
        if row_end - row_start > 1024 || col_end - col_start > 256 {
            out.insert(cell_id(&sheet, start.0, start.1));
            out.insert(cell_id(&sheet, end.0, end.1));
            continue;
        }
        for row in row_start..=row_end {
            for col in col_start..=col_end {
                out.insert(cell_id(&sheet, row, col));
            }
        }
    }
    out
}

pub(super) fn sheet_key(sheets: &[Sheet], index: usize) -> String {
    let name = match sheets.get(index) {
        Some(sheet) if !sheet.name.is_empty() => sheet.name.clone(),
        _ => format!("#{index}"),
    };
    name.to_lowercase()
}

#[test]
fn sheet_model_source_contract_and_cell_parsing() {
    let src = read("botui/ui/suite/tests/sheet_dep_model_3704.js");
    for name in [
        "function cellId(sheet, row, col)",
        "function splitCell(key)",
        "function columnIndex(letters)",
        "function parseCell(token)",
        "function refsOf(formula, owner)",
        "function buildGraph(sheets)",
        "function findCycles(dependents)",
        "function collectDependents(roots, dependents)",
        "function recalc(graph, sheets, index, roots, cap)",
    ] {
        require_text(&src, name, "sheet dependency model helper");
    }
    require_text(&src, "rowEnd - rows > 1024 || colEnd - cols > 256", "wide range endpoint cap");
    require_text(&src, "if (component.length > 1) cyclic.push.apply(cyclic, component);", "multi-node cycle membership");
    assert_eq!(cell_id("sheet1", 2, 3), "sheet1!2,3");
    assert_eq!(split_cell("sheet1!2,3"), Some(("sheet1".to_string(), 2, 3)));
    assert_eq!(split_cell("broken"), None);
    assert_eq!(column_index("A"), 0);
    assert_eq!(column_index("Z"), 25);
    assert_eq!(column_index("AA"), 26);
    assert_eq!(column_index("AB"), 27);
    assert_eq!(parse_cell("A1"), Some((0, 0)));
    assert_eq!(parse_cell("$B$3"), Some((2, 1)));
    assert_eq!(parse_cell("ZZZ10"), Some((9, column_index("ZZZ"))));
    assert_eq!(parse_cell("A0"), None);
    assert_eq!(parse_cell("1A"), None);
    assert_eq!(parse_cell("A1:B2"), None);
    let lit = literal("42");
    assert_eq!(lit.value, "42");
    assert_eq!(lit.formula, None);
    assert_eq!(formula("=1").value, "stale");
}

#[test]
fn sheet_model_refs_of_handles_sheets_quotes_and_wide_ranges() {
    let refs = refs_of("=A1+Sheet2!B2", "sheet1");
    assert!(refs.contains("sheet1!0,0"));
    assert!(refs.contains("sheet2!1,1"));
    assert_eq!(refs.len(), 2);

    let quoted = refs_of("=\"A1\"+B2", "sheet1");
    assert_eq!(quoted.len(), 1);
    assert!(quoted.contains("sheet1!1,1"));

    let range = refs_of("=SUM(A1:B2)", "sheet1");
    assert_eq!(range.len(), 4);
    for id in ["sheet1!0,0", "sheet1!0,1", "sheet1!1,0", "sheet1!1,1"] {
        assert!(range.contains(id), "range includes {id}");
    }

    let tall = refs_of("=SUM(A1:A2000)", "sheet1");
    assert_eq!(tall.len(), 2);
    assert!(tall.contains("sheet1!0,0"));
    assert!(tall.contains("sheet1!1999,0"));

    let wide = refs_of("=SUM(A1:ZZZ1)", "sheet1");
    assert_eq!(wide.len(), 2);
    assert!(wide.contains("sheet1!0,0"));
    assert!(wide.contains(&cell_id("sheet1", 0, column_index("ZZZ"))));

    assert!(refs_of("A1", "sheet1").is_empty());
    assert!(refs_of("=not a cell", "sheet1").is_empty());
}
