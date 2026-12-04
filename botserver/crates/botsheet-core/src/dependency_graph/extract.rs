//! Discovery of the cell references a formula reads.

use std::collections::HashSet;

use crate::formulas::parse_cell_ref;

use super::CellKey;

/// Largest row span expanded cell-by-cell when recording range dependencies.
const MAX_RANGE_ROWS: u32 = 1024;

/// Largest column span expanded cell-by-cell when recording range dependencies.
const MAX_RANGE_COLS: u32 = 256;

/// A reference to a cell on another worksheet: `(sheet name as written, row,
/// col)`. The workbook graph normalizes the name (sheet lookups are
/// case-insensitive); extraction keeps the formula's spelling.
pub type SheetCellRef = (String, CellKey);

pub fn extract_referenced_cells(formula: &str) -> HashSet<CellKey> {
    let mut out = HashSet::new();
    let bytes = formula.as_bytes();
    let mut i = 0;
    let n = bytes.len();

    while i < n {
        let c = bytes[i];
        let is_quote = c == b'"';
        if is_quote {
            i += 1;
            while i < n && bytes[i] != b'"' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'$' {
            let start = i;
            // `$` belongs to the token: `$A$1` is one absolute reference.
            while i < n
                && (bytes[i].is_ascii_alphabetic()
                    || bytes[i].is_ascii_digit()
                    || bytes[i] == b'_'
                    || bytes[i] == b'$')
            {
                i += 1;
            }
            if i < n && bytes[i] == b'(' {
                continue;
            }
            let token = &formula[start..i];
            let is_cross_sheet = start > 0 && bytes[start - 1] == b'!';
            let after = &formula[i..];
            let is_range = after.starts_with(':');
            if is_cross_sheet {
                // `Sheet2!A1` and `Sheet2!A1:B3` reference another worksheet;
                // the local dependency graph must not record the qualified
                // cells as dependencies of this sheet (#783, #784).
                if is_range {
                    while i < n
                        && (bytes[i].is_ascii_alphanumeric()
                            || bytes[i] == b':'
                            || bytes[i] == b'$')
                    {
                        i += 1;
                    }
                }
                continue;
            }
            if is_function_name(token) {
                continue;
            }
            let parsed = parse_cell_ref(token);
            if is_range {
                let range_end_relaxed = after.trim_start_matches(':');
                let end_first = range_end_relaxed
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '$')
                    .next()
                    .unwrap_or("");
                if let (Some(start), Some(end)) = (parsed, parse_cell_ref(end_first)) {
                    for cell in range_cells(start, end) {
                        out.insert(cell);
                    }
                }
            } else if let Some(cell) = parsed {
                out.insert(cell);
            }
        } else {
            i += 1;
        }
    }

    out
}

/// Cells covered by `start:end`, bounded so a whole-column reference cannot
/// allocate millions of graph nodes. Wide ranges keep only their endpoints.
fn range_cells(start: CellKey, end: CellKey) -> Vec<CellKey> {
    let (start_r, start_c) = start;
    let (end_r, end_c) = end;
    let lo_r = start_r.min(end_r);
    let hi_r = start_r.max(end_r);
    let lo_c = start_c.min(end_c);
    let hi_c = start_c.max(end_c);
    if hi_r - lo_r > MAX_RANGE_ROWS || hi_c - lo_c > MAX_RANGE_COLS {
        return vec![start, end];
    }
    let mut cells =
        Vec::with_capacity(((hi_r - lo_r + 1) as usize).saturating_mul((hi_c - lo_c + 1) as usize));
    for row in lo_r..=hi_r {
        for col in lo_c..=hi_c {
            cells.push((row, col));
        }
    }
    cells
}

/// Cross-worksheet references a formula reads (`Sheet2!A1`, `Data!A1:A3`).
///
/// The per-worksheet graph deliberately ignores these so the grid keeps its
/// cheap local topology (#783, #784); the workbook graph records them so an
/// edit on one worksheet can recalculate dependents on any other (#3203).
/// A name that matches no worksheet is still returned: the workbook graph
/// stores the edge and the evaluator keeps reporting `#REF!` for it.
pub fn extract_cross_sheet_cells(formula: &str) -> HashSet<SheetCellRef> {
    let mut out = HashSet::new();
    let bytes = formula.as_bytes();
    let mut i = 0;
    let n = bytes.len();

    while i < n {
        let c = bytes[i];
        if c == b'"' {
            i += 1;
            while i < n && bytes[i] != b'"' {
                i += 1;
            }
            i += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() && c != b'_' {
            i += 1;
            continue;
        }
        let name_start = i;
        while i < n && is_token_char(bytes[i]) {
            i += 1;
        }
        if i < n && bytes[i] == b'!' {
            let sheet = formula[name_start..i].to_string();
            i = collect_sheet_refs(formula, i + 1, &sheet, &mut out);
            continue;
        }
        // A token before `!` is the sheet qualifier; every other token is
        // either a local reference (handled by `extract_referenced_cells`)
        // or a function name.
    }

    out
}

/// Reads one cell or range reference that follows a `sheet!` qualifier and
/// records it in `out`. Returns the position after the reference.
fn collect_sheet_refs(
    formula: &str,
    mut i: usize,
    sheet: &str,
    out: &mut HashSet<SheetCellRef>,
) -> usize {
    let bytes = formula.as_bytes();
    let n = bytes.len();
    let (first, next) = read_cell_token(formula, i);
    i = next;
    let Some(start) = parse_cell_ref(first) else {
        return i;
    };
    let mut end = start;
    if i < n && bytes[i] == b':' {
        let (second, after) = read_cell_token(formula, i + 1);
        if let Some(parsed) = parse_cell_ref(second) {
            end = parsed;
            i = after;
        }
    }
    for (row, col) in range_cells(start, end) {
        out.insert((sheet.to_string(), (row, col)));
    }
    i
}

/// Reads the next `A1`/`$A$1` token (alphanumerics and `$`) from `start`.
fn read_cell_token(formula: &str, start: usize) -> (&str, usize) {
    let bytes = formula.as_bytes();
    let n = bytes.len();
    let mut i = start;
    while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$') {
        i += 1;
    }
    (&formula[start..i], i)
}

fn is_token_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn is_function_name(token: &str) -> bool {
    matches!(
        token.to_ascii_uppercase().as_str(),
        "SUM"
            | "AVERAGE"
            | "MIN"
            | "MAX"
            | "COUNT"
            | "COUNTA"
            | "COUNTBLANK"
            | "IF"
            | "AND"
            | "OR"
            | "NOT"
            | "VLOOKUP"
            | "HLOOKUP"
            | "LOOKUP"
            | "MATCH"
            | "INDEX"
            | "IFERROR"
            | "IFNA"
            | "ABS"
            | "ROUND"
            | "ROUNDUP"
            | "ROUNDDOWN"
            | "SQRT"
            | "POWER"
            | "MOD"
            | "INT"
            | "CEILING"
            | "FLOOR"
            | "CONCATENATE"
            | "CONCAT"
            | "LEFT"
            | "RIGHT"
            | "MID"
            | "LEN"
            | "UPPER"
            | "LOWER"
            | "PROPER"
            | "TRIM"
            | "TEXT"
            | "VALUE"
            | "TODAY"
            | "NOW"
            | "YEAR"
            | "MONTH"
            | "DAY"
            | "HOUR"
            | "MINUTE"
            | "SECOND"
            | "DATE"
            | "DATEDIF"
            | "DAYS"
            | "EOMONTH"
            | "EDATE"
            | "RAND"
            | "RANDBETWEEN"
            | "TRUE"
            | "FALSE"
            | "MEDIAN"
            | "MODE"
            | "STDEV"
            | "STDEVP"
            | "VAR"
            | "VARP"
            | "LARGE"
            | "SMALL"
            | "RANK"
            | "PERCENTILE"
            | "QUARTILE"
            | "EXP"
            | "LN"
            | "LOG"
            | "LOG10"
            | "PI"
            | "E"
            | "SIN"
            | "COS"
            | "TAN"
            | "ASIN"
            | "ACOS"
            | "ATAN"
            | "ATAN2"
            | "DEGREES"
            | "RADIANS"
            | "SIGN"
            | "CHAR"
            | "CODE"
            | "EXACT"
            | "FIND"
            | "SEARCH"
            | "REPLACE"
            | "SUBSTITUTE"
            | "REPT"
            | "T"
            | "FIXED"
            | "DOLLAR"
            | "ROMAN"
            | "ROWS"
            | "COLUMNS"
            | "ROW"
            | "COLUMN"
            | "ADDRESS"
            | "INDIRECT"
            | "OFFSET"
            | "CHOOSE"
            | "AREAS"
            | "TRANSPOSE"
            | "COLUMNREF"
            | "SUMIF"
            | "SUMIFS"
            | "COUNTIF"
            | "COUNTIFS"
            | "AVERAGEIF"
            | "AVERAGEIFS"
            | "MINIFS"
            | "MAXIFS"
            | "PRODUCT"
            | "SUMPRODUCT"
            | "XLOOKUP"
            | "XMATCH"
            | "FILTER"
            | "SORT"
            | "SORTBY"
            | "UNIQUE"
            | "SEQUENCE"
            | "RANDARRAY"
            | "TOCOL"
            | "TOROW"
            | "WRAPCOLS"
            | "WRAPROWS"
            | "HSTACK"
            | "VSTACK"
            | "CHOOSEROWS"
            | "CHOOSECOLS"
            | "TAKE"
            | "DROP"
            | "EXPAND"
            | "TRIMRANGE"
            | "PIVOTBY"
            | "GROUPBY"
    )
}
