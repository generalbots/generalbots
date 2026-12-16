use std::collections::HashMap;

use regex::Regex;
use serde_json::{json, Value};

use super::read_repo;

include!("sheet_sort_core_a.rs");
include!("sheet_sort_core_b.rs");
include!("sheet_sort_range.rs");
include!("sheet_sort_fixtures.rs");

#[test]
fn sheet_sort_maps_sort_module_contract() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/sheet/js/modules-sheet-advanced/11_sort.js")?;
    assert!(source.contains("compareCells: compareCells"));
    assert!(source.contains("sortRows: sortRows"));
    assert!(source.contains("function partialSelection(scope, col)"));
    let range = read_repo("botui/ui/suite/sheet/js/modules-sheet-advanced/11a_sort_range.js")?;
    assert!(range.contains("function selectionAnchorRow(selectionRange, sortCol)"));
    assert!(range.contains("const fromSelection = selectionAnchorRow(selectionRange, sortCol);"));
    Ok(())
}

#[test]
fn sheet_sort_invoice_ranges_sentinels_and_formulas() -> Result<(), String> {
    let ws = invoice_worksheet();
    let grid = install_invoice_grid(invoice_cells(), Range { start_row: 1, start_col: 1, end_row: 1, end_col: 1 });
    let (req, _) = sort_range(&grid, &ws, 1, true).ok_or("single-cell sort missing")?;
    assert_eq!(req.url, "/api/sheet/sort");
    assert_eq!((req.start_row, req.start_col, req.end_row, req.end_col), (1, 0, 3, 2));
    let asc = apply_sort_to_cells(&grid.cells, &req);
    assert_eq!(invoice_row(&asc, 1), ("B".into(), 100, 20, "=B2*0.2".into()));
    assert_eq!(invoice_row(&asc, 2), ("A".into(), 200, 40, "=B3*0.2".into()));
    assert_eq!(invoice_row(&asc, 3), ("C".into(), 300, 60, "=B4*0.2".into()));
    assert_eq!(asc.get("8,5").map(Cell::text).as_deref(), Some("KEEP"));
    assert_eq!(asc.get("0,1").map(Cell::text).as_deref(), Some("Amount"));

    let partial = install_invoice_grid(invoice_cells(), Range { start_row: 1, start_col: 1, end_row: 3, end_col: 1 });
    let (preq, scope) = sort_range(&partial, &ws, 1, true).ok_or("partial sort missing")?;
    assert_eq!((preq.start_row, preq.start_col, preq.end_row, preq.end_col), (1, 0, 3, 2));
    assert_eq!(scope.source, "table");
    assert!(scope.expanded);
    assert_eq!(partial_selection(&scope, 1), Some(Range { start_row: 1, start_col: 1, end_row: 3, end_col: 1 }));

    let full = install_invoice_grid(invoice_cells(), Range { start_row: 0, start_col: 0, end_row: 3, end_col: 2 });
    let (freq, _) = sort_range(&full, &ws, 1, false).ok_or("full sort missing")?;
    assert_eq!((freq.start_row, freq.start_col, freq.end_row, freq.end_col), (1, 0, 3, 2));
    let desc = apply_sort_to_cells(&full.cells, &freq);
    assert_eq!(invoice_row(&desc, 1), ("C".into(), 300, 60, "=B2*0.2".into()));
    assert_eq!(invoice_row(&desc, 2), ("A".into(), 200, 40, "=B3*0.2".into()));
    assert_eq!(invoice_row(&desc, 3), ("B".into(), 100, 20, "=B4*0.2".into()));
    assert_eq!(desc.get("8,5").map(Cell::text).as_deref(), Some("KEEP"));
    assert_eq!(desc.get("0,1").map(Cell::text).as_deref(), Some("Amount"));
    assert_ne!(invoice_row(&desc, 1).0, "A");
    assert_ne!(invoice_row(&desc, 2).0, "B");
    Ok(())
}

#[test]
fn sheet_sort_below_filter_and_fallbacks() -> Result<(), String> {
    let ws = invoice_worksheet();
    let mut cells = invoice_cells();
    cells.insert("4,1".into(), Cell::val("150"));
    cells.insert("4,2".into(), Cell::val("30"));
    let below = install_invoice_grid(cells, Range { start_row: 4, start_col: 1, end_row: 4, end_col: 1 });
    let (req, _) = sort_range(&below, &ws, 1, true).ok_or("below sort missing")?;
    assert!(req.start_row >= 4);
    assert!(req.end_row <= 4);
    assert!(req.end_col <= 2);

    let no_tables = Worksheet { tables: Vec::new(), autofilter: Some("A1:C4".into()) };
    let filter_grid = install_invoice_grid(invoice_cells(), Range { start_row: 1, start_col: 1, end_row: 1, end_col: 1 });
    let (req, _) = sort_range(&filter_grid, &no_tables, 1, true).ok_or("filter sort missing")?;
    assert_eq!((req.start_row, req.start_col, req.end_row, req.end_col), (1, 0, 3, 2));

    let no_filter = Worksheet { tables: Vec::new(), autofilter: None };
    let records = install_invoice_grid(invoice_cells(), Range { start_row: 1, start_col: 1, end_row: 1, end_col: 1 });
    let (req, _) = sort_range(&records, &no_filter, 1, true).ok_or("records sort missing")?;
    assert_eq!((req.start_row, req.start_col, req.end_row, req.end_col), (1, 0, 3, 2));
    Ok(())
}

#[test]
fn sheet_sort_mixed_policy_and_total_order() -> Result<(), String> {
    let issue_cell = |kind: &str| -> Cell {
        match kind {
            "n2" => Cell::typed("2", "number", json!(2)),
            "n10" => Cell::typed("10", "number", json!(10)),
            _ => Cell::typed("15", "text", json!("15")),
        }
    };
    let sample = vec![
        ("A", issue_cell("n2")),
        ("B", issue_cell("n10")),
        ("C", issue_cell("t15")),
    ];
    let perms: Vec<Vec<(&str, Cell)>> = vec![
        vec![sample[0].clone(), sample[1].clone(), sample[2].clone()],
        vec![sample[0].clone(), sample[2].clone(), sample[1].clone()],
        vec![sample[1].clone(), sample[0].clone(), sample[2].clone()],
        vec![sample[1].clone(), sample[2].clone(), sample[0].clone()],
        vec![sample[2].clone(), sample[0].clone(), sample[1].clone()],
        vec![sample[2].clone(), sample[1].clone(), sample[0].clone()],
    ];
    let mut orders = Vec::new();
    for perm in perms {
        let mut rows: Vec<Vec<Option<Cell>>> = perm
            .iter()
            .map(|(id, cell)| vec![Some(cell.clone()), Some(Cell::val(*id))])
            .collect();
        sort_rows(&mut rows, 0, true);
        orders.push(rows.iter().map(|r| r[1].as_ref().map(Cell::text).unwrap_or_default()).collect::<String>());
    }
    assert_eq!(orders, vec!["ABC".to_string(); 6]);
    let mut desc_rows: Vec<Vec<Option<Cell>>> = sample
        .iter()
        .map(|(id, cell)| vec![Some(cell.clone()), Some(Cell::val(*id))])
        .collect();
    sort_rows(&mut desc_rows, 0, false);
    let desc: Vec<String> = desc_rows.iter().map(|r| r[1].as_ref().map(Cell::text).unwrap_or_default()).collect();
    assert_eq!(desc, vec!["C".to_string(), "B".to_string(), "A".to_string()]);

    let values: Vec<Option<Cell>> = vec![
        Some(Cell::typed("2", "number", json!(2))),
        Some(Cell::typed("10", "number", json!(10))),
        Some(Cell::typed("15", "text", json!("15"))),
        Some(Cell::typed("007", "text", json!("007"))),
        Some(Cell::typed("apple", "text", json!("apple"))),
        Some(Cell::typed("TRUE", "bool", json!(true))),
        Some(Cell::typed("#DIV/0!", "error", json!("#DIV/0!"))),
        None,
    ];
    for i in 0..values.len() {
        for j in 0..values.len() {
            let forward = compare_cells(values[i].as_ref(), values[j].as_ref());
            let backward = compare_cells(values[j].as_ref(), values[i].as_ref());
            assert_eq!(forward.signum(), -backward.signum());
            for k in 0..values.len() {
                let next = compare_cells(values[j].as_ref(), values[k].as_ref());
                let span = compare_cells(values[i].as_ref(), values[k].as_ref());
                if forward < 0 && next < 0 {
                    assert!(span < 0, "comparator must be transitive");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn sheet_sort_mixed_labels_stable_and_descending() -> Result<(), String> {
    let ws = mixed_worksheet();
    let original_cells = mixed_cells();
    let original = mixed_labels(&original_cells);
    let single = Range { start_row: 1, start_col: 1, end_row: 1, end_col: 1 };
    let (_, asc_cells) = apply_and_sort(&original_cells, &ws, single, 1, true);
    let asc = mixed_labels(&asc_cells);
    let expected_asc = ["ca", "n2", "n2b", "n10", "n10b", "t2b", "t2a", "t007", "t010", "t10", "apple", "banana", ""]
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    assert_eq!(asc, expected_asc);
    let mut sorted_asc = asc.clone();
    let mut sorted_original = original.clone();
    sorted_asc.sort();
    sorted_original.sort();
    assert_eq!(sorted_asc, sorted_original);
    let (_, again_cells) = apply_and_sort(&asc_cells, &ws, single, 1, true);
    assert_eq!(mixed_labels(&again_cells), asc);
    let (_, desc_cells) = apply_and_sort(&original_cells, &ws, single, 1, false);
    let expected_desc = ["", "banana", "apple", "t10", "t010", "t007", "t2b", "t2a", "n10", "n10b", "n2", "n2b", "ca"]
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    assert_eq!(mixed_labels(&desc_cells), expected_desc);
    Ok(())
}

#[test]
fn sheet_sort_selection_scope_keeps_anchor_column() -> Result<(), String> {
    let mut cells = HashMap::new();
    for (r, c, v) in [
        (0, 0, "Invoice"), (0, 1, "Amount"), (1, 0, "A"), (1, 1, "200"),
        (2, 0, "B"), (2, 1, "100"), (3, 0, "C"), (3, 1, "300"),
        (6, 4, "Other"), (6, 5, "Value"), (7, 4, "X"), (7, 5, "1"),
        (8, 4, "Y"), (8, 5, "2"),
    ] {
        cells.insert(key(r, c), Cell::val(v));
    }
    let ws = Worksheet {
        tables: vec![Table::new(0, 0, 3, 1, true), Table::new(6, 4, 8, 5, true)],
        autofilter: None,
    };
    let grid = SortGrid {
        cells: cells.clone(),
        total_rows: 100,
        total_cols: 26,
        selection: Some(Range { start_row: 6, start_col: 4, end_row: 7, end_col: 5 }),
    };
    let (req, _) = sort_range(&grid, &ws, 1, true).ok_or("another-table sort missing")?;
    assert_eq!((req.start_row, req.start_col, req.end_row, req.end_col), (1, 0, 3, 1));
    assert_eq!(req.sort_col, 1);

    cells.insert("4,1".into(), Cell::val("150"));
    cells.insert("4,2".into(), Cell::val("30"));
    let below_ws = Worksheet { tables: vec![Table::new(0, 0, 3, 1, true)], autofilter: None };
    let below = SortGrid {
        cells,
        total_rows: 100,
        total_cols: 26,
        selection: Some(Range { start_row: 4, start_col: 1, end_row: 4, end_col: 1 }),
    };
    let (req, _) = sort_range(&below, &below_ws, 1, true).ok_or("below-table sort missing")?;
    assert_eq!((req.start_row, req.start_col, req.end_row, req.end_col), (4, 1, 4, 2));
    assert_eq!(col_name(1), "B");
    Ok(())
}
