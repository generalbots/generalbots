use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum CellValue {
    Text(String),
    Number(f64),
}

impl CellValue {
    pub fn text(&self) -> String {
        match self {
            CellValue::Text(value) => value.clone(),
            CellValue::Number(value) => {
                if value.fract() == 0.0 {
                    format!("{}", *value as i64)
                } else {
                    format!("{value}")
                }
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub value: Option<CellValue>,
    pub formula: Option<String>,
}

impl Cell {
    pub fn text(value: &str) -> Self {
        Self {
            value: Some(CellValue::Text(value.to_string())),
            formula: None,
        }
    }

    pub fn number(value: f64) -> Self {
        Self {
            value: Some(CellValue::Number(value)),
            formula: None,
        }
    }

    pub fn formula(value: f64, formula: &str) -> Self {
        Self {
            value: Some(CellValue::Number(value)),
            formula: Some(formula.to_string()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start_row: i32,
    pub start_col: i32,
    pub end_row: i32,
    pub end_col: i32,
}

#[derive(Clone, Default)]
pub struct Table {
    pub start_row: i32,
    pub start_col: i32,
    pub end_row: i32,
    pub end_col: i32,
    pub has_header_row: bool,
    pub has_totals_row: bool,
}

#[derive(Clone)]
pub struct Grid {
    pub cells: BTreeMap<(i32, i32), Cell>,
    pub total_rows: i32,
    pub total_cols: i32,
    pub tables: Vec<Table>,
    pub autofilter: Option<String>,
    pub selection: Option<Range>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub range: Range,
    pub source: &'static str,
    pub selection: Option<Range>,
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    pub sheet_id: String,
    pub worksheet_index: i32,
    pub start_row: i32,
    pub start_col: i32,
    pub end_row: i32,
    pub end_col: i32,
    pub sort_col: i32,
    pub ascending: bool,
}

impl Payload {
    pub fn range(&self) -> [i32; 4] {
        [self.start_row, self.start_col, self.end_row, self.end_col]
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub url: String,
    pub payload: Payload,
}

#[derive(Clone, Copy, Default)]
pub struct SortOptions {
    pub scope_selection: bool,
    pub allow_partial: bool,
}

pub fn invoice_cells() -> BTreeMap<(i32, i32), Cell> {
    let mut cells = BTreeMap::new();
    let mut put = |row: i32, col: i32, cell: Cell| {
        cells.insert((row, col), cell);
    };
    put(0, 0, Cell::text("Invoice"));
    put(0, 1, Cell::text("Amount"));
    put(0, 2, Cell::text("VAT"));
    put(1, 0, Cell::text("A"));
    put(1, 1, Cell::number(200.0));
    put(1, 2, Cell::formula(40.0, "=B2*0.2"));
    put(2, 0, Cell::text("B"));
    put(2, 1, Cell::number(100.0));
    put(2, 2, Cell::formula(20.0, "=B3*0.2"));
    put(3, 0, Cell::text("C"));
    put(3, 1, Cell::number(300.0));
    put(3, 2, Cell::formula(60.0, "=B4*0.2"));
    put(6, 3, Cell::text("Other"));
    put(6, 4, Cell::text("Value"));
    put(7, 0, Cell::text("note"));
    put(7, 1, Cell::number(999.0));
    put(7, 3, Cell::text("X"));
    put(7, 4, Cell::number(1.0));
    put(8, 5, Cell::text("KEEP"));
    cells
}

pub fn grid(tables: Vec<Table>) -> Grid {
    Grid {
        cells: invoice_cells(),
        total_rows: 100,
        total_cols: 26,
        tables,
        autofilter: Some("A1:C4".into()),
        selection: None,
    }
}

fn col_idx(name: &str) -> i32 {
    let mut n = 0i32;
    for ch in name.to_ascii_uppercase().chars() {
        n = n * 26 + (ch as i32 - 64);
    }
    n - 1
}

pub fn col_name(idx: i32) -> String {
    let mut n = idx + 1;
    let mut s = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, char::from_u32((65 + r) as u32).unwrap_or('?'));
        n = (n - 1) / 26;
    }
    s
}

pub fn range_label(range: Range) -> String {
    format!(
        "{}{}:{}{}",
        col_name(range.start_col),
        range.start_row + 1,
        col_name(range.end_col),
        range.end_row + 1
    )
}

pub fn parse_a1_range(text: &str) -> Option<Range> {
    let re = Regex::new(r"^\$?([A-Za-z]{1,3})\$?(\d+)(?::\$?([A-Za-z]{1,3})\$?(\d+))?$").ok()?;
    let trimmed = text.trim();
    let caps = re.captures(trimmed)?;
    let start_col = col_idx(caps.get(1)?.as_str());
    let start_row = caps.get(2)?.as_str().parse::<i32>().ok()? - 1;
    let end_col = caps
        .get(3)
        .map(|m| col_idx(m.as_str()))
        .unwrap_or(start_col);
    let end_row = caps
        .get(4)
        .map(|m| m.as_str().parse::<i32>().unwrap_or(0) - 1)
        .unwrap_or(start_row);
    if start_col < 0 || start_row < 0 || end_col < 0 || end_row < 0 {
        return None;
    }
    Some(Range {
        start_row: start_row.min(end_row),
        start_col: start_col.min(end_col),
        end_row: start_row.max(end_row),
        end_col: start_col.max(end_col),
    })
}

