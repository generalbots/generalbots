#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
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

fn parse_a1_range(text: &str) -> Option<Range> {
    let re = Regex::new(r"^\$?([A-Za-z]{1,3})\$?(\d+)(?::\$?([A-Za-z]{1,3})\$?(\d+))?$").ok()?;
    let trimmed = text.trim();
    let caps = re.captures(trimmed)?;
    let start_col = col_idx(&caps[1]);
    let start_row: i32 = caps[2].parse().ok()?;
    let start_row = start_row - 1;
    let end_col = caps.get(3).map(|m| col_idx(m.as_str())).unwrap_or(start_col);
    let end_row = match caps.get(4) {
        Some(m) => m.as_str().parse::<i32>().ok()? - 1,
        None => start_row,
    };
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

#[derive(Clone, Debug)]
struct Table {
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    has_header_row: bool,
    has_totals_row: bool,
}

impl Table {
    fn new(sr: i32, sc: i32, er: i32, ec: i32, header: bool) -> Self {
        Self {
            start_row: sr,
            start_col: sc,
            end_row: er,
            end_col: ec,
            has_header_row: header,
            has_totals_row: false,
        }
    }
}

#[derive(Clone, Debug)]
struct Worksheet {
    tables: Vec<Table>,
    autofilter: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct SortGrid {
    cells: Cells,
    total_rows: i32,
    total_cols: i32,
    selection: Option<Range>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SortScope {
    range: Range,
    source: &'static str,
    selection: Option<Range>,
    expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SortRequest {
    url: &'static str,
    start_row: i32,
    start_col: i32,
    end_row: i32,
    end_col: i32,
    sort_col: i32,
    ascending: bool,
}

fn contains(range: Option<Range>, row: i32, col: i32) -> bool {
    range
        .map(|r| row >= r.start_row && row <= r.end_row && col >= r.start_col && col <= r.end_col)
        .unwrap_or(false)
}

fn has_data(cell: Option<&Cell>) -> bool {
    let Some(c) = cell else { return false };
    if c.formula.as_deref().map(|f| !f.is_empty()).unwrap_or(false) {
        return true;
    }
    c.value.as_deref().map(|v| !v.is_empty()).unwrap_or(false)
}

fn cell_text(g: &SortGrid, row: i32, col: i32) -> String {
    match g.cells.get(&key(row, col)) {
        None => String::new(),
        Some(c) => c
            .value
            .clone()
            .or_else(|| c.formula.clone())
            .unwrap_or_default(),
    }
}

fn is_numeric(text: &str) -> bool {
    !text.is_empty() && text.parse::<f64>().map(|n| !n.is_nan()).unwrap_or(false)
}

fn trim_totals_row(range: Option<Range>, g: &SortGrid) -> Option<Range> {
    let mut r = range?;
    if r.end_row <= r.start_row {
        return Some(r);
    }
    let re = Regex::new(r"(?i)^(total|totals|subtotal)\b").ok()?;
    let label = cell_text(g, r.end_row, r.start_col);
    if re.is_match(&label) {
        r.end_row -= 1;
    }
    if r.end_row >= r.start_row { Some(r) } else { None }
}

fn table_body(table: &Table) -> Option<Range> {
    let mut first = table.start_row.min(table.end_row);
    let mut last = table.start_row.max(table.end_row);
    if table.has_header_row {
        first += 1;
    }
    if table.has_totals_row {
        last -= 1;
    }
    if first > last {
        return None;
    }
    Some(Range {
        start_row: first,
        start_col: table.start_col.min(table.end_col),
        end_row: last,
        end_col: table.start_col.max(table.end_col),
    })
}

fn table_for_cell(g: &SortGrid, ws: &Worksheet, row: i32, col: i32) -> Option<Range> {
    let mut found: Option<Range> = None;
    let mut area = i64::MAX;
    for table in &ws.tables {
        let area_range = Range {
            start_row: table.start_row.min(table.end_row),
            start_col: table.start_col.min(table.end_col),
            end_row: table.start_row.max(table.end_row),
            end_col: table.start_col.max(table.end_col),
        };
        if !contains(Some(area_range), row, col) {
            continue;
        }
        let Some(body) = trim_totals_row(table_body(table), g) else { continue };
        let size = (body.end_row - body.start_row + 1) as i64 * (body.end_col - body.start_col + 1) as i64;
        if size < area {
            area = size;
            found = Some(body);
        }
    }
    found
}

fn filter_body_for_cell(g: &SortGrid, ws: &Worksheet, row: i32, col: i32) -> Option<Range> {
    let filter = parse_a1_range(ws.autofilter.as_deref().unwrap_or(""))?;
    if !contains(Some(filter), row, col) {
        return None;
    }
    let body = trim_totals_row(
        Some(Range {
            start_row: filter.start_row + 1,
            start_col: filter.start_col,
            end_row: filter.end_row,
            end_col: filter.end_col,
        }),
        g,
    )?;
    if body.start_row > body.end_row { None } else { Some(body) }
}

fn row_has_data(g: &SortGrid, row: i32, start_col: i32, end_col: i32) -> bool {
    (start_col..=end_col).any(|col| has_data(g.cells.get(&key(row, col))))
}

fn blocked_ranges(ws: &Worksheet) -> Vec<Range> {
    let mut ranges = Vec::new();
    if let Some(filter) = parse_a1_range(ws.autofilter.as_deref().unwrap_or("")) {
        ranges.push(filter);
    }
    for table in &ws.tables {
        ranges.push(Range {
            start_row: table.start_row.min(table.end_row),
            start_col: table.start_col.min(table.end_col),
            end_row: table.start_row.max(table.end_row),
            end_col: table.start_col.max(table.end_col),
        });
    }
    ranges
}

fn in_blocked(ranges: &[Range], row: i32, col: i32) -> bool {
    ranges.iter().any(|r| contains(Some(*r), row, col))
}

fn looks_like_header(g: &SortGrid, row: i32, col: i32) -> bool {
    let top = cell_text(g, row, col);
    let next = cell_text(g, row + 1, col);
    if top.is_empty() || next.is_empty() {
        return false;
    }
    !is_numeric(&top) && is_numeric(&next)
}

fn contiguous_block(g: &SortGrid, ws: &Worksheet, row: i32, col: i32) -> Option<Range> {
    if !has_data(g.cells.get(&key(row, col))) {
        return None;
    }
    let blocked = blocked_ranges(ws);
    let mut start_col = col;
    let mut end_col = col;
    while start_col > 0
        && has_data(g.cells.get(&key(row, start_col - 1)))
        && !in_blocked(&blocked, row, start_col - 1)
    {
        start_col -= 1;
    }
    while end_col + 1 < g.total_cols
        && has_data(g.cells.get(&key(row, end_col + 1)))
        && !in_blocked(&blocked, row, end_col + 1)
    {
        end_col += 1;
    }
    let mut start_row = row;
    let mut end_row = row;
    while start_row > 0
        && row_has_data(g, start_row - 1, start_col, end_col)
        && !in_blocked(&blocked, start_row - 1, col)
    {
        start_row -= 1;
    }
    while end_row + 1 < g.total_rows
        && row_has_data(g, end_row + 1, start_col, end_col)
        && !in_blocked(&blocked, end_row + 1, col)
    {
        end_row += 1;
    }
    if end_row > start_row && looks_like_header(g, start_row, col) {
        start_row += 1;
    }
    let last_first = cell_text(g, end_row, start_col);
    let total_re = Regex::new(r"(?i)^(total|totals|subtotal)\b").ok()?;
    if end_row > row && total_re.is_match(&last_first) {
        end_row -= 1;
    }
    if start_row > end_row {
        return None;
    }
    Some(Range { start_row, start_col, end_row, end_col })
}

fn first_data_row(g: &SortGrid, col: i32) -> Option<i32> {
    let mut found: Option<i32> = None;
    for (k, cell) in &g.cells {
        if !has_data(Some(cell)) {
            continue;
        }
        let parts: Vec<&str> = k.split(',').collect();
        if parts.len() != 2 || parts[1].parse::<i32>().ok() != Some(col) {
            continue;
        }
        if let Ok(row) = parts[0].parse::<i32>() {
            found = Some(found.map(|f| f.min(row)).unwrap_or(row));
        }
    }
    found
}

fn same_range(a: Range, b: Range) -> bool {
    a == b
}

fn selection_anchor_row(g: &SortGrid, ws: &Worksheet, sel: Option<Range>, sort_col: i32) -> Option<i32> {
    let selection = sel?;
    if sort_col < selection.start_col || sort_col > selection.end_col {
        return None;
    }
    let confined = selection.start_col == sort_col && selection.end_col == sort_col;
    let row = selection.start_row;
    if confined {
        return Some(row);
    }
    if table_for_cell(g, ws, row, sort_col).is_some()
        || filter_body_for_cell(g, ws, row, sort_col).is_some()
    {
        Some(row)
    } else {
        None
    }
}

fn resolve_sort_range(g: &SortGrid, ws: &Worksheet, sort_col: i32) -> Option<SortScope> {
    let selection_range = g.selection;
    let from_selection = selection_anchor_row(g, ws, selection_range, sort_col);
    let anchor_row = from_selection.or_else(|| first_data_row(g, sort_col))?;

    let mut source = "table";
    let mut range = table_for_cell(g, ws, anchor_row, sort_col);
    if range.is_none() {
        range = filter_body_for_cell(g, ws, anchor_row, sort_col);
        source = "filter";
    }
    if let Some(range) = range {
        return Some(SortScope {
            range,
            source,
            selection: selection_range,
            expanded: selection_range.map(|s| !same_range(s, range)).unwrap_or(false),
        });
    }

    let block = contiguous_block(g, ws, anchor_row, sort_col)?;
    let selection_spans_rows = selection_range
        .map(|s| s.end_row > s.start_row)
        .unwrap_or(false);
    let range = if let Some(sel) = selection_range {
        if selection_spans_rows && sel.start_row <= block.end_row && sel.end_row >= block.start_row {
            let start_row = block.start_row.max(sel.start_row);
            let end_row = block.end_row.min(sel.end_row);
            if start_row <= end_row {
                Range {
                    start_row,
                    start_col: block.start_col,
                    end_row,
                    end_col: block.end_col,
                }
            } else {
                block
            }
        } else if !selection_spans_rows && sel.end_col > sel.start_col {
            block
        } else if sel.end_row > sel.start_row || sel.end_col > sel.start_col {
            sel
        } else {
            block
        }
    } else {
        block
    };
    Some(SortScope {
        range,
        source: "records",
        selection: selection_range,
        expanded: selection_range.map(|s| !same_range(s, range)).unwrap_or(false),
    })
}

fn partial_selection(scope: &SortScope, col: i32) -> Option<Range> {
    let sel = scope.selection?;
    let range = scope.range;
    if !scope.expanded || same_range(sel, range) {
        return None;
    }
    if col < sel.start_col || col > sel.end_col {
        return None;
    }
    if sel.start_row < range.start_row || sel.end_row > range.end_row {
        return None;
    }
    if sel.start_col < range.start_col || sel.end_col > range.end_col {
        return None;
    }
    if sel.start_row == sel.end_row && sel.start_col == sel.end_col {
        return None;
    }
    Some(sel)
}

fn sort_range(g: &SortGrid, ws: &Worksheet, sort_col: i32, ascending: bool) -> Option<(SortRequest, SortScope)> {
    let scope = resolve_sort_range(g, ws, sort_col)?;
    let range = scope.range;
    if sort_col < range.start_col || sort_col > range.end_col {
        return None;
    }
    let request = SortRequest {
        url: "/api/sheet/sort",
        start_row: range.start_row,
        start_col: range.start_col,
        end_row: range.end_row,
        end_col: range.end_col,
        sort_col,
        ascending,
    };
    Some((request, scope))
}

