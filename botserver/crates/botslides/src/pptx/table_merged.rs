//! #4846 — shared, dependency-free planner for inserting a row into a PPTX
//! table that contains `gridSpan`/`rowSpan`/`hMerge`/`vMerge` cells.
//!
//! The same source file is compiled by the native server and by the
//! `wasm32-unknown-unknown` leaf crate shipped to the slides Web Worker. It
//! builds a checked occupancy map where every grid slot points to exactly one
//! owner cell, validates continuations and grid limits before allocating, and
//! permits an insertion only at a row boundary that does not cross a vertical
//! span. The browser result is a preview: only the server writes the package.

/// Largest table height this planner will allocate.
pub const MAX_TABLE_ROWS: usize = 1_000;
/// Largest table width this planner will allocate.
pub const MAX_TABLE_COLS: usize = 1_000;
/// Largest total grid (rows × columns) this planner will allocate.
pub const MAX_TABLE_CELLS: usize = 10_000;

/// One `<a:tc>` descriptor supplied to the planner. Origin cells carry their
/// `gridSpan`/`rowSpan`; continuation cells carry `hMerge`/`vMerge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSpanCell {
    pub row: usize,
    pub col: usize,
    pub grid_span: usize,
    pub row_span: usize,
    pub h_merge: bool,
    pub v_merge: bool,
}

/// The one owner of a grid slot. `origin` is true on the top-left anchor cell
/// and false on every cell covered by that anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridOwner {
    pub row: usize,
    pub col: usize,
    pub origin: bool,
}

/// Typed refusal reasons. Codes are stable and shared with the browser worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergedRowInsertRefusal {
    GridSizeOverflow,
    GridTooLarge,
    EmptyGrid,
    ZeroSpan { row: usize, col: usize },
    SpanOutOfBounds { row: usize, col: usize },
    CellOutOfBounds { row: usize, col: usize },
    OverlappingOwners { row: usize, col: usize },
    ContinuationWithoutOwner { row: usize, col: usize },
    MalformedContinuation { row: usize, col: usize },
    IncompleteCoverage { row: usize, col: usize },
    BoundaryOutOfRange { before: usize, rows: usize },
    CrossesVerticalSpan {
        row: usize,
        col: usize,
        end_row: usize,
        before: usize,
    },
    MissingTemplate,
    RowIdsMismatch { expected: usize, actual: usize },
}

impl MergedRowInsertRefusal {
    pub const fn code(self) -> &'static str {
        match self {
            Self::GridSizeOverflow => "grid-size-overflow",
            Self::GridTooLarge => "grid-too-large",
            Self::EmptyGrid => "empty-grid",
            Self::ZeroSpan { .. } => "zero-span",
            Self::SpanOutOfBounds { .. } => "span-out-of-bounds",
            Self::CellOutOfBounds { .. } => "cell-out-of-bounds",
            Self::OverlappingOwners { .. } => "overlapping-owners",
            Self::ContinuationWithoutOwner { .. } => "continuation-without-owner",
            Self::MalformedContinuation { .. } => "malformed-continuation",
            Self::IncompleteCoverage { .. } => "incomplete-coverage",
            Self::BoundaryOutOfRange { .. } => "boundary-out-of-range",
            Self::CrossesVerticalSpan { .. } => "crosses-vertical-span",
            Self::MissingTemplate => "missing-template",
            Self::RowIdsMismatch { .. } => "row-ids-mismatch",
        }
    }
}

/// Checked half-open boundary test: `true` when `before` lies strictly inside
/// `[first, first + height)`. `None` on checked arithmetic overflow.
pub fn boundary_crosses_span(first: usize, height: usize, before: usize) -> Option<bool> {
    if height == 0 {
        return None;
    }
    let end = first.checked_add(height)?;
    Some(first < before && before < end)
}

/// Builds and validates the full owner map of a table grid.
pub fn build_table_occupancy(
    rows: usize,
    cols: usize,
    cells: &[TableSpanCell],
) -> Result<Vec<GridOwner>, MergedRowInsertRefusal> {
    if rows == 0 || cols == 0 {
        return Err(MergedRowInsertRefusal::EmptyGrid);
    }
    let Some(total) = rows.checked_mul(cols) else {
        return Err(MergedRowInsertRefusal::GridSizeOverflow);
    };
    if rows > MAX_TABLE_ROWS || cols > MAX_TABLE_COLS || total > MAX_TABLE_CELLS {
        return Err(MergedRowInsertRefusal::GridTooLarge);
    }
    let mut slots: Vec<Option<GridOwner>> = vec![None; total];

    // Origins first: independent of descriptor order, overlaps are seen even
    // when a caller supplies rows in a different order.
    for cell in cells {
        if cell.h_merge || cell.v_merge {
            continue;
        }
        if cell.row >= rows || cell.col >= cols {
            return Err(MergedRowInsertRefusal::CellOutOfBounds {
                row: cell.row,
                col: cell.col,
            });
        }
        if cell.grid_span == 0 || cell.row_span == 0 {
            return Err(MergedRowInsertRefusal::ZeroSpan {
                row: cell.row,
                col: cell.col,
            });
        }
        let Some(end_row) = cell.row.checked_add(cell.row_span) else {
            return Err(MergedRowInsertRefusal::SpanOutOfBounds {
                row: cell.row,
                col: cell.col,
            });
        };
        let Some(end_col) = cell.col.checked_add(cell.grid_span) else {
            return Err(MergedRowInsertRefusal::SpanOutOfBounds {
                row: cell.row,
                col: cell.col,
            });
        };
        if end_row > rows || end_col > cols {
            return Err(MergedRowInsertRefusal::SpanOutOfBounds {
                row: cell.row,
                col: cell.col,
            });
        }
        for r in cell.row..end_row {
            for c in cell.col..end_col {
                let slot = r * cols + c;
                if slots.get(slot).and_then(Option::as_ref).is_some() {
                    return Err(MergedRowInsertRefusal::OverlappingOwners {
                        row: r,
                        col: c,
                    });
                }
                if let Some(target) = slots.get_mut(slot) {
                    *target = Some(GridOwner {
                        row: cell.row,
                        col: cell.col,
                        origin: r == cell.row && c == cell.col,
                    });
                }
            }
        }
    }

    // Continuations must point at an already established owner above or left.
    for cell in cells {
        if !cell.h_merge && !cell.v_merge {
            continue;
        }
        if cell.row >= rows || cell.col >= cols {
            return Err(MergedRowInsertRefusal::CellOutOfBounds {
                row: cell.row,
                col: cell.col,
            });
        }
        if cell.grid_span == 0 || cell.row_span == 0 {
            return Err(MergedRowInsertRefusal::ZeroSpan {
                row: cell.row,
                col: cell.col,
            });
        }
        let slot = cell.row * cols + cell.col;
        let owner = slots
            .get(slot)
            .and_then(Option::as_ref)
            .copied()
            .ok_or(MergedRowInsertRefusal::ContinuationWithoutOwner {
                row: cell.row,
                col: cell.col,
            })?;
        if owner.origin {
            return Err(MergedRowInsertRefusal::MalformedContinuation {
                row: cell.row,
                col: cell.col,
            });
        }
        if cell.h_merge && !(owner.row == cell.row && owner.col < cell.col) {
            return Err(MergedRowInsertRefusal::MalformedContinuation {
                row: cell.row,
                col: cell.col,
            });
        }
        if cell.v_merge && !(owner.col <= cell.col && owner.row < cell.row) {
            return Err(MergedRowInsertRefusal::MalformedContinuation {
                row: cell.row,
                col: cell.col,
            });
        }
    }

    let mut out = Vec::with_capacity(total);
    for (slot, owner) in slots.into_iter().enumerate() {
        let owner = owner.ok_or_else(|| MergedRowInsertRefusal::IncompleteCoverage {
            row: slot / cols,
            col: slot % cols,
        })?;
        out.push(owner);
    }
    Ok(out)
}

/// A successful insertion plan: the checked owner maps before and after the new
/// row, remapped row identities, and the ordinary row to clone for styling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedRowInsertPlan {
    pub source_rows: usize,
    pub columns: usize,
    pub before: usize,
    pub template_row: usize,
    pub owners_before: Vec<GridOwner>,
    pub owners_after: Vec<GridOwner>,
    pub row_ids: Vec<String>,
}

/// Returns true when every slot of `row` is an unmerged origin cell.
fn ordinary_row(row: usize, cols: usize, owners: &[GridOwner], cells: &[TableSpanCell]) -> bool {
    for col in 0..cols {
        let Some(owner) = owners.get(row * cols + col) else {
            return false;
        };
        if !owner.origin || owner.row != row || owner.col != col {
            return false;
        }
    }
    !cells.iter().any(|cell| {
        cell.row == row
            && (cell.h_merge
                || cell.v_merge
                || cell.grid_span != 1
                || cell.row_span != 1
                || cell.col >= cols)
    })
}

/// Picks the closest ordinary row after the boundary first, then before it.
fn select_template_row(
    rows: usize,
    cols: usize,
    before: usize,
    owners: &[GridOwner],
    cells: &[TableSpanCell],
) -> Option<usize> {
    for row in before..rows {
        if ordinary_row(row, cols, owners, cells) {
            return Some(row);
        }
    }
    for row in (0..before.min(rows)).rev() {
        if ordinary_row(row, cols, owners, cells) {
            return Some(row);
        }
    }
    None
}

/// The shared operation: validates the grid occupancy, refuses a boundary that
/// crosses a vertical span, and returns remapped owners and row IDs.
pub fn plan_merged_row_insert(
    rows: usize,
    cols: usize,
    cells: &[TableSpanCell],
    before: usize,
    row_ids: &[String],
) -> Result<MergedRowInsertPlan, MergedRowInsertRefusal> {
    let owners_before = build_table_occupancy(rows, cols, cells)?;
    if before > rows {
        return Err(MergedRowInsertRefusal::BoundaryOutOfRange { before, rows });
    }
    for cell in cells {
        if cell.h_merge || cell.v_merge {
            continue;
        }
        if cell.row_span <= 1 {
            continue;
        }
        let Some(end_row) = cell.row.checked_add(cell.row_span) else {
            return Err(MergedRowInsertRefusal::SpanOutOfBounds {
                row: cell.row,
                col: cell.col,
            });
        };
        if boundary_crosses_span(cell.row, cell.row_span, before) == Some(true) {
            return Err(MergedRowInsertRefusal::CrossesVerticalSpan {
                row: cell.row,
                col: cell.col,
                end_row,
                before,
            });
        }
    }
    let Some(template_row) = select_template_row(rows, cols, before, &owners_before, cells) else {
        return Err(MergedRowInsertRefusal::MissingTemplate);
    };
    if !row_ids.is_empty() && row_ids.len() != rows {
        return Err(MergedRowInsertRefusal::RowIdsMismatch {
            expected: rows,
            actual: row_ids.len(),
        });
    }

    let mut remapped_ids: Vec<String> = if row_ids.is_empty() {
        (0..rows).map(|index| format!("r{index}")).collect()
    } else {
        row_ids.to_vec()
    };
    let mut inserted_id = format!("new-row-{before}");
    let mut suffix = 1usize;
    while remapped_ids.iter().any(|id| id == &inserted_id) {
        inserted_id = format!("new-row-{before}-{suffix}");
        suffix = suffix.saturating_add(1);
    }
    if before > remapped_ids.len() {
        return Err(MergedRowInsertRefusal::BoundaryOutOfRange { before, rows });
    }
    remapped_ids.insert(before, inserted_id);

    let new_rows = rows.checked_add(1).ok_or(MergedRowInsertRefusal::GridSizeOverflow)?;
    if new_rows > MAX_TABLE_ROWS {
        return Err(MergedRowInsertRefusal::GridTooLarge);
    }
    let Some(new_total) = new_rows.checked_mul(cols) else {
        return Err(MergedRowInsertRefusal::GridSizeOverflow);
    };
    if new_total > MAX_TABLE_CELLS {
        return Err(MergedRowInsertRefusal::GridTooLarge);
    }
    let mut owners_after = Vec::with_capacity(new_total);
    for new_row in 0..new_rows {
        for col in 0..cols {
            if new_row == before {
                owners_after.push(GridOwner {
                    row: new_row,
                    col,
                    origin: true,
                });
                continue;
            }
            let source_row = if new_row < before { new_row } else { new_row - 1 };
            let owner = owners_before[source_row * cols + col];
            let shifted_row = if owner.row >= before {
                owner.row + 1
            } else {
                owner.row
            };
            owners_after.push(GridOwner {
                row: shifted_row,
                col: owner.col,
                origin: owner.origin,
            });
        }
    }

    Ok(MergedRowInsertPlan {
        source_rows: rows,
        columns: cols,
        before,
        template_row,
        owners_before,
        owners_after,
        row_ids: remapped_ids,
    })
}
