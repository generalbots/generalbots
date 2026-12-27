//! Pure rectangular-paste planner shared by the native Sheet handler and WASM
//! (#4836).
//!
//! Values-only writes the copied display values and clears destination
//! formulas while keeping destination formatting. Formulas-only keeps formulas
//! and displayed values while keeping destination formatting. Formats-only
//! keeps destination content and replaces formatting. All replaces value,
//! formula and formatting, translating relative formula references by the
//! source to destination offset. Unknown modes, malformed selections and
//! over-budget rectangles are refused before anything is written.

use crate::paste_formula::translate_formula;

pub const MAX_PASTE_CELLS: usize = 10_000;
pub const MAX_PASTE_DIMENSION: u32 = 10_000;
pub const MAX_TABULAR_TEXT_BYTES: usize = 512 * 1024;
pub const MAX_GRID_ROWS: u32 = 1_048_576;
pub const MAX_GRID_COLS: u32 = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteMode {
    Values,
    ValuesFormats,
    Formulas,
    FormulasFormats,
    Formats,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PasteFields {
    pub value: bool,
    pub formula: bool,
    pub style: bool,
}

impl PasteMode {
    pub fn parse(raw: &str) -> Result<Self, PasteRefusal> {
        let lower = raw.trim().to_ascii_lowercase();
        if lower.is_empty() || lower == "all" {
            return Ok(Self::All);
        }
        let mut values = false;
        let mut formulas = false;
        let mut formats = false;
        for token in lower
            .split(|c: char| matches!(c, '+' | ',' | '&' | '|' | ' ' | '\t'))
            .map(str::trim)
            .filter(|token| !token.is_empty())
        {
            match token {
                "all" => return Ok(Self::All),
                "values" | "value" | "values_only" | "values-only" => values = true,
                "formulas" | "formula" | "formulas_only" | "formulas-only" => formulas = true,
                "formats" | "format" | "formats_only" | "formats-only" | "formatting" => {
                    formats = true
                }
                _ => {
                    return Err(PasteRefusal::UnknownMode(
                        "Unknown paste mode; use all, values, formulas, formats or values+formats"
                            .to_string(),
                    ))
                }
            }
        }
        if formulas && formats {
            Ok(Self::FormulasFormats)
        } else if formulas {
            Ok(Self::Formulas)
        } else if values && formats {
            Ok(Self::ValuesFormats)
        } else if values {
            Ok(Self::Values)
        } else if formats {
            Ok(Self::Formats)
        } else {
            Ok(Self::All)
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Values => "values",
            Self::ValuesFormats => "values+formats",
            Self::Formulas => "formulas",
            Self::FormulasFormats => "formulas+formats",
            Self::Formats => "formats",
            Self::All => "all",
        }
    }

    /// `(write value, carry formula, replace style)` for this mode.
    pub fn fields(self) -> PasteFields {
        match self {
            Self::Values => PasteFields {
                value: true,
                formula: false,
                style: false,
            },
            Self::ValuesFormats => PasteFields {
                value: true,
                formula: false,
                style: true,
            },
            Self::Formulas => PasteFields {
                value: true,
                formula: true,
                style: false,
            },
            Self::FormulasFormats => PasteFields {
                value: true,
                formula: true,
                style: true,
            },
            Self::Formats => PasteFields {
                value: false,
                formula: false,
                style: true,
            },
            Self::All => PasteFields {
                value: true,
                formula: true,
                style: true,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldPlan<T> {
    Keep,
    Replace(T),
    Clear,
}

impl<T> FieldPlan<T> {
    pub fn action(&self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Replace(_) => "replace",
            Self::Clear => "clear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasteCell {
    pub row_offset: u32,
    pub col_offset: u32,
    pub value: String,
    pub formula: Option<String>,
    /// Serialized cell style (JSON object from the host or the HTML path).
    pub style: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastePlanRequest {
    pub mode: PasteMode,
    pub source_start_row: u32,
    pub source_start_col: u32,
    pub dest_start_row: u32,
    pub dest_start_col: u32,
    pub rows: u32,
    pub cols: u32,
    pub cells: Vec<PasteCell>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedCell {
    pub dest_row: u32,
    pub dest_col: u32,
    pub address: String,
    pub value: FieldPlan<String>,
    pub formula: FieldPlan<String>,
    pub style: FieldPlan<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastePlan {
    pub mode: PasteMode,
    pub rows: u32,
    pub cols: u32,
    pub dest_start_row: u32,
    pub dest_start_col: u32,
    pub dest_end_row: u32,
    pub dest_end_col: u32,
    pub cells: Vec<PlannedCell>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteRefusal {
    UnknownMode(String),
    EmptySelection,
    OverBudget { cells: u64, maximum: usize },
    OutOfBounds(String),
    DuplicateCell { row_offset: u32, col_offset: u32 },
    CellOutsideSelection { row_offset: u32, col_offset: u32 },
    TooLarge(String),
}

impl PasteRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownMode(_) => "unknown-mode",
            Self::EmptySelection => "empty-selection",
            Self::OverBudget { .. } => "over-budget",
            Self::OutOfBounds(_) => "out-of-bounds",
            Self::DuplicateCell { .. } => "duplicate-cell",
            Self::CellOutsideSelection { .. } => "cell-outside-selection",
            Self::TooLarge(_) => "too-large",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::UnknownMode(message) => message.clone(),
            Self::EmptySelection => "The copied rectangle is empty".to_string(),
            Self::OverBudget { cells, maximum } => format!(
                "Paste rectangle of {cells} cells exceeds the {maximum}-cell limit"
            ),
            Self::OutOfBounds(detail) => detail.clone(),
            Self::DuplicateCell {
                row_offset,
                col_offset,
            } => format!("Cell offset ({row_offset}, {col_offset}) was supplied more than once"),
            Self::CellOutsideSelection {
                row_offset,
                col_offset,
            } => format!(
                "Cell offset ({row_offset}, {col_offset}) is outside the copied rectangle"
            ),
            Self::TooLarge(detail) => detail.clone(),
        }
    }
}

impl std::fmt::Display for PasteRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail())
    }
}

pub fn col_name(index: u32) -> String {
    let mut out = String::new();
    let mut value = index + 1;
    while value > 0 {
        let rem = (value - 1) % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        value = (value - 1) / 26;
    }
    out
}

pub fn cell_address(row: u32, col: u32) -> String {
    format!("{}{}", col_name(col), row + 1)
}

fn bounds_error(label: &str, start: u32, length: u32, maximum: u32) -> Option<PasteRefusal> {
    let end = start.checked_add(length.checked_sub(1)?)?;
    (end >= maximum).then(|| {
        PasteRefusal::OutOfBounds(format!(
            "{label} rectangle ends at {end}, beyond the grid boundary {}",
            maximum - 1
        ))
    })
}

/// Plans a rectangular paste over the given typed cells.
pub fn plan_rectangular_paste(request: &PastePlanRequest) -> Result<PastePlan, PasteRefusal> {
    if request.rows == 0 || request.cols == 0 {
        return Err(PasteRefusal::EmptySelection);
    }
    if request.rows > MAX_PASTE_DIMENSION || request.cols > MAX_PASTE_DIMENSION {
        return Err(PasteRefusal::OverBudget {
            cells: u64::from(request.rows) * u64::from(request.cols),
            maximum: MAX_PASTE_CELLS,
        });
    }
    let cell_count = u64::from(request.rows)
        .checked_mul(u64::from(request.cols))
        .unwrap_or(u64::MAX);
    if cell_count > MAX_PASTE_CELLS as u64 {
        return Err(PasteRefusal::OverBudget {
            cells: cell_count,
            maximum: MAX_PASTE_CELLS,
        });
    }
    if let Some(error) = bounds_error(
        "Destination",
        request.dest_start_row,
        request.rows,
        MAX_GRID_ROWS,
    ) {
        return Err(error);
    }
    if let Some(error) = bounds_error(
        "Destination",
        request.dest_start_col,
        request.cols,
        MAX_GRID_COLS,
    ) {
        return Err(error);
    }
    if request.source_start_row >= MAX_GRID_ROWS || request.source_start_col >= MAX_GRID_COLS {
        return Err(PasteRefusal::OutOfBounds(
            "Source origin is outside the grid".to_string(),
        ));
    }

    let width = request.cols as usize;
    let height = request.rows as usize;
    let mut slots: Vec<Option<&PasteCell>> = vec![None; height * width];
    for cell in &request.cells {
        if cell.row_offset >= request.rows || cell.col_offset >= request.cols {
            return Err(PasteRefusal::CellOutsideSelection {
                row_offset: cell.row_offset,
                col_offset: cell.col_offset,
            });
        }
        let index = cell.row_offset as usize * width + cell.col_offset as usize;
        let slot = slots.get_mut(index).ok_or_else(|| {
            PasteRefusal::OutOfBounds("Paste cell offset is outside the rectangle".to_string())
        })?;
        if slot.is_some() {
            return Err(PasteRefusal::DuplicateCell {
                row_offset: cell.row_offset,
                col_offset: cell.col_offset,
            });
        }
        *slot = Some(cell);
    }

    let dr = i64::from(request.dest_start_row) - i64::from(request.source_start_row);
    let dc = i64::from(request.dest_start_col) - i64::from(request.source_start_col);
    let fields = request.mode.fields();
    let mut planned = Vec::with_capacity(height * width);
    for row_offset in 0..height {
        for col_offset in 0..width {
            let index = row_offset * width + col_offset;
            let source = slots.get(index).copied().flatten();
            let value = source.map(|cell| cell.value.clone()).unwrap_or_default();
            let formula = source.and_then(|cell| cell.formula.clone());
            let style = source.and_then(|cell| cell.style.clone());
            let dest_row = request.dest_start_row + row_offset as u32;
            let dest_col = request.dest_start_col + col_offset as u32;

            let value_plan = if fields.value {
                FieldPlan::Replace(value)
            } else {
                FieldPlan::Keep
            };
            let style_plan = if fields.style {
                style
                    .map(FieldPlan::Replace)
                    .unwrap_or(FieldPlan::Clear)
            } else {
                FieldPlan::Keep
            };
            let formula_plan = if fields.formula {
                formula
                    .map(|text| FieldPlan::Replace(translate_formula(&text, dr, dc)))
                    .unwrap_or(FieldPlan::Clear)
            } else if fields.value {
                // Values-only never infers a formula from displayed text and
                // clears any previous destination formula.
                FieldPlan::Clear
            } else {
                FieldPlan::Keep
            };

            planned.push(PlannedCell {
                dest_row,
                dest_col,
                address: cell_address(dest_row, dest_col),
                value: value_plan,
                formula: formula_plan,
                style: style_plan,
            });
        }
    }

    Ok(PastePlan {
        mode: request.mode,
        rows: request.rows,
        cols: request.cols,
        dest_start_row: request.dest_start_row,
        dest_start_col: request.dest_start_col,
        dest_end_row: request.dest_start_row + request.rows - 1,
        dest_end_col: request.dest_start_col + request.cols - 1,
        cells: planned,
    })
}
