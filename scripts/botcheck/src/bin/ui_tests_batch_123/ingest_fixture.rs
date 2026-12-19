#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub value: String,
    pub confidence: f64,
    pub page: i32,
    pub region: (i32, i32, i32, i32),
    pub unreadable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub index: usize,
    pub header: String,
    pub sample: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Structure {
    pub kind: String,
    pub row: usize,
    pub page: i32,
    pub col: usize,
    pub col_span: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parse {
    pub name: String,
    pub kind: String,
    pub pages: i32,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    pub structures: Vec<Structure>,
}

pub fn cell(
    value: &str,
    confidence: f64,
    page: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Cell {
    Cell {
        value: value.to_string(),
        confidence,
        page,
        region: (x, y, w, h),
        unreadable: false,
    }
}

pub fn flagged_cell(
    value: &str,
    confidence: f64,
    page: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Cell {
    Cell {
        value: value.to_string(),
        confidence,
        page,
        region: (x, y, w, h),
        unreadable: true,
    }
}

fn header_row(page: i32, names: &[&str]) -> Vec<Cell> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            cell(name, 0.99, page, 40 + index as i32 * 110, 60, 100, 18)
        })
        .collect()
}

fn columns(headers: &[&str], targets: &[&str], rows: &[Vec<Cell>]) -> Vec<Column> {
    headers
        .iter()
        .enumerate()
        .map(|(index, header)| Column {
            index,
            header: header.to_string(),
            sample: match rows.get(1).and_then(|row| row.get(index)) {
                Some(item) => item.value.clone(),
                None => String::new(),
            },
            target: match targets.get(index) {
                Some(target) => (*target).to_string(),
                None => "text".to_string(),
            },
        })
        .collect()
}

fn statement_parse(name: &str) -> Parse {
    let headers = ["Date", "Description", "Debit", "Credit", "Balance"];
    let rows = vec![
        header_row(1, &headers),
        vec![
            cell("01/03/2026", 0.98, 1, 40, 90, 100, 18),
            cell("Opening balance", 0.97, 1, 150, 90, 260, 18),
            cell("", 0.96, 1, 410, 90, 90, 18),
            cell("", 0.96, 1, 500, 90, 90, 18),
            cell("1000.00", 0.98, 1, 590, 90, 100, 18),
        ],
        vec![
            cell("03/03/2026", 0.96, 1, 40, 110, 100, 18),
            cell("Office supplies", 0.93, 1, 150, 110, 260, 18),
            cell("120.50", 0.62, 1, 410, 110, 90, 18),
            cell("", 0.95, 1, 500, 110, 90, 18),
            cell("", 0.95, 1, 590, 110, 100, 18),
        ],
        vec![
            cell("05/03/2026", 0.97, 1, 40, 130, 100, 18),
            cell("Client payment", 0.94, 1, 150, 130, 260, 18),
            cell("", 0.96, 1, 410, 130, 90, 18),
            cell("500.00", 0.97, 1, 500, 130, 90, 18),
            cell("", 0.96, 1, 590, 130, 100, 18),
        ],
        vec![
            cell("07/03/2026", 0.91, 2, 40, 80, 100, 18),
            cell("Unreadable charge", 0.88, 2, 150, 80, 260, 18),
            flagged_cell("", 0.30, 2, 410, 80, 90, 18),
            cell("", 0.95, 2, 500, 80, 90, 18),
            cell("", 0.95, 2, 590, 80, 100, 18),
        ],
        vec![
            cell("09/03/2026", 0.95, 2, 40, 100, 100, 18),
            cell("Subscription", 0.92, 2, 150, 100, 260, 18),
            cell("45.00", 0.94, 2, 410, 100, 90, 18),
            cell("", 0.96, 2, 500, 100, 90, 18),
            cell("", 0.96, 2, 590, 100, 100, 18),
        ],
        vec![
            cell("SUBTOTAL", 0.92, 2, 40, 130, 100, 18),
            cell("", 0.90, 2, 150, 130, 260, 18),
            cell("165.50", 0.91, 2, 410, 130, 90, 18),
            cell("500.00", 0.91, 2, 500, 130, 90, 18),
            cell("", 0.90, 2, 590, 130, 100, 18),
        ],
        header_row(3, &headers),
        vec![
            cell("11/03/2026", 0.94, 3, 40, 90, 100, 18),
            cell("Final fee", 0.90, 3, 150, 90, 260, 18),
            cell("12.00", 0.93, 3, 410, 90, 90, 18),
            cell("", 0.96, 3, 500, 90, 90, 18),
            cell("1300.00", 0.78, 3, 590, 90, 100, 18),
        ],
        vec![
            cell("12/03/2026", 0.96, 3, 40, 110, 100, 18),
            cell("Closing balance", 0.95, 3, 150, 110, 260, 18),
            cell("", 0.96, 3, 410, 110, 90, 18),
            cell("", 0.96, 3, 500, 110, 90, 18),
            cell("1322.50", 0.97, 3, 590, 110, 100, 18),
        ],
    ];
    let targets = ["date", "text", "currency", "currency", "currency"];
    let columns = columns(&headers, &targets, &rows);
    Parse {
        name: name.to_string(),
        kind: "bank".to_string(),
        pages: 3,
        columns,
        rows,
        structures: vec![
            Structure {
                kind: "subtotal".to_string(),
                row: 6,
                page: 2,
                col: 0,
                col_span: 1,
            },
            Structure {
                kind: "merged".to_string(),
                row: 6,
                page: 2,
                col: 1,
                col_span: 2,
            },
            Structure {
                kind: "repeated-header".to_string(),
                row: 7,
                page: 3,
                col: 0,
                col_span: 5,
            },
        ],
    }
}

fn invoice_parse(name: &str) -> Parse {
    let headers = ["Item", "Qty", "Unit price", "Amount"];
    let rows = vec![
        header_row(1, &headers),
        vec![
            cell("Paper A4", 0.96, 1, 40, 90, 200, 18),
            cell("2", 0.94, 1, 240, 90, 60, 18),
            cell("12.00", 0.95, 1, 300, 90, 90, 18),
            cell("24.00", 0.55, 1, 390, 90, 90, 18),
        ],
        vec![
            cell("Toner", 0.93, 1, 40, 110, 200, 18),
            cell("1", 0.95, 1, 240, 110, 60, 18),
            cell("60.00", 0.94, 1, 300, 110, 90, 18),
            flagged_cell("", 0.20, 1, 390, 110, 90, 18),
        ],
    ];
    let targets = ["text", "number", "currency", "currency"];
    let columns = columns(&headers, &targets, &rows);
    Parse {
        name: name.to_string(),
        kind: "invoice".to_string(),
        pages: 1,
        columns,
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
