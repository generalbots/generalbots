//! Rust port of the slicer and sparkline assertions in
//! botui/ui/suite/tests/webtest-sheet-structured/10_structured.js.
use super::structured_core::{escape_html, numeric, parse_range, parse_ref, NumInput, StructuredRange};
use super::support::{require_all, require_text, suite};
use regex::Regex;
use std::collections::HashMap;
const SLICER_SRC: &str = "sheet/js/modules-sheet-advanced/40_structured_slicer.js";
const SPARK_SRC: &str = "sheet/js/modules-sheet-advanced/39_structured_sparklines.js";
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    pub cells: HashMap<(i64, i64), String>,
}
impl Grid {
    pub fn set(&mut self, reference: &str, value: &str) {
        if let Some((col, row)) = parse_ref(Some(reference)) {
            self.cells.insert((row, col), value.to_string());
        }
    }
    pub fn cell_value(&self, row: i64, col: i64) -> String {
        match self.cells.get(&(row, col)) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}
pub fn read_table(grid: &Grid, range_text: &str) -> Option<Table> {
    let range: StructuredRange = parse_range(Some(range_text))?;
    let mut headers = Vec::new();
    let mut col = range.start_col;
    while col <= range.end_col {
        headers.push(grid.cell_value(range.start_row, col));
        col += 1;
    }
    let mut rows = Vec::new();
    let mut row = range.start_row + 1;
    while row <= range.end_row {
        let mut values = Vec::new();
        let mut c = range.start_col;
        while c <= range.end_col {
            values.push(grid.cell_value(row, c));
            c += 1;
        }
        rows.push(values);
        row += 1;
    }
    Some(Table { headers, rows })
}
pub fn column_index(table: &Table, column: &str) -> i64 {
    let raw = column.trim();
    let digits = match Regex::new(r"^\d+$") {
        Ok(found) => found,
        Err(_) => return -1,
    };
    if digits.is_match(raw) {
        let parsed = match raw.parse::<i64>() {
            Ok(value) => value - 1,
            Err(_) => return -1,
        };
        if parsed >= 0 && parsed < table.headers.len() as i64 {
            return parsed;
        }
        return -1;
    }
    let lowered = raw.to_lowercase();
    for (index, header) in table.headers.iter().enumerate() {
        if header.to_lowercase() == lowered {
            return index as i64;
        }
    }
    -1
}
pub fn distinct_values(table: &Table, index: i64) -> Vec<String> {
    if index < 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for row in &table.rows {
        let value = match row.get(index as usize) {
            Some(found) => found.clone(),
            None => String::new(),
        };
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out
}
#[derive(Clone, Debug)]
pub struct SlicerModel {
    pub table: Table,
    pub index: i64,
    pub values: Vec<String>,
    pub selected: Vec<String>,
}
impl SlicerModel {
    pub fn open(grid: &Grid, range: &str, column: &str, initial: &[&str]) -> Option<Self> {
        let table = read_table(grid, range)?;
        let index = column_index(&table, column);
        if index < 0 {
            return None;
        }
        let values = distinct_values(&table, index);
        Some(SlicerModel {
            table,
            index,
            values,
            selected: initial.iter().map(|item| item.to_string()).collect(),
        })
    }
    pub fn toggle(&mut self, value: &str) {
        if let Some(at) = self.selected.iter().position(|item| item == value) {
            self.selected.remove(at);
        } else {
            self.selected.push(value.to_string());
        }
    }
    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }
    pub fn chip_pressed(&self, value: &str) -> bool {
        self.selected.iter().any(|item| item == value)
    }
    pub fn all_pressed(&self) -> bool {
        self.selected.is_empty()
    }
    pub fn data_rows(&self) -> usize {
        let body = if self.selected.is_empty() {
            self.table.rows.len()
        } else {
            self.table
                .rows
                .iter()
                .filter(|row| {
                    let value = match row.get(self.index as usize) {
                        Some(found) => found.as_str(),
                        None => "",
                    };
                    self.selected.iter().any(|item| item == value)
                })
                .count()
        };
        1 + body
    }
}
pub fn numeric_values(grid: &Grid, source: &str) -> Vec<f64> {
    let range = match parse_range(Some(source)) {
        Some(found) => found,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    let mut row = range.start_row;
    while row <= range.end_row {
        let mut col = range.start_col;
        while col <= range.end_col {
            let text = grid.cell_value(row, col);
            if let Some(value) = numeric(NumInput::Text(text.as_str())) {
                out.push(value);
            }
            col += 1;
        }
        row += 1;
    }
    out
}
fn fmt(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    if rounded == 0.0 {
        "0".to_string()
    } else {
        format!("{rounded}")
    }
}
pub fn sparkline_svg(values: &[f64], kind: &str, alt: &str) -> String {
    if values.is_empty() {
        return String::new();
    }
    let width = 100.0;
    let height = 24.0;
    let pad = 2.0;
    let mut low = values[0];
    let mut high = values[0];
    for value in values {
        if *value < low {
            low = *value;
        }
        if *value > high {
            high = *value;
        }
    }
    let span = if high - low == 0.0 { 1.0 } else { high - low };
    let scale_y = |value: f64| height - pad - ((value - low) / span) * (height - pad * 2.0);
    let step = if values.len() > 1 {
        (width - pad * 2.0) / (values.len() as f64 - 1.0)
    } else {
        0.0
    };
    let green = "#22c55e";
    let red = "#ef4444";
    let blue = "#38bdf8";
    let mut shapes = String::new();
    if kind == "line" {
        let points: Vec<String> = values
            .iter()
            .enumerate()
            .map(|(index, value)| format!("{},{}", fmt(pad + index as f64 * step), fmt(scale_y(*value))))
            .collect();
        shapes.push_str(&format!(
            "<polyline fill=\"none\" stroke=\"{blue}\" stroke-width=\"1.6\" points=\"{}\" />",
            points.join(" ")
        ));
        let last = match values.last() {
            Some(found) => *found,
            None => 0.0,
        };
        shapes.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"1.8\" fill=\"{blue}\" />",
            fmt(pad + (values.len() as f64 - 1.0) * step),
            fmt(scale_y(last))
        ));
    } else {
        let bar_width = ((width - pad * 2.0) / values.len() as f64 - 1.0).max(1.0);
        let zero = if low > 0.0 {
            height - pad
        } else if high < 0.0 {
            pad
        } else {
            scale_y(0.0)
        };
        shapes.push_str(&format!(
            "<line x1=\"{pad}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"var(--sheet-border, #334155)\" stroke-width=\"0.8\" />",
            fmt(zero),
            width - pad,
            fmt(zero)
        ));
        for (index, value) in values.iter().enumerate() {
            let x = pad + index as f64 * ((width - pad * 2.0) / values.len() as f64);
            let y = scale_y(*value);
            let positive = kind == "bar" || *value >= 0.0;
            let top = if kind == "winloss" { y.min(zero) } else { y };
            let h = if kind == "winloss" {
                (y - zero).abs().max(1.0)
            } else {
                (height - pad - y).max(1.0)
            };
            shapes.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" />",
                fmt(x),
                fmt(top),
                fmt(bar_width),
                fmt(h),
                if positive { green } else { red }
            ));
        }
    }
    let escaped = escape_html(alt);
    format!(
        "<svg class=\"ss-spark\" viewBox=\"0 0 100 24\" preserveAspectRatio=\"none\" role=\"img\" aria-label=\"{escaped}\"><title>{escaped}</title>{shapes}</svg>"
    )
}
fn seed_slicer() -> Grid {
    let mut grid = Grid::default();
    grid.set("A1", "Region");
    grid.set("B1", "Amount");
    grid.set("A2", "East");
    grid.set("B2", "10");
    grid.set("A3", "West");
    grid.set("B3", "20");
    grid.set("A4", "East");
    grid.set("B4", "30");
    grid
}
#[test]
fn structured_slicer_table_reads_headers_and_added_column() {
    let grid = seed_slicer();
    let first = match read_table(&grid, "A1:B4") {
        Some(found) => found,
        None => {
            assert!(false, "table range must parse");
            return;
        }
    };
    let second = match read_table(&grid, "A1:B4") {
        Some(found) => found,
        None => { assert!(false, "table range must parse"); return; }
    };
    assert_eq!(first.headers.join("|"), "Region|Amount");
    assert_eq!(first.rows.len(), 3);
    assert_eq!(first.rows[0].join("|"), "East|10");
    assert_eq!(first, second, "table read is deterministic");
    let mut added = grid.clone();
    added.set("C1", "Owner");
    added.set("C2", "Ann");
    added.set("C3", "Bob");
    added.set("C4", "Cid");
    let table = match read_table(&added, "A1:C4") {
        Some(found) => found,
        None => {
            assert!(false, "expanded table must parse");
            return;
        }
    };
    assert_eq!(table.headers.len(), 3);
    assert_eq!(table.headers[2], "Owner");
    assert!(table.rows.iter().all(|row| row.len() == 3));
    let slicer = suite(SLICER_SRC);
    require_all(
        &slicer,
        &[
            "function readTable(rangeText) {",
            "const range = S.parseRange(rangeText);",
            "headers.push(String(S.cellValue(range.start.row, c) || \"\"));",
            "row.push(String(S.cellValue(r, c) || \"\"));",
            "function columnIndex(table, column) {",
            "const lowered = raw.toLowerCase();",
            "return table.headers.findIndex(function (header) { return header.toLowerCase() === lowered; });",
        ],
        "slicer table/column contract",
    );
}
#[test]
fn structured_slicer_filters_multi_selects_and_clears() {
    let grid = seed_slicer();
    let mut model = match SlicerModel::open(&grid, "A1:B4", "region", &[]) {
        Some(found) => found,
        None => {
            assert!(false, "slicer must open on header name");
            return;
        }
    };
    assert_eq!(model.values, vec!["East".to_string(), "West".to_string()]);
    model.toggle("East");
    assert_eq!(model.data_rows(), 3, "one header plus two matching rows");
    assert!(!model.chip_pressed("West"));
    model.clear_selection();
    assert_eq!(model.data_rows(), 4, "cleared view restores all rows");
    assert!(model.values.iter().all(|value| !model.chip_pressed(value)));
    assert!(model.all_pressed());
    let mut multi = match SlicerModel::open(&grid, "A1:B4", "Region", &[]) {
        Some(found) => found,
        None => {
            assert!(false, "slicer must open");
            return;
        }
    };
    for value in multi.values.clone() {
        multi.toggle(&value);
    }
    assert_eq!(multi.data_rows(), 4, "multi-select keeps all four rows");
    let slicer = suite(SLICER_SRC);
    require_all(
        &slicer,
        &[
            "function openSlicer(entry) {",
            "chip.className = \"ss-structured-btn ss-structured-chip\";",
            "chip.setAttribute(\"aria-pressed\", selected[value] ? \"true\" : \"false\");",
            "all.setAttribute(\"aria-pressed\", Object.keys(selected).length ? \"false\" : \"true\");",
            "if (selected[value]) delete selected[value];",
            "else selected[value] = true;",
            "const clear = button(\"sheet-structured-slicer-clear\", \"Clear selection\", \"ss-structured-btn\");",
            "valueButtons.forEach(function (chip) { chip.setAttribute(\"aria-pressed\", \"false\"); });",
            "tableHost.innerHTML = html.join(\"\");",
        ],
        "slicer interaction contract",
    );
}
#[test]
fn structured_sparkline_svg_is_deterministic_and_escapes_alt() {
    let first = sparkline_svg(&[1.0, 2.0, 3.0], "line", "series");
    assert_eq!(first, sparkline_svg(&[1.0, 2.0, 3.0], "line", "series"));
    assert!(first != sparkline_svg(&[1.0, 3.0, 2.0], "line", "series"));
    assert!(first.contains("<polyline"));
    assert!(first.contains("viewBox=\"0 0 100 24\""));
    let rx = match Regex::new(r#"points="([^"]+)""#) {
        Ok(found) => found,
        Err(_) => {
            assert!(false, "bad points regex");
            return;
        }
    };
    let points = match rx.captures(&first).and_then(|caps| caps.get(1)) {
        Some(found) => found.as_str().to_string(),
        None => String::new(),
    };
    let pairs: Vec<&str> = points.split(' ').collect();
    assert_eq!(pairs.len(), 3, "point count mismatch");
    let parsed: Vec<Vec<f64>> = pairs
        .iter()
        .filter_map(|pair| {
            let parts: Vec<&str> = pair.split(',').collect();
            if parts.len() != 2 {
                return None;
            }
            let x = parts[0].parse::<f64>().ok()?;
            let y = parts[1].parse::<f64>().ok()?;
            Some(vec![x, y])
        })
        .collect();
    assert_eq!(parsed.len(), 3);
    assert!(parsed[2][1] < parsed[0][1], "ascending series rises on screen");
    assert_eq!(sparkline_svg(&[], "line", "series"), "");
    let bar = sparkline_svg(&[1.0, 2.0, 3.0], "bar", "series");
    assert_eq!(bar.matches("<rect ").count(), 3, "bar series rect count");
    let loss = sparkline_svg(&[-1.0, 2.0], "winloss", "series");
    let fills = match Regex::new(r##"fill="(#[0-9a-fA-F]{6})""##) {
        Ok(found) => found,
        Err(_) => {
            assert!(false, "bad fill regex");
            return;
        }
    };
    let colors: Vec<String> = fills
        .captures_iter(&loss)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    assert!(colors.len() >= 2 && colors[0] != colors[1], "win/loss colours distinct");
    let alt = sparkline_svg(&[1.0], "line", "<x>&\"'");
    assert!(alt.contains("&lt;x&gt;"));
    assert!(!alt.contains("<x>"));
    let spark = suite(SPARK_SRC);
    require_all(
        &spark,
        &[
            "function sparklineSvg(values, type, alt) {",
            "if (!values.length) return \"\";",
            "const TYPES = [\"line\", \"bar\", \"winloss\"];",
            "preserveAspectRatio=\"none\" role=\"img\" aria-label=\"' + S.escapeHtml(alt) + '\">",
            "if (type === \"line\") {",
            "shapes = '<polyline fill=\"none\" stroke=\"' + BLUE + '\" stroke-width=\"1.6\" points=\"' + points + '\" />';",
            "function numericValues(binding) {",
            "const value = S.numeric(S.cellValue(r, c));",
            "window.SheetStructuredSparklines = {",
        ],
        "sparkline svg/values contract",
    );
}
#[test]
fn structured_sparkline_values_read_numeric_cells_only() {
    let mut grid = Grid::default();
    grid.set("A1", "1");
    grid.set("A2", "2.5");
    grid.set("A3", "n/a");
    grid.set("A4", "3");
    assert_eq!(numeric_values(&grid, "A1:A4"), vec![1.0, 2.5, 3.0]);
}
