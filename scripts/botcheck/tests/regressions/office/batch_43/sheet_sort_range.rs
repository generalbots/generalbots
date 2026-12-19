use super::sheet_sort_types::*;
use regex::Regex;

fn has_data(cell: Option<&Cell>) -> bool {
    let Some(cell) = cell else {
        return false;
    };
    if cell.formula.as_deref().map(|value| !value.is_empty()).unwrap_or(false) {
        return true;
    }
    match &cell.value {
        Some(CellValue::Text(value)) => !value.is_empty(),
        Some(CellValue::Number(_)) => true,
        None => false,
    }
}

pub fn cell_text(grid: &Grid, row: i32, col: i32) -> String {
    let Some(cell) = grid.cells.get(&(row, col)) else {
        return String::new();
    };
    if let Some(value) = &cell.value {
        return value.text();
    }
    cell.formula.clone().unwrap_or_default()
}

fn is_numeric(text: &str) -> bool {
    !text.is_empty() && text.trim().parse::<f64>().is_ok()
}

fn contains(range: Option<Range>, row: i32, col: i32) -> bool {
    range
        .map(|range| {
            row >= range.start_row
                && row <= range.end_row
                && col >= range.start_col
                && col <= range.end_col
        })
        .unwrap_or(false)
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

fn trim_totals_row(grid: &Grid, mut range: Range) -> Option<Range> {
    if range.end_row <= range.start_row {
        return Some(range);
    }
    let label = cell_text(grid, range.end_row, range.start_col);
    if Regex::new(r"(?i)^(total|totals|subtotal)\b")
        .map(|re| re.is_match(&label))
        .unwrap_or(false)
    {
        range.end_row -= 1;
    }
    if range.end_row >= range.start_row {
        Some(range)
    } else {
        None
    }
}

fn table_for_cell(grid: &Grid, row: i32, col: i32) -> Option<Range> {
    let mut found: Option<Range> = None;
    let mut area = i64::MAX;
    for table in &grid.tables {
        let bounds = Range {
            start_row: table.start_row,
            start_col: table.start_col,
            end_row: table.end_row,
            end_col: table.end_col,
        };
        if !contains(Some(bounds), row, col) {
            continue;
        }
        let Some(body) = table_body(table).and_then(|range| trim_totals_row(grid, range)) else {
            continue;
        };
        let size = i64::from(body.end_row - body.start_row + 1)
            * i64::from(body.end_col - body.start_col + 1);
        if size < area {
            area = size;
            found = Some(body);
        }
    }
    found
}

fn filter_body_for_cell(grid: &Grid, row: i32, col: i32) -> Option<Range> {
    let filter = parse_a1_range(grid.autofilter.as_deref().unwrap_or(""))?;
    if !contains(Some(filter), row, col) {
        return None;
    }
    let body = Range {
        start_row: filter.start_row + 1,
        start_col: filter.start_col,
        end_row: filter.end_row,
        end_col: filter.end_col,
    };
    let body = trim_totals_row(grid, body)?;
    if body.start_row > body.end_row {
        return None;
    }
    Some(body)
}

fn row_has_data(grid: &Grid, row: i32, start_col: i32, end_col: i32) -> bool {
    (start_col..=end_col).any(|col| has_data(grid.cells.get(&(row, col))))
}

fn blocked_ranges(grid: &Grid) -> Vec<Range> {
    let mut ranges = Vec::new();
    if let Some(filter) = parse_a1_range(grid.autofilter.as_deref().unwrap_or("")) {
        ranges.push(filter);
    }
    for table in &grid.tables {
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
    ranges.iter().any(|range| contains(Some(*range), row, col))
}

fn looks_like_header(grid: &Grid, row: i32, col: i32) -> bool {
    let top = cell_text(grid, row, col);
    let next = cell_text(grid, row + 1, col);
    if top.is_empty() || next.is_empty() {
        return false;
    }
    !is_numeric(&top) && is_numeric(&next)
}

fn contiguous_block(grid: &Grid, row: i32, col: i32) -> Option<Range> {
    if !has_data(grid.cells.get(&(row, col))) {
        return None;
    }
    let blocked = blocked_ranges(grid);
    let mut start_col = col;
    let mut end_col = col;
    while start_col > 0
        && has_data(grid.cells.get(&(row, start_col - 1)))
        && !in_blocked(&blocked, row, start_col - 1)
    {
        start_col -= 1;
    }
    while end_col + 1 < grid.total_cols
        && has_data(grid.cells.get(&(row, end_col + 1)))
        && !in_blocked(&blocked, row, end_col + 1)
    {
        end_col += 1;
    }
    let mut start_row = row;
    let mut end_row = row;
    while start_row > 0
        && row_has_data(grid, start_row - 1, start_col, end_col)
        && !in_blocked(&blocked, start_row - 1, col)
    {
        start_row -= 1;
    }
    while end_row + 1 < grid.total_rows
        && row_has_data(grid, end_row + 1, start_col, end_col)
        && !in_blocked(&blocked, end_row + 1, col)
    {
        end_row += 1;
    }
    if end_row > start_row && looks_like_header(grid, start_row, col) {
        start_row += 1;
    }
    let last_first = cell_text(grid, end_row, start_col);
    if end_row > row
        && Regex::new(r"(?i)^(total|totals|subtotal)\b")
            .map(|re| re.is_match(&last_first))
            .unwrap_or(false)
    {
        end_row -= 1;
    }
    if start_row > end_row {
        return None;
    }
    Some(Range {
        start_row,
        start_col,
        end_row,
        end_col,
    })
}

fn first_data_row(grid: &Grid, col: i32) -> Option<i32> {
    let mut found: Option<i32> = None;
    for ((row, cell_col), cell) in &grid.cells {
        if *cell_col != col || !has_data(Some(cell)) {
            continue;
        }
        if found.map(|value| *row < value).unwrap_or(true) {
            found = Some(*row);
        }
    }
    found
}

pub fn normalized_selection(selection: Option<[i32; 4]>) -> Option<Range> {
    selection.map(|[r1, c1, r2, c2]| Range {
        start_row: r1.min(r2),
        start_col: c1.min(c2),
        end_row: r1.max(r2),
        end_col: c1.max(c2),
    })
}

fn selection_anchor_row(grid: &Grid, selection: Option<Range>, sort_col: i32) -> Option<i32> {
    let selection = selection?;
    if sort_col < selection.start_col || sort_col > selection.end_col {
        return None;
    }
    let confined = selection.start_col == sort_col && selection.end_col == sort_col;
    let row = selection.start_row;
    if confined {
        return Some(row);
    }
    if table_for_cell(grid, row, sort_col).is_some()
        || filter_body_for_cell(grid, row, sort_col).is_some()
    {
        Some(row)
    } else {
        None
    }
}

pub fn resolve_sort_range(grid: &Grid, sort_col: i32) -> Option<Resolved> {
    let selection_range = grid.selection;
    let from_selection = selection_anchor_row(grid, selection_range, sort_col);
    let anchor_row = from_selection.or_else(|| first_data_row(grid, sort_col))?;
    if let Some(range) = table_for_cell(grid, anchor_row, sort_col) {
        return Some(Resolved {
            range,
            source: "table",
            selection: selection_range,
            expanded: selection_range.map(|sel| sel != range).unwrap_or(false),
        });
    }
    if let Some(range) = filter_body_for_cell(grid, anchor_row, sort_col) {
        return Some(Resolved {
            range,
            source: "filter",
            selection: selection_range,
            expanded: selection_range.map(|sel| sel != range).unwrap_or(false),
        });
    }
    let block = contiguous_block(grid, anchor_row, sort_col)?;
    let range = if let Some(sel) = selection_range {
        let spans_rows = sel.end_row > sel.start_row;
        if spans_rows && sel.start_row <= block.end_row && sel.end_row >= block.start_row {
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
        } else if !spans_rows && sel.end_col > sel.start_col {
            block
        } else if sel.end_row > sel.start_row || sel.end_col > sel.start_col {
            sel
        } else {
            block
        }
    } else {
        block
    };
    Some(Resolved {
        range,
        source: "records",
        selection: selection_range,
        expanded: selection_range.map(|sel| sel != range).unwrap_or(false),
    })
}

pub fn partial_selection(resolved: &Resolved, col: i32) -> Option<Range> {
    let sel = resolved.selection?;
    let range = resolved.range;
    if !resolved.expanded || sel == range {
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

pub fn capture(
    grid: &mut Grid,
    selection: Option<[i32; 4]>,
    sort_col: i32,
    ascending: bool,
    options: SortOptions,
) -> Option<Call> {
    grid.selection = normalized_selection(selection);
    let resolved = resolve_sort_range(grid, sort_col)?;
    let mut range = resolved.range;
    if options.scope_selection && options.allow_partial {
        if let Some(selection) = resolved.selection {
            range = selection;
        }
    }
    if sort_col < range.start_col || sort_col > range.end_col {
        return None;
    }
    Some(Call {
        url: "/api/sheet/sort".into(),
        payload: Payload {
            sheet_id: "invoice-sheet".into(),
            worksheet_index: 0,
            start_row: range.start_row,
            start_col: range.start_col,
            end_row: range.end_row,
            end_col: range.end_col,
            sort_col,
            ascending,
        },
    })
}

