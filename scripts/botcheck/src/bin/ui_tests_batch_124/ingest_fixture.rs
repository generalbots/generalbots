use super::ingest_model::{Cell, Column, Parse, Region, Structure};

fn area(x: i32, y: i32, w: i32, h: i32) -> Region {
    Region { x, y, w, h }
}

fn cell(
    value: &str, confidence: f64, page: u32, x: i32, y: i32, w: i32, h: i32, unreadable: bool,
) -> Cell {
    Cell {
        value: value.to_string(),
        confidence,
        page,
        region: area(x, y, w, h),
        unreadable,
    }
}

fn plain(
    value: &str, confidence: f64, page: u32, x: i32, y: i32, w: i32, h: i32,
) -> Cell {
    cell(value, confidence, page, x, y, w, h, false)
}

fn header_row(page: u32, names: &[&str]) -> Vec<Cell> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            plain(name, 0.99, page, 40 + (index as i32) * 110, 60, 100, 18)
        })
        .collect()
}

fn columns_from(headers: &[&str], rows: &[Vec<Cell>], targets: &[&str]) -> Vec<Column> {
    headers
        .iter()
        .enumerate()
        .map(|(index, header)| Column {
            index,
            header: (*header).to_string(),
            sample: match rows.get(1).and_then(|row| row.get(index)) {
                Some(item) => item.value.clone(),
                None => String::new(),
            },
            target: targets[index].to_string(),
        })
        .collect()
}

fn statement_parse(name: &str) -> Parse {
    let headers = ["Date", "Description", "Debit", "Credit", "Balance"];
    let rows = vec![
        header_row(1, &headers),
        vec![
            plain("01/03/2026", 0.98, 1, 40, 90, 100, 18),
            plain("Opening balance", 0.97, 1, 150, 90, 260, 18),
            plain("", 0.96, 1, 410, 90, 90, 18),
            plain("", 0.96, 1, 500, 90, 90, 18),
            plain("1000.00", 0.98, 1, 590, 90, 100, 18),
        ],
        vec![
            plain("03/03/2026", 0.96, 1, 40, 110, 100, 18),
            plain("Office supplies", 0.93, 1, 150, 110, 260, 18),
            plain("120.50", 0.62, 1, 410, 110, 90, 18),
            plain("", 0.95, 1, 500, 110, 90, 18),
            plain("", 0.95, 1, 590, 110, 100, 18),
        ],
        vec![
            plain("05/03/2026", 0.97, 1, 40, 130, 100, 18),
            plain("Client payment", 0.94, 1, 150, 130, 260, 18),
            plain("", 0.96, 1, 410, 130, 90, 18),
            plain("500.00", 0.97, 1, 500, 130, 90, 18),
            plain("", 0.96, 1, 590, 130, 100, 18),
        ],
        vec![
            plain("07/03/2026", 0.91, 2, 40, 80, 100, 18),
            plain("Unreadable charge", 0.88, 2, 150, 80, 260, 18),
            cell("", 0.30, 2, 410, 80, 90, 18, true),
            plain("", 0.95, 2, 500, 80, 90, 18),
            plain("", 0.95, 2, 590, 80, 100, 18),
        ],
        vec![
            plain("09/03/2026", 0.95, 2, 40, 100, 100, 18),
            plain("Subscription", 0.92, 2, 150, 100, 260, 18),
            plain("45.00", 0.94, 2, 410, 100, 90, 18),
            plain("", 0.96, 2, 500, 100, 90, 18),
            plain("", 0.96, 2, 590, 100, 100, 18),
        ],
        vec![
            plain("SUBTOTAL", 0.92, 2, 40, 130, 100, 18),
            plain("", 0.90, 2, 150, 130, 260, 18),
            plain("165.50", 0.91, 2, 410, 130, 90, 18),
            plain("500.00", 0.91, 2, 500, 130, 90, 18),
            plain("", 0.90, 2, 590, 130, 100, 18),
        ],
        header_row(3, &headers),
        vec![
            plain("11/03/2026", 0.94, 3, 40, 90, 100, 18),
            plain("Final fee", 0.90, 3, 150, 90, 260, 18),
            plain("12.00", 0.93, 3, 410, 90, 90, 18),
            plain("", 0.96, 3, 500, 90, 90, 18),
            plain("1300.00", 0.78, 3, 590, 90, 100, 18),
        ],
        vec![
            plain("12/03/2026", 0.96, 3, 40, 110, 100, 18),
            plain("Closing balance", 0.95, 3, 150, 110, 260, 18),
            plain("", 0.96, 3, 410, 110, 90, 18),
            plain("", 0.96, 3, 500, 110, 90, 18),
            plain("1322.50", 0.97, 3, 590, 110, 100, 18),
        ],
    ];
    Parse {
        name: name.to_string(),
        kind: "bank".to_string(),
        pages: 3,
        columns: columns_from(
            &headers,
            &rows,
            &["date", "text", "currency", "currency", "currency"],
        ),
        rows,
        structures: vec![
            Structure { kind: "subtotal", row: 6, page: 2, col: 0, col_span: 1 },
            Structure { kind: "merged", row: 6, page: 2, col: 1, col_span: 2 },
            Structure { kind: "repeated-header", row: 7, page: 3, col: 0, col_span: 5 },
        ],
    }
}

fn invoice_parse(name: &str) -> Parse {
    let headers = ["Item", "Qty", "Unit price", "Amount"];
    let rows = vec![
        header_row(1, &headers),
        vec![
            plain("Paper A4", 0.96, 1, 40, 90, 200, 18),
            plain("2", 0.94, 1, 240, 90, 60, 18),
            plain("12.00", 0.95, 1, 300, 90, 90, 18),
            plain("24.00", 0.55, 1, 390, 90, 90, 18),
        ],
        vec![
            plain("Toner", 0.93, 1, 40, 110, 200, 18),
            plain("1", 0.95, 1, 240, 110, 60, 18),
            plain("60.00", 0.94, 1, 300, 110, 90, 18),
            cell("", 0.20, 1, 390, 110, 90, 18, true),
        ],
    ];
    Parse {
        name: name.to_string(),
        kind: "invoice".to_string(),
        pages: 1,
        columns: columns_from(&headers, &rows, &["text", "number", "currency", "currency"]),
        rows,
        structures: Vec::new(),
    }
}

pub fn simulate_parse(name: &str) -> Parse {
    if name.to_lowercase().contains("invoice") {
        invoice_parse(name)
    } else {
        statement_parse(name)
    }
}
