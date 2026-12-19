fn invoice_cells() -> Cells {
    let mut cells = HashMap::new();
    let mut put = |r: i32, c: i32, cell: Cell| {
        cells.insert(key(r, c), cell);
    };
    put(0, 0, Cell::val("Invoice"));
    put(0, 1, Cell::val("Amount"));
    put(0, 2, Cell::val("VAT"));
    put(1, 0, Cell::val("A"));
    put(1, 1, Cell::val("200"));
    put(1, 2, Cell { value: Some("40".into()), formula: Some("=B2*0.2".into()), ..Cell::default() });
    put(2, 0, Cell::val("B"));
    put(2, 1, Cell::val("100"));
    put(2, 2, Cell { value: Some("20".into()), formula: Some("=B3*0.2".into()), ..Cell::default() });
    put(3, 0, Cell::val("C"));
    put(3, 1, Cell::val("300"));
    put(3, 2, Cell { value: Some("60".into()), formula: Some("=B4*0.2".into()), ..Cell::default() });
    put(8, 5, Cell::val("KEEP"));
    drop(put);
    cells
}

fn invoice_worksheet() -> Worksheet {
    Worksheet {
        tables: vec![Table::new(0, 0, 3, 2, true)],
        autofilter: Some("A1:C4".into()),
    }
}

fn install_invoice_grid(cells: Cells, selection: Range) -> SortGrid {
    SortGrid {
        cells,
        total_rows: 100,
        total_cols: 26,
        selection: Some(selection),
    }
}

fn invoice_row(cells: &Cells, row: i32) -> (String, i32, i32, String) {
    let first = cells.get(&key(row, 0)).map(Cell::text).unwrap_or_default();
    let amount = cells.get(&key(row, 1)).and_then(|c| c.value.clone()).unwrap_or_default().parse::<f64>().unwrap_or(0.0) as i32;
    let vat_cell = cells.get(&key(row, 2));
    let vat = vat_cell.and_then(|c| c.value.clone()).unwrap_or_default().parse::<f64>().unwrap_or(0.0) as i32;
    let formula = vat_cell.and_then(|c| c.formula.clone()).unwrap_or_default();
    (first, amount, vat, formula)
}

fn mixed_cells() -> Cells {
    let mut cells = HashMap::new();
    let mut put = |r: i32, c: i32, cell: Cell| {
        cells.insert(key(r, c), cell);
    };
    let num = |s: &str, n: f64| Cell::typed(s, "number", json!(n));
    let txt = |s: &str| Cell::typed(s, "text", json!(s));
    put(0, 0, Cell::val("Item"));
    put(0, 1, Cell::val("Value"));
    put(1, 0, Cell::val("n10")); put(1, 1, num("10", 10.0));
    put(2, 0, Cell::val("t2b")); put(2, 1, txt("2"));
    put(3, 0, Cell::val("n2")); put(3, 1, num("2", 2.0));
    put(4, 0, Cell::val("t10")); put(4, 1, txt("10"));
    put(5, 0, Cell::val("t007")); put(5, 1, txt("007"));
    put(6, 0, Cell::val("apple")); put(6, 1, txt("apple"));
    put(7, 0, Cell::val("ca")); put(7, 1, num("1", 1.0));
    put(8, 0, Cell::val("t2a")); put(8, 1, txt("2"));
    put(9, 0, Cell::val("banana")); put(9, 1, txt("banana"));
    put(11, 0, Cell::val("n10b")); put(11, 1, num("10", 10.0));
    put(12, 0, Cell::val("t010")); put(12, 1, txt("010"));
    put(13, 0, Cell::val("n2b")); put(13, 1, num("2", 2.0));
    drop(put);
    drop(num);
    drop(txt);
    cells
}

fn mixed_worksheet() -> Worksheet {
    Worksheet { tables: vec![Table::new(0, 0, 13, 1, true)], autofilter: None }
}

fn mixed_labels(cells: &Cells) -> Vec<String> {
    (1..=13)
        .map(|row| cells.get(&key(row, 0)).map(Cell::text).unwrap_or_default())
        .collect()
}

fn apply_and_sort(cells: &Cells, ws: &Worksheet, selection: Range, sort_col: i32, ascending: bool) -> (SortRequest, Cells) {
    let grid = SortGrid {
        cells: cells.clone(),
        total_rows: 100,
        total_cols: 26,
        selection: Some(selection),
    };
    let request = match sort_range(&grid, ws, sort_col, ascending) {
        Some((request, _)) => request,
        None => SortRequest {
            url: "/api/sheet/sort",
            start_row: 0,
            start_col: 0,
            end_row: 0,
            end_col: 0,
            sort_col: 0,
            ascending,
        },
    };
    let out = apply_sort_to_cells(cells, &request);
    (request, out)
}

