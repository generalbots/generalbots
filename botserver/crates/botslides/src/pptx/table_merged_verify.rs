//! Post-write verification for merged-table row insertions (#4846).

use crate::ooxml::SlideStructure;

use super::table_merged::{build_table_occupancy, GridOwner, TableSpanCell};
use super::table_merged_grid::frame_spans;
use super::table_plan::declared_columns;

/// Post-write verification for merged row insertions: reparse both the source
/// and patched slide parts, rebuild both occupancy maps, compare every owner
/// rectangle and visible cell text, and refuse on any mismatch.
pub(super) fn verify_rebuilt_tables(
    original: &[u8],
    bytes: &[u8],
    structures: &[SlideStructure],
) -> Result<(), String> {
    for structure in structures {
        if !structure
            .tables
            .iter()
            .any(|patch| patch.grid.rows.iter().any(|row| row.cells.iter().any(|cell| cell.fresh)))
        {
            continue;
        }
        let Some(source_xml) = crate::ooxml::read_part_text(original, &structure.part)? else {
            return Err(format!(
                "{}: source slide part is missing while verifying tables",
                structure.part
            ));
        };
        let Some(xml) = crate::ooxml::read_part_text(bytes, &structure.part)? else {
            return Err(format!(
                "{}: patched slide part is missing while verifying tables",
                structure.part
            ));
        };
        let source_tables = crate::ooxml::table::scan_tables(&source_xml);
        let patched_tables = crate::ooxml::table::scan_tables(&xml);
        for patch in &structure.tables {
            let has_fresh = patch
                .grid
                .rows
                .iter()
                .any(|row| row.cells.iter().any(|cell| cell.fresh));
            if !has_fresh {
                continue;
            }
            let source = source_tables.get(patch.table).ok_or_else(|| {
                format!(
                    "{}: source table {} is missing after the patch",
                    structure.part, patch.table
                )
            })?;
            let frame = patched_tables.get(patch.table).ok_or_else(|| {
                format!(
                    "{}: table {} is missing after the patch",
                    structure.part, patch.table
                )
            })?;
            let source_cols = declared_columns(source);
            let patched_cols = declared_columns(frame);
            if source_cols == 0
                || source_cols != patched_cols
                || frame.rows.len() != source.rows.len().saturating_add(1)
                || frame.rows.len() != patch.grid.rows.len()
                || patched_cols != patch.grid.columns.len()
            {
                return Err(format!(
                    "{}: table {} dimensions do not match the rebuilt grid",
                    structure.part, patch.table
                ));
            }
            let before = patch
                .grid
                .rows
                .iter()
                .position(|row| row.cells.iter().all(|cell| cell.fresh))
                .ok_or_else(|| {
                    format!(
                        "{}: table {} lost the inserted row",
                        structure.part, patch.table
                    )
                })?;
            let source_spans = frame_spans(source, source_cols).ok_or_else(|| {
                format!(
                    "{}: source table {} has malformed cells",
                    structure.part, patch.table
                )
            })?;
            let patched_spans = frame_spans(frame, patched_cols).ok_or_else(|| {
                format!(
                    "{}: table {} has malformed cells after the patch",
                    structure.part, patch.table
                )
            })?;
            let source_descriptors: Vec<TableSpanCell> =
                source_spans.iter().map(|span| span.descriptor).collect();
            let patched_descriptors: Vec<TableSpanCell> =
                patched_spans.iter().map(|span| span.descriptor).collect();
            let source_owners =
                build_table_occupancy(source.rows.len(), source_cols, &source_descriptors)
                    .map_err(|_| {
                        format!(
                            "{}: source table {} has an invalid occupancy map",
                            structure.part, patch.table
                        )
                    })?;
            let patched_owners =
                build_table_occupancy(frame.rows.len(), patched_cols, &patched_descriptors)
                    .map_err(|_| {
                        format!(
                            "{}: table {} has an invalid occupancy map after the patch",
                            structure.part, patch.table
                        )
                    })?;
            for new_row in 0..frame.rows.len() {
                for col in 0..patched_cols {
                    let actual = patched_owners[new_row * patched_cols + col];
                    let expected = if new_row == before {
                        GridOwner {
                            row: new_row,
                            col,
                            origin: true,
                        }
                    } else {
                        let source_row = if new_row < before {
                            new_row
                        } else {
                            new_row - 1
                        };
                        let origin = source_owners[source_row * source_cols + col];
                        GridOwner {
                            row: if origin.row >= before {
                                origin.row + 1
                            } else {
                                origin.row
                            },
                            col: origin.col,
                            origin: origin.origin,
                        }
                    };
                    if actual != expected {
                        return Err(format!(
                            "{}: table {} owner map changed at {new_row}:{col}",
                            structure.part, patch.table
                        ));
                    }
                }
            }
            for (row_index, row) in patch.grid.rows.iter().enumerate() {
                let actual_row = frame.rows.get(row_index).ok_or_else(|| {
                    format!(
                        "{}: table {} lost row {row_index}",
                        structure.part, patch.table
                    )
                })?;
                if actual_row.len() != row.cells.len() {
                    return Err(format!(
                        "{}: table {} row {row_index} has the wrong cell count",
                        structure.part, patch.table
                    ));
                }
                for (column, (actual, planned)) in
                    actual_row.iter().zip(row.cells.iter()).enumerate()
                {
                    if actual.text.trim() != planned.text.trim() {
                        return Err(format!(
                            "{}: table {} cell {row_index}:{column} does not match the plan",
                            structure.part, patch.table
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}
