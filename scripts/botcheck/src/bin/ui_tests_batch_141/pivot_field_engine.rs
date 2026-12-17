use super::pivot_field_model::{
    extract_fields, find_field, normalize_ref, parse_range, shared_rows, Bounds, Def, FieldRef,
    Worksheet,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Acc {
    populated: usize,
    numbers: usize,
    sum: f64,
}

impl Acc {
    fn new() -> Self {
        Self { populated: 0, numbers: 0, sum: 0.0 }
    }

    fn add(&mut self, raw: &str) {
        if !raw.is_empty() {
            self.populated += 1;
        }
        if let Ok(number) = raw.parse::<f64>() {
            self.numbers += 1;
            self.sum += number;
        }
    }

    fn result(&self, agg: &str) -> Option<f64> {
        if agg == "COUNT" {
            return Some(self.populated as f64);
        }
        if agg == "COUNT_NUMBERS" {
            return Some(self.numbers as f64);
        }
        if self.numbers == 0 {
            return None;
        }
        match agg {
            "AVG" => Some(self.sum / self.numbers as f64),
            _ => Some(self.sum),
        }
    }
}

#[derive(Clone, Debug)]
struct Estimate {
    ok: bool,
    source_rows: usize,
    row_count: usize,
    col_count: usize,
    possible_cells: usize,
    level: String,
}

#[derive(Clone, Debug, Default)]
struct ComputeResult {
    ok: bool,
    row_keys: Vec<String>,
    col_keys: Vec<String>,
    row_total_values: BTreeMap<String, Vec<Option<f64>>>,
    col_total_values: BTreeMap<String, Vec<Option<f64>>>,
    grand_values: Vec<Option<f64>>,
    cells: BTreeMap<String, Option<f64>>,
    estimate: Option<Estimate>,
}

const MAX_MATRIX_CELLS: usize = 1_000_000;
const WARN_MATRIX_CELLS: usize = 10_000;

fn filter_test(raw: &str, filter: &FieldRef) -> bool {
    let listed = filter.values.iter().any(|value| value == raw);
    if filter.operator == "exclude" {
        !listed
    } else if filter.values.is_empty() {
        !raw.is_empty()
    } else {
        listed
    }
}

fn compute_sync(ws: &Worksheet, range: Bounds, def: &Def, fields: &[super::pivot_field_model::Field]) -> ComputeResult {
    if def.values.is_empty() {
        return ComputeResult::default();
    }
    let find_col = |name: &str| find_field(fields, name).map(|field| field.col).unwrap_or(0);
    let row_cols: Vec<usize> = def.rows.iter().map(|item| find_col(&item.field_id)).collect();
    let col_cols: Vec<usize> = def.cols.iter().map(|item| find_col(&item.field_id)).collect();
    let measure_cols: Vec<(usize, String)> = def
        .values
        .iter()
        .map(|item| (find_col(&item.field_id), item.agg.clone()))
        .collect();
    let filters: Vec<(usize, FieldRef)> = def
        .filters
        .iter()
        .map(|item| (find_col(&item.field_id), item.clone()))
        .collect();
    let mut row_set: BTreeSet<String> = BTreeSet::new();
    let mut col_set: BTreeSet<String> = BTreeSet::new();
    let mut row_keys: Vec<String> = Vec::new();
    let mut col_keys: Vec<String> = Vec::new();
    let mut source_rows = 0usize;
    let mut cell_acc: BTreeMap<(String, String, usize), Acc> = BTreeMap::new();
    let mut row_acc: BTreeMap<(String, usize), Acc> = BTreeMap::new();
    let mut col_acc: BTreeMap<(String, usize), Acc> = BTreeMap::new();
    let mut grand: Vec<Acc> = vec![Acc::new(); measure_cols.len()];
    for r in (range.r1 + 1)..=range.r2 {
        if !filters.iter().all(|(col, filter)| filter_test(&ws.cell(r, *col), filter)) {
            continue;
        }
        source_rows += 1;
        let row_key = row_cols
            .iter()
            .map(|col| ws.cell(r, *col))
            .collect::<Vec<String>>()
            .join("\u{0}");
        let col_key = col_cols
            .iter()
            .map(|col| ws.cell(r, *col))
            .collect::<Vec<String>>()
            .join("\u{0}");
        if !row_cols.is_empty() && row_set.insert(row_key.clone()) {
            row_keys.push(row_key.clone());
        }
        if !col_cols.is_empty() && col_set.insert(col_key.clone()) {
            col_keys.push(col_key.clone());
        }
        for (m, measure) in measure_cols.iter().enumerate() {
            let col = &measure.0;
            let raw = ws.cell(r, *col);
            cell_acc
                .entry((row_key.clone(), col_key.clone(), m))
                .or_insert_with(Acc::new)
                .add(&raw);
            row_acc
                .entry((row_key.clone(), m))
                .or_insert_with(Acc::new)
                .add(&raw);
            col_acc
                .entry((col_key.clone(), m))
                .or_insert_with(Acc::new)
                .add(&raw);
            grand[m].add(&raw);
        }
        if row_cols.is_empty() && row_set.insert(String::new()) {
            row_keys.push(String::new());
        }
        if col_cols.is_empty() && col_set.insert(String::new()) {
            col_keys.push(String::new());
        }
    }
    row_keys.sort();
    col_keys.sort();
    let row_count = row_keys.len().max(1);
    let col_count = col_keys.len().max(1);
    let possible_cells = row_count * col_count * measure_cols.len().max(1);
    let level = if possible_cells > MAX_MATRIX_CELLS {
        "block"
    } else if possible_cells > WARN_MATRIX_CELLS {
        "warn"
    } else {
        "ok"
    };
    let estimate = Estimate {
        ok: level != "block",
        source_rows,
        row_count,
        col_count,
        possible_cells,
        level: level.to_string(),
    };
    let mut cells = BTreeMap::new();
    for ((rk, ck, m), acc) in &cell_acc {
        let value = acc.result(&measure_cols[*m].1);
        if value.is_some() {
            cells.insert(format!("{rk}\u{0}{ck}\u{0}{m}"), value);
        }
    }
    let mut row_totals = BTreeMap::new();
    for rk in &row_keys {
        let values = measure_cols
            .iter()
            .enumerate()
            .map(|(m, (_, agg))| row_acc.get(&(rk.clone(), m)).and_then(|acc| acc.result(agg)))
            .collect();
        row_totals.insert(rk.clone(), values);
    }
    let mut col_totals = BTreeMap::new();
    for ck in &col_keys {
        let values = measure_cols
            .iter()
            .enumerate()
            .map(|(m, (_, agg))| col_acc.get(&(ck.clone(), m)).and_then(|acc| acc.result(agg)))
            .collect();
        col_totals.insert(ck.clone(), values);
    }
    let grand_values = measure_cols
        .iter()
        .enumerate()
        .map(|(m, (_, agg))| grand[m].result(agg))
        .collect();
    ComputeResult {
        ok: true,
        row_keys,
        col_keys,
        row_total_values: row_totals,
        col_total_values: col_totals,
        grand_values,
        cells,
        estimate: Some(estimate),
    }
}

#[test]
fn pivot_filter_and_large_matrix_model() {
    let ws = Worksheet::from_rows(&shared_rows());
    let bounds = parse_range("A1:D4").unwrap_or(Bounds { r1: 0, c1: 0, r2: 0, c2: 0 });
    let fields = extract_fields(&ws, bounds);
    let def = Def {
        rows: vec![normalize_ref("Region", "rows", &fields)],
        cols: Vec::new(),
        values: vec![
            FieldRef {
                field: "Sales".into(),
                field_id: "col:1".into(),
                area: "values".into(),
                label: "Sales".into(),
                agg: "SUM".into(),
                operator: "include".into(),
                values: Vec::new(),
            },
            FieldRef {
                field: "OrderID".into(),
                field_id: "col:3".into(),
                area: "values".into(),
                label: "OrderID".into(),
                agg: "COUNT".into(),
                operator: "include".into(),
                values: Vec::new(),
            },
        ],
        filters: vec![FieldRef {
            field: "Region".into(),
            field_id: "col:0".into(),
            area: "filters".into(),
            label: "Region".into(),
            agg: "SUM".into(),
            operator: "exclude".into(),
            values: vec!["West".into()],
        }],
    };
    let result = compute_sync(&ws, bounds, &def, &fields);
    assert!(result.ok);
    assert_eq!(result.row_keys, vec!["East".to_string()]);
    assert_eq!(
        result.row_total_values.get("East").cloned().unwrap_or_default(),
        vec![Some(10.0), Some(2.0)]
    );
    assert_eq!(
        result.col_total_values.get("").cloned().unwrap_or_default(),
        vec![Some(10.0), Some(2.0)]
    );
    assert_eq!(result.grand_values, vec![Some(10.0), Some(2.0)]);

    let mut rows: Vec<Vec<String>> = vec![vec!["Row".into(), "Col".into(), "Amount".into()]];
    for i in 0..500usize {
        rows.push(vec![format!("K{i}"), format!("C{i}"), format!("{}", i + 1)]);
    }
    let large = Worksheet::from_rows(&rows);
    let range = parse_range("A1:C501").unwrap_or(Bounds { r1: 0, c1: 0, r2: 0, c2: 0 });
    let fields = extract_fields(&large, range);
    let def = Def {
        rows: vec![normalize_ref("Row", "rows", &fields)],
        cols: vec![normalize_ref("Col", "cols", &fields)],
        values: vec![FieldRef {
            field: "Amount".into(),
            field_id: "col:2".into(),
            area: "values".into(),
            label: "Amount".into(),
            agg: "SUM".into(),
            operator: "include".into(),
            values: Vec::new(),
        }],
        filters: Vec::new(),
    };
    let result = compute_sync(&large, range, &def, &fields);
    assert!(result.ok);
    let estimate = result.estimate.clone().unwrap_or(Estimate {
        ok: false,
        source_rows: 0,
        row_count: 0,
        col_count: 0,
        possible_cells: 0,
        level: String::new(),
    });
    assert_eq!(estimate.level, "warn");
    assert_eq!(estimate.possible_cells, 250_000);
    assert_eq!(estimate.row_count, 500);
    assert_eq!(estimate.col_count, 500);
    assert_eq!(result.row_keys.len(), 500);
    assert_eq!(result.col_keys.len(), 500);
    assert_eq!(result.cells.len(), 500, "only occupied cells stored");
    assert_eq!(result.grand_values, vec![Some(125_250.0)]);
    assert_eq!(estimate.source_rows, 500);
    assert!(estimate.ok);
}
