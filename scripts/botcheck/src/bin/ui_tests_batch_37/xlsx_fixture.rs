use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

use super::cell_cache::CellCache;
use super::sheet_geometry::{SheetBook, Worksheet};

pub const ROWS: i64 = 5000;
pub const COLS: i64 = 50;
pub const TOTAL_CELLS: i64 = ROWS * COLS;
pub const VALUE_LENGTH: usize = 200;
pub const VIEW_ROWS: usize = 60;
pub const VIEW_COLS: usize = 26;
pub const VIEW_CELLS: usize = VIEW_ROWS * VIEW_COLS;

pub struct LargeFixture {
    pub book: SheetBook,
    pub source_bytes: usize,
}

fn build_large_fixture() -> LargeFixture {
    let mut data = HashMap::new();
    let mut source_bytes = 0usize;
    for row in 0..ROWS {
        for col in 0..COLS {
            let key = format!("{row},{col}");
            let mut text = format!("v{row}-{col}");
            if text.len() < VALUE_LENGTH {
                text.push_str(&"x".repeat(VALUE_LENGTH - text.len()));
            }
            source_bytes += key.len() + text.len();
            data.insert(key, json!({ "value": text }));
        }
    }
    LargeFixture {
        book: SheetBook {
            id: "big-workbook".to_string(),
            name: "fifty-megabytes.xlsx".to_string(),
            worksheets: vec![Worksheet {
                name: "Sheet1".to_string(),
                data,
            }],
        },
        source_bytes,
    }
}

pub fn large_fixture() -> &'static LargeFixture {
    static FIXTURE: OnceLock<LargeFixture> = OnceLock::new();
    FIXTURE.get_or_init(build_large_fixture)
}

pub fn first_viewport_cells_value() -> Value {
    let mut cells = Map::new();
    for row in 0..VIEW_ROWS {
        for col in 0..VIEW_COLS {
            cells.insert(
                format!("{row},{col}"),
                json!({ "value": format!("w{row}-{col}") }),
            );
        }
    }
    Value::Object(cells)
}

pub fn first_viewport_body(id: &str) -> Value {
    json!({
        "id": id,
        "worksheet": 0,
        "worksheet_name": "Sheet1",
        "cells": first_viewport_cells_value(),
    })
}

pub fn cell_value<'a>(cells: &'a mut CellCache, key: &str) -> Option<&'a str> {
    cells
        .get(key)
        .and_then(|cell| cell.get("value"))
        .and_then(Value::as_str)
}
