
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
}

impl Range {
    fn normalized(r1: i32, c1: i32, r2: i32, c2: i32) -> Self {
        Self {
            start_row: r1.min(r2),
            start_col: c1.min(c2),
            end_row: r1.max(r2),
            end_col: c1.max(c2),
        }
    }
}

#[derive(Clone, Debug)]
struct Table {
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    has_header_row: bool,
}

impl Table {
    fn body(&self) -> Option<Range> {
        let mut first = self.start_row.min(self.end_row);
        let last = self.start_row.max(self.end_row);
        if self.has_header_row {
            first += 1;
        }
        if first > last {
            return None;
        }
        Some(Range {
            start_row: first,
            start_col: self.start_col.min(self.end_col),
            end_row: last,
            end_col: self.start_col.max(self.end_col),
        })
    }
}

#[derive(Clone, Debug)]
struct Worksheet {
    tables: Vec<Table>,
    autofilter: Option<String>,
}

impl Default for Worksheet {
    fn default() -> Self {
        Self {
            tables: vec![Table {
                start_row: 0,
                start_col: 0,
                end_row: 3,
                end_col: 2,
                has_header_row: true,
            }],
            autofilter: Some("A1:C4".to_string()),
        }
    }
}

struct UiGrid {
    header_row: NodeId,
    body_inner: NodeId,
    cells: HashMap<String, String>,
}

struct Scope {
    range: Range,
    selection: Option<Range>,
    expanded: bool,
}

struct SheetSortUi {
    dom: Dom,
    grid: Option<UiGrid>,
    worksheet: Worksheet,
    selection: Option<Range>,
    menu: Option<NodeId>,
    timers: Vec<bool>,
    delegated: bool,
}

fn col_name(mut idx: i32) -> String {
    let mut n = idx + 1;
    let mut out = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        out.insert(0, char::from_u32(65 + r as u32).unwrap_or('A'));
        n = (n - 1) / 26;
    }
    out
}

fn col_idx(name: &str) -> i32 {
    let mut n = 0i32;
    for ch in name.to_uppercase().chars() {
        n = n * 26 + (ch as i32 - 64);
    }
    n - 1
}

fn invoice_cells() -> HashMap<String, String> {
    let mut cells = HashMap::new();
    for (r, c, v) in [
        (0, 0, "Invoice"), (0, 1, "Amount"), (0, 2, "VAT"),
        (1, 0, "A"), (1, 1, "200"), (1, 2, "40"),
        (2, 0, "B"), (2, 1, "100"), (2, 2, "20"),
        (3, 0, "C"), (3, 1, "300"), (3, 2, "60"),
        (8, 5, "KEEP"),
    ] {
        cells.insert(format!("{r},{c}"), v.to_string());
    }
    cells
}

fn parse_a1_range(text: &str) -> Option<Range> {
    let re = Regex::new(r"^([A-Za-z]+)(\d+)(?::([A-Za-z]+)(\d+))?$").ok()?;
    let caps = re.captures(text.trim())?;
    let start_col = col_idx(&caps[1]);
    let start_row: i32 = caps[2].parse::<i32>().ok()? - 1;
    let end_col = caps.get(3).map(|m| col_idx(m.as_str())).unwrap_or(start_col);
    let end_row = caps
        .get(4)
        .map(|m| m.as_str().parse::<i32>().unwrap_or(1) - 1)
        .unwrap_or(start_row);
    Some(Range::normalized(start_row, start_col, end_row, end_col))
}

fn contains(range: Range, row: i32, col: i32) -> bool {
    row >= range.start_row && row <= range.end_row && col >= range.start_col && col <= range.end_col
}

fn range_label(range: Range) -> String {
    format!(
        "{}{}:{}{}",
        col_name(range.start_col),
        range.start_row + 1,
        col_name(range.end_col),
        range.end_row + 1
    )
}

