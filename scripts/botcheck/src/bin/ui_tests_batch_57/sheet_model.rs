use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const MAX_CELLS: usize = 500;
pub const STALE_WORKBOOK_MESSAGE: &str =
    "This AI request belongs to another workbook. Close and reopen the assistant.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub value: String,
    pub formula: String,
}

impl Cell {
    pub fn value(value: &str) -> Self {
        Self {
            value: value.to_string(),
            formula: String::new(),
        }
    }

    pub fn with_formula(value: &str, formula: &str) -> Self {
        Self {
            value: value.to_string(),
            formula: formula.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Worksheet {
    pub id: Option<String>,
    pub name: String,
    pub data: BTreeMap<(i32, i32), Cell>,
}

impl Worksheet {
    pub fn new(id: Option<&str>, name: &str, cells: &[((i32, i32), Cell)]) -> Self {
        let mut data = BTreeMap::new();
        for (position, cell) in cells {
            data.insert(*position, cell.clone());
        }
        Self {
            id: id.map(str::to_string),
            name: name.to_string(),
            data,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Book {
    pub id: String,
    pub name: String,
    pub worksheets: Vec<Worksheet>,
}

#[derive(Clone, Debug)]
pub struct Instance {
    pub window_id: String,
    pub grid_cells: BTreeMap<(i32, i32), Cell>,
    pub selected_row: i32,
    pub selected_col: i32,
    pub loaded_sheet: Option<Book>,
    pub sheet_id: String,
    pub worksheet_index: i32,
}
impl Instance {
    pub fn new(
        window_id: &str,
        book: &Book,
        worksheet_index: i32,
        grid_worksheet_index: i32,
    ) -> Self {
        let mut grid_cells = BTreeMap::new();
        if let Some(worksheet) = book.worksheets.get(grid_worksheet_index.max(0) as usize) {
            for (position, cell) in &worksheet.data {
                grid_cells.insert(*position, cell.clone());
            }
        }
        Self {
            window_id: window_id.to_string(),
            grid_cells,
            selected_row: 1,
            selected_col: 1,
            loaded_sheet: Some(book.clone()),
            sheet_id: book.id.clone(),
            worksheet_index,
        }
    }
    pub fn set_cell(&mut self, row: i32, col: i32, cell: Cell) {
        self.grid_cells.insert((row, col), cell);
    }
    pub fn switch_book(&mut self, book: &Book) {
        self.loaded_sheet = Some(book.clone());
        self.sheet_id = book.id.clone();
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub start_row: i32,
    pub start_col: i32,
    pub end_row: i32,
    pub end_col: i32,
}
pub fn b2_bounds() -> Bounds {
    Bounds {
        start_row: 1,
        start_col: 1,
        end_row: 1,
        end_col: 1,
    }
}
pub fn sensible(bounds: Bounds) -> Bounds {
    Bounds {
        start_row: bounds.start_row.min(bounds.end_row),
        start_col: bounds.start_col.min(bounds.end_col),
        end_row: bounds.start_row.max(bounds.end_row),
        end_col: bounds.start_col.max(bounds.end_col),
    }
}
pub fn col_name(index: i32) -> String {
    if index < 0 {
        return "A".to_string();
    }
    let mut n = index + 1;
    let mut name = String::new();
    while n > 0 {
        let remainder = (n - 1) % 26;
        let letter = match u8::try_from(remainder + 65) {
            Ok(byte) => byte as char,
            Err(_) => 'A',
        };
        name.insert(0, letter);
        n = (n - 1) / 26;
    }
    name
}
pub fn range_text(bounds: &Bounds) -> String {
    let first = format!("{}{}", col_name(bounds.start_col), bounds.start_row + 1);
    let last = format!("{}{}", col_name(bounds.end_col), bounds.end_row + 1);
    if first == last {
        first
    } else {
        format!("{first}:{last}")
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellEntry {
    pub address: String,
    pub row: i32,
    pub col: i32,
    pub value: String,
    pub formula: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionSnapshot {
    pub sheet_id: String,
    pub worksheet_index: i32,
    pub worksheet_id: String,
    pub worksheet_name: String,
    pub range: String,
    pub bounds: Bounds,
    pub addresses: Vec<String>,
    pub cells: Vec<CellEntry>,
    pub active_cell: CellEntry,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub sheet_id: String,
    pub worksheet_index: i32,
    pub worksheet_id: String,
    pub worksheet_name: String,
    pub selection: SelectionSnapshot,
}
pub fn workbook_id(instance: &Instance) -> String {
    let id = match &instance.loaded_sheet {
        Some(book) if !book.id.trim().is_empty() => book.id.clone(),
        _ => instance.sheet_id.clone(),
    };
    let trimmed = id.trim().to_string();
    if trimmed == "loading" {
        String::new()
    } else {
        trimmed
    }
}
pub fn worksheet_at(book: &Book, index: i32) -> Option<&Worksheet> {
    if index < 0 {
        return None;
    }
    book.worksheets.get(index as usize)
}
pub fn worksheet_identity(worksheet: &Worksheet, index: i32) -> String {
    match &worksheet.id {
        Some(id) if !id.trim().is_empty() => id.clone(),
        _ => index.to_string(),
    }
}
fn cell_value(instance: &Instance, book: Option<&Book>, worksheet: Option<&Worksheet>, row: i32, col: i32) -> Cell {
    if let Some(cell) = instance.grid_cells.get(&(row, col)) {
        return cell.clone();
    }
    let _ = &instance.window_id;
    if let Some(ws) = worksheet {
        if let Some(cell) = ws.data.get(&(row, col)) {
            return cell.clone();
        }
    }
    let _ = book;
    Cell::value("")
}
fn cell_entry(
    instance: &Instance,
    book: Option<&Book>,
    worksheet: Option<&Worksheet>,
    row: i32,
    col: i32,
) -> CellEntry {
    let cell = cell_value(instance, book, worksheet, row, col);
    CellEntry {
        address: format!("{}{}", col_name(col), row + 1),
        row,
        col,
        value: cell.value,
        formula: if cell.formula.is_empty() {
            None
        } else {
            Some(cell.formula)
        },
    }
}
pub fn build_selection(
    instance: &Instance,
    book: Option<&Book>,
    bounds: Bounds,
    sheet_id: &str,
    index: i32,
    worksheet: Option<&Worksheet>,
) -> SelectionSnapshot {
    let bounds = sensible(bounds);
    let worksheet_name = worksheet.map(|ws| ws.name.clone()).unwrap_or_default();
    let worksheet_id = match worksheet {
        Some(ws) => worksheet_identity(ws, index),
        None => index.to_string(),
    };
    let mut cells = Vec::new();
    let mut addresses = Vec::new();
    let mut count = 0usize;
    let mut row = bounds.start_row;
    while row <= bounds.end_row && count < MAX_CELLS {
        let mut col = bounds.start_col;
        while col <= bounds.end_col && count < MAX_CELLS {
            let entry = cell_entry(instance, book, worksheet, row, col);
            addresses.push(entry.address.clone());
            cells.push(entry);
            count += 1;
            col += 1;
        }
        row += 1;
    }
    let (active_row, active_col) = if instance.selected_row < bounds.start_row
        || instance.selected_row > bounds.end_row
        || instance.selected_col < bounds.start_col
        || instance.selected_col > bounds.end_col
    {
        (bounds.start_row, bounds.start_col)
    } else {
        (instance.selected_row, instance.selected_col)
    };
    let active_cell = cell_entry(instance, book, worksheet, active_row, active_col);
    SelectionSnapshot {
        sheet_id: sheet_id.to_string(),
        worksheet_index: index,
        worksheet_id,
        worksheet_name,
        range: range_text(&bounds),
        bounds,
        addresses,
        cells,
        active_cell,
    }
}

pub fn capture(instance: &Instance, bounds: Bounds) -> Snapshot {
    let book = instance.loaded_sheet.clone();
    let index = instance.worksheet_index.max(0);
    let worksheet = book.as_ref().and_then(|book| worksheet_at(book, index));
    let sheet_id = workbook_id(instance);
    let selection = build_selection(
        instance,
        book.as_ref(),
        bounds,
        &sheet_id,
        index,
        worksheet,
    );
    Snapshot {
        sheet_id,
        worksheet_index: index,
        worksheet_id: worksheet
            .map(|ws| worksheet_identity(ws, index))
            .unwrap_or_else(|| index.to_string()),
        worksheet_name: worksheet.map(|ws| ws.name.clone()).unwrap_or_default(),
        selection,
    }
}

pub fn refresh(snapshot: &Snapshot, instance: &Instance) -> Option<SelectionSnapshot> {
    let book = instance.loaded_sheet.clone();
    let index = instance.worksheet_index.max(0);
    let worksheet = book.as_ref().and_then(|book| worksheet_at(book, index));
    let bounds = sensible(snapshot.selection.bounds);
    Some(build_selection(
        instance,
        book.as_ref(),
        bounds,
        &snapshot.sheet_id,
        index,
        worksheet,
    ))
}

pub fn stale_reason(snapshot: &Snapshot, instance: &Instance) -> Option<String> {
    let live_id = workbook_id(instance);
    if live_id != snapshot.sheet_id {
        return Some(STALE_WORKBOOK_MESSAGE.to_string());
    }
    let live_index = instance.worksheet_index.max(0);
    if live_index != snapshot.worksheet_index {
        return Some(STALE_WORKBOOK_MESSAGE.to_string());
    }
    let book = match &instance.loaded_sheet {
        Some(book) => book,
        None => return Some(STALE_WORKBOOK_MESSAGE.to_string()),
    };
    let worksheet = match worksheet_at(book, snapshot.worksheet_index) {
        Some(worksheet) => worksheet,
        None => return Some(STALE_WORKBOOK_MESSAGE.to_string()),
    };
    if !snapshot.worksheet_id.is_empty()
        && worksheet_identity(worksheet, snapshot.worksheet_index) != snapshot.worksheet_id
    {
        return Some(STALE_WORKBOOK_MESSAGE.to_string());
    }
    if !snapshot.worksheet_name.is_empty()
        && !worksheet.name.is_empty()
        && worksheet.name != snapshot.worksheet_name
    {
        return Some(STALE_WORKBOOK_MESSAGE.to_string());
    }
    None
}

pub fn put_request_parameters(
    parameters: &mut BTreeMap<String, Value>,
    snapshot: &Snapshot,
    selection: &SelectionSnapshot,
) {
    parameters.insert("id".to_string(), json!(snapshot.sheet_id.clone()));
    parameters.insert("sheet_id".to_string(), json!(snapshot.sheet_id.clone()));
    parameters.insert(
        "worksheet_id".to_string(),
        json!(if snapshot.worksheet_id.is_empty() {
            snapshot.worksheet_index.to_string()
        } else {
            snapshot.worksheet_id.clone()
        }),
    );
    parameters.insert("worksheet_index".to_string(), json!(snapshot.worksheet_index));
    parameters.insert("worksheet_name".to_string(), json!(snapshot.worksheet_name.clone()));
    let cells: Vec<Value> = selection
        .cells
        .iter()
        .map(|entry| {
            let mut cell = serde_json::Map::new();
            cell.insert("address".to_string(), json!(entry.address.clone()));
            cell.insert("row".to_string(), json!(entry.row));
            cell.insert("col".to_string(), json!(entry.col));
            cell.insert("value".to_string(), json!(entry.value.clone()));
            if let Some(formula) = &entry.formula {
                cell.insert("formula".to_string(), json!(formula.clone()));
            }
            Value::Object(cell)
        })
        .collect();
    let active = selection.active_cell.clone();
    let mut active_map = serde_json::Map::new();
    active_map.insert("address".to_string(), json!(active.address.clone()));
    active_map.insert("row".to_string(), json!(active.row));
    active_map.insert("col".to_string(), json!(active.col));
    active_map.insert("value".to_string(), json!(active.value.clone()));
    if let Some(formula) = active.formula {
        active_map.insert("formula".to_string(), json!(formula));
    }
    parameters.insert(
        "selection".to_string(),
        json!({
            "sheet_id": selection.sheet_id.clone(),
            "worksheet_index": selection.worksheet_index,
            "worksheet_id": selection.worksheet_id.clone(),
            "worksheet_name": selection.worksheet_name.clone(),
            "range": selection.range.clone(),
            "addresses": selection.addresses.clone(),
            "cells": cells,
        }),
    );
    parameters.insert("active_cell".to_string(), Value::Object(active_map));
}

fn parse_ref(text: &str) -> Option<(i32, i32)> {
    let pattern = match Regex::new(r"^\$?([A-Za-z]+)\$?(\d+)$") {
        Ok(regex) => regex,
        Err(_) => return None,
    };
    let trimmed = text.trim();
    let capture = pattern.captures(trimmed)?;
    let letters = capture.get(1)?.as_str().to_uppercase();
    let mut column = 0i32;
    for ch in letters.chars() {
        column = column * 26 + (ch as i32 - 'A' as i32 + 1);
    }
    let row = capture.get(2)?.as_str().parse::<i32>().ok()?;
    if row <= 0 || column < 1 {
        return None;
    }
    Some((row - 1, column - 1))
}

pub fn parse_range(text: &str) -> Option<Bounds> {
    let trimmed = text.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.is_empty() || parts.len() > 2 || parts[0].is_empty() {
        return None;
    }
    let start = parse_ref(parts[0])?;
    let end = parse_ref(parts.get(1).copied().unwrap_or(parts[0]))?;
    Some(sensible(Bounds {
        start_row: start.0,
        start_col: start.1,
        end_row: end.0,
        end_col: end.1,
    }))
}
