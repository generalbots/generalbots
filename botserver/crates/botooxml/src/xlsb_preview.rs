//! Read-only, bounded preview of one local XLSB worksheet. Drive uses the
//! authorized viewport endpoint instead of transferring a workbook to WASM.
use crate::viewport::{
    render_viewport, ViewportRequest, WorksheetViewportModel, MAX_EXCEL_COLS, MAX_EXCEL_ROWS,
};
use crate::xlsb_layout::{decode_xlsb_layout, LayoutError, COLUMN_INFO, ROW_HEADER};
use crate::xlsb_records::{records, worksheets};
use crate::{Limits, ZipArchive};

const MAX_BYTES: u64 = 1 << 20;
const MAX_PREVIEW_DIMENSIONS: usize = 32_768;

pub fn preview(bytes: &[u8], sheet: usize) -> Result<String, LayoutError> {
    let limits = Limits {
        max_input_bytes: MAX_BYTES,
        max_part_uncompressed_bytes: 4 * MAX_BYTES,
        max_total_uncompressed_bytes: 16 * MAX_BYTES,
        ..Limits::default()
    };
    if bytes.len() as u64 > MAX_BYTES {
        return Err(LayoutError::OverLimit);
    }
    let zip = ZipArchive::parse(bytes.to_vec(), &limits).map_err(|_| LayoutError::InvalidRecord)?;
    let member = |path: &str| {
        zip.read_normalized(path, &limits)
            .ok()
            .flatten()
            .ok_or(LayoutError::InvalidRecord)
    };
    let sheets = worksheets(
        &member("xl/workbook.bin")?,
        &member("xl/_rels/workbook.bin.rels")?,
    );
    let (_, path) = sheets.get(sheet).ok_or(LayoutError::OutOfBounds)?;
    let model = model_for_records(&member(path)?)?;
    let viewport = render_viewport(&model, &ViewportRequest::new(420.0, 200.0, 0.0, 0.0, 1.0))
        .map_err(|_| LayoutError::InvalidRecord)?;
    // Only numeric geometry crosses the ABI. No workbook strings or cell data.
    let rows: Vec<_> = viewport
        .rows
        .iter()
        .map(|band| [band.row, band.height_css_px.round() as u32])
        .collect();
    let cols: Vec<_> = viewport
        .cols
        .iter()
        .map(|band| [band.col, band.width_css_px.round() as u32])
        .collect();
    Ok(format!(
        r#"{{"count":{},"sheet":{sheet},"rows":{rows:?},"cols":{cols:?}}}"#,
        sheets.len()
    ))
}

fn model_for_records(body: &[u8]) -> Result<WorksheetViewportModel, LayoutError> {
    let mut model = WorksheetViewportModel::new("Calibri", 14.0, MAX_EXCEL_ROWS, MAX_EXCEL_COLS)
        .map_err(|_| LayoutError::InvalidRecord)?;
    let mut remaining = MAX_PREVIEW_DIMENSIONS;
    let mut stream = records(body);
    for (kind, bytes) in stream.by_ref() {
        if !matches!(kind, ROW_HEADER | COLUMN_INFO) {
            continue;
        }
        let span = decode_xlsb_layout(kind, bytes, u64::from(MAX_EXCEL_ROWS), &mut remaining)?;
        let (axis, scale) = if kind == ROW_HEADER {
            (&mut model.row_axis, 96.0 / 72.0)
        } else {
            let scale = model.col_axis.default_size_css_px / 8.43;
            (&mut model.col_axis, scale)
        };
        for index in span.first..=span.last {
            axis.hidden.remove(&index);
            axis.overrides_css_px.remove(&index);
            // A zero-sized band has no hit area. The persisted model keeps
            // explicit zero and the independent hidden bit separately.
            if span.hidden || span.size == Some(0) {
                axis.hidden.insert(index);
            } else if let Some(size) = span.size {
                axis.overrides_css_px.insert(index, f64::from(size) * scale);
            }
        }
    }
    if stream.has_unread_bytes() {
        return Err(LayoutError::Truncated);
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The runtime smoke test passes this exact ZIP to the deployed WASM ABI.
    // Its worksheet streams are deliberately minimal, including malformed
    // records in sheets 3–6. This is a decoder fixture, not an Office file.
    #[test]
    fn xlsb_native_wasm_parity() -> Result<(), LayoutError> {
        let bytes = include_bytes!("../scripts/fixtures/xlsb-layout.xlsb");
        let base = preview(bytes, 0)?;
        assert!(base.contains("[3, "));
        let custom = preview(bytes, 1)?;
        assert!(custom.contains("[2, 40]"), "{custom}");
        assert!(custom.contains("[1, 156], [2, 156]"), "{custom}");
        assert!(!custom.contains("[3, "), "{custom}");
        for (sheet, error) in [
            (2, LayoutError::Truncated),
            (3, LayoutError::ReversedSpan),
            (4, LayoutError::OutOfBounds),
            (5, LayoutError::OverLimit),
        ] {
            assert_eq!(preview(bytes, sheet), Err(error));
        }
        Ok(())
    }

    #[test]
    fn preview_keeps_geometry_and_detects_incomplete_records() -> Result<(), LayoutError> {
        let mut body = vec![0, 17, 2, 0, 0, 0, 0, 0, 0, 0, 88, 2, 0, 32, 0, 0, 0, 0, 0];
        body.extend([
            0x3c, 18, 1, 0, 0, 0, 2, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 2, 0,
        ]);
        body.extend([
            0x3c, 18, 3, 0, 0, 0, 3, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 1, 0,
        ]);
        let model = model_for_records(&body)?;
        assert_eq!(model.row_axis.overrides_css_px.get(&2), Some(&40.0));
        assert_eq!(model.col_axis.overrides_css_px.len(), 2);
        assert!(model.col_axis.hidden.contains(&3));
        body.push(0x80);
        assert_eq!(model_for_records(&body).err(), Some(LayoutError::Truncated));
        Ok(())
    }
}
