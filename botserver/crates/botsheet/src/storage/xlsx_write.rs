use crate::types::{CellStyle, Spreadsheet};
use botsheet_core::engine::cell_input::normalize_newlines;
use botsheet_core::engine::value::CellValue;
use std::io::Cursor;
use botooxml::viewport::{MAX_EXCEL_COLS, MAX_EXCEL_ROWS};

pub fn convert_to_xlsx(sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    let mut workbook = umya_spreadsheet::new_file();

    for (ws_idx, worksheet) in sheet.worksheets.iter().enumerate() {
        let umya_sheet = if ws_idx == 0 {
            workbook
                .sheet_mut(0)
                .map_err(|_| "Failed to get first sheet")?
        } else {
            workbook
                .new_sheet(&worksheet.name)
                .map_err(|e| format!("Failed to create sheet: {e}"))?
        };

        umya_sheet.set_name(&worksheet.name);

        for (key, cell_data) in &worksheet.data {
            let parts: Vec<&str> = key.split(',').collect();
            if parts.len() != 2 {
                continue;
            }

            let row: u32 = parts[0].parse().unwrap_or(0) + 1;
            let col: u32 = parts[1].parse().unwrap_or(0) + 1;

            if row == 0 || col == 0 {
                continue;
            }

            let cell = umya_sheet.cell_mut((col, row));

            if let Some(ref formula) = cell_data.formula {
                let formula_str = if let Some(stripped) = formula.strip_prefix('=') {
                    stripped
                } else {
                    formula.as_str()
                };
                cell.set_formula(formula_str);
                super::xlsx_write_formula::apply_formula_cache(cell, cell_data);
            } else if let Some(typed) = cell_data.typed.clone() {
                // Prefer the typed payload (#781): keeps numbers exact and
                // avoids re-parsing display strings.
                match typed {
                    CellValue::Number(n) => {
                        cell.set_value_number(n);
                    }
                    CellValue::Bool(b) => {
                        cell.set_value_bool(b);
                    }
                    CellValue::Text(s) => {
                        cell.set_value_string(normalize_newlines(&s));
                    }
                    CellValue::Error(s) => {
                        cell.set_error(&s);
                    }
                    CellValue::Empty => {}
                }
            } else if let Some(ref value) = cell_data.value {
                if let Ok(num) = value.parse::<f64>() {
                    cell.set_value_number(num);
                } else if value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false")
                {
                    cell.set_value_bool(value.eq_ignore_ascii_case("true"));
                } else {
                    cell.set_value_string(normalize_newlines(value));
                }
            }

            if let Some(ref style) = cell_data.style {
                apply_umya_style(cell, style);
            }

            if cell_data.value.as_deref().is_some_and(|v| v.contains(['\r', '\n'])) {
                cell.style_mut().alignment_mut().set_wrap_text(true);
            }

            // Restore number format (currency, date, percentage, etc.)
            // so the round-trip preserves the original cell type
            if let Some(ref fmt) = cell_data.format {
                if !fmt.is_empty() {
                    let mut nf = umya_spreadsheet::structs::NumberingFormat::default();
                    nf.set_format_code(fmt.as_str());
                    cell.style_mut().set_numbering_format(nf);
                }
            }
        }

        if let Some(ref widths) = worksheet.column_widths {
            for (col_idx, width) in widths {
                if *col_idx >= MAX_EXCEL_COLS {
                    continue;
                }
                // Model columns are 0-based; `get_col_letter` is 1-based.
                let col_letter = get_col_letter(col_idx + 1);
                let col_dim = umya_sheet.column_dimension_mut(&col_letter);
                col_dim.set_width(*width as f64);
            }
        }

        if let Some(ref heights) = worksheet.row_heights {
            for (row_idx, height) in heights {
                if *row_idx >= MAX_EXCEL_ROWS {
                    continue;
                }
                let row_dim = umya_sheet.row_dimension_mut(row_idx + 1);
                row_dim.set_height(*height as f64);
            }
        }

        // Regenerated XLSX siblings have no original XML to patch. Preserve
        // visibility independently of the size restored when unhiding.
        if let Some(columns) = &worksheet.hidden_columns {
            for &column in columns {
                if column < MAX_EXCEL_COLS {
                    let letter = get_col_letter(column + 1);
                    umya_sheet.column_dimension_mut(&letter).set_hidden(true);
                }
            }
        }
        if let Some(rows) = &worksheet.hidden_rows {
            for &row in rows {
                if row < MAX_EXCEL_ROWS {
                    umya_sheet.row_dimension_mut(row + 1).set_hidden(true);
                }
            }
        }

        if let Some(ref merged) = worksheet.merged_cells {
            for merge in merged {
                let start_col = get_col_letter(merge.start_col + 1);
                let end_col = get_col_letter(merge.end_col + 1);
                let range = format!(
                    "{}{}:{}{}",
                    start_col,
                    merge.start_row + 1,
                    end_col,
                    merge.end_row + 1
                );
                let _ = umya_sheet.add_merge_cells(&range);
            }
        }

        if let Some(frozen_rows) = worksheet.frozen_rows {
            if frozen_rows > 0 {
                let sheet_views = umya_sheet.sheet_views_mut();
                if let Some(view) = sheet_views.sheet_view_list_mut().first_mut() {
                    if let Some(pane) = view.pane_mut() {
                        pane.set_vertical_split(frozen_rows as f64);
                        pane.set_state(umya_spreadsheet::structs::PaneStateValues::Frozen);
                    }
                }
            }
        }

        if let Some(frozen_cols) = worksheet.frozen_cols {
            if frozen_cols > 0 {
                let sheet_views = umya_sheet.sheet_views_mut();
                if let Some(view) = sheet_views.sheet_view_list_mut().first_mut() {
                    if let Some(pane) = view.pane_mut() {
                        pane.set_horizontal_split(frozen_cols as f64);
                        pane.set_state(umya_spreadsheet::structs::PaneStateValues::Frozen);
                    }
                }
            }
        }

        if let Some(ref charts) = worksheet.charts {
            for config in charts {
                super::xlsx_write_charts::attach_chart(worksheet, umya_sheet, config);
            }
        }
    }

    let mut buf = Cursor::new(Vec::new());
    umya_spreadsheet::writer::xlsx::write_writer(&workbook, &mut buf)
        .map_err(|e| format!("Failed to write xlsx: {e}"))?;

    let bytes = buf.into_inner();
    #[cfg(feature = "xlsx")]
    {
        let bytes = if sheet.worksheets.iter().any(|w| w.pivots.as_ref().is_some_and(|p| !p.is_empty())) {
            super::xlsx_pivots_write::inject_into_bytes(&bytes, sheet)?
        } else {
            bytes
        };
        return super::xlsx_write_charts::inject_regenerated_charts(&bytes, sheet);
    }
    #[cfg(not(feature = "xlsx"))]
    Ok(bytes)
}

pub fn apply_umya_style(cell: &mut umya_spreadsheet::Cell, style: &CellStyle) {
    let cell_style = cell.style_mut();

    if let Some(ref weight) = style.font_weight {
        if weight == "bold" {
            cell_style.font_mut().set_bold(true);
        }
    }

    if let Some(ref font_style) = style.font_style {
        if font_style == "italic" {
            cell_style.font_mut().set_italic(true);
        }
    }

    if let Some(ref decoration) = style.text_decoration {
        if decoration.contains("underline") {
            cell_style.font_mut().set_underline("single");
        }
        if decoration.contains("line-through") {
            cell_style.font_mut().set_strikethrough(true);
        }
    }

    if let Some(size) = style.font_size {
        cell_style.font_mut().set_size(size as f64);
    }

    if let Some(ref font) = style.font_family {
        cell_style.font_mut().set_name(font);
    }

    if let Some(ref color) = style.color {
        let color_str = color.trim_start_matches('#');
        cell_style
            .font_mut()
            .color_mut()
            .set_argb_str(format!("FF{color_str}"));
    }

    if let Some(ref bg) = style.background {
        let bg_str = bg.trim_start_matches('#');
        cell_style
            .fill_mut()
            .pattern_fill_mut()
            .foreground_color_mut()
            .set_argb_str(format!("FF{bg_str}"));
        cell_style
            .fill_mut()
            .pattern_fill_mut()
            .set_pattern_type(umya_spreadsheet::structs::PatternValues::Solid);
    }

    if let Some(ref align) = style.text_align {
        let h_align = match align.as_str() {
            "left" => umya_spreadsheet::structs::HorizontalAlignmentValues::Left,
            "center" => umya_spreadsheet::structs::HorizontalAlignmentValues::Center,
            "right" => umya_spreadsheet::structs::HorizontalAlignmentValues::Right,
            _ => umya_spreadsheet::structs::HorizontalAlignmentValues::Left,
        };
        cell_style.alignment_mut().set_horizontal(h_align);
    }

    if let Some(ref v_align) = style.vertical_align {
        let v = match v_align.as_str() {
            "top" => umya_spreadsheet::structs::VerticalAlignmentValues::Top,
            "middle" => umya_spreadsheet::structs::VerticalAlignmentValues::Center,
            "bottom" => umya_spreadsheet::structs::VerticalAlignmentValues::Bottom,
            _ => umya_spreadsheet::structs::VerticalAlignmentValues::Center,
        };
        cell_style.alignment_mut().set_vertical(v);
    }
}

pub fn extract_cell_style(cell: &umya_spreadsheet::Cell) -> Option<CellStyle> {
    let style = cell.style();
    let font = style.font();
    let fill = style.fill();
    let alignment = style.alignment();

    let font_weight = font.as_ref().and_then(|f| {
        if f.bold() {
            Some("bold".to_string())
        } else {
            None
        }
    });
    let font_style = font.as_ref().and_then(|f| {
        if f.italic() {
            Some("italic".to_string())
        } else {
            None
        }
    });

    let underline_str = font
        .as_ref()
        .map(|f| f.underline().to_string())
        .unwrap_or_else(String::new);
    let has_strikethrough = font.as_ref().map(|f| f.strikethrough()).unwrap_or(false);
    let text_decoration = {
        let mut dec = Vec::new();
        if underline_str != "none" && !underline_str.is_empty() {
            dec.push("underline");
        }
        if has_strikethrough {
            dec.push("line-through");
        }
        if dec.is_empty() {
            None
        } else {
            Some(dec.join(" "))
        }
    };

    let font_size = font.as_ref().map(|f| f.size().round() as u32);
    let font_family = font.as_ref().map(|f| f.name().to_string());

    let color = font
        .as_ref()
        .map(|f| {
            let argb = f.color().argb_str();
            if argb.len() == 8 {
                format!("#{}", &argb[2..])
            } else if argb.is_empty() {
                "#000000".to_string()
            } else {
                format!("#{argb}")
            }
        })
        .filter(|c| c != "#000000");

    let background = fill
        .and_then(|f| f.pattern_fill())
        .and_then(|pf| {
            pf.foreground_color().map(|color| {
                let argb = color.argb_str();
                if argb.len() >= 8 {
                    format!("#{}", &argb[2..])
                } else if argb.is_empty() {
                    "#FFFFFF".to_string()
                } else {
                    format!("#{argb}")
                }
            })
        })
        .filter(|c| c != "#FFFFFF");

    let text_align = alignment.and_then(|a| {
        use umya_spreadsheet::structs::HorizontalAlignmentValues;
        match a.horizontal() {
            HorizontalAlignmentValues::Left => Some("left".to_string()),
            HorizontalAlignmentValues::Center => Some("center".to_string()),
            HorizontalAlignmentValues::Right => Some("right".to_string()),
            _ => None,
        }
    });

    let vertical_align = alignment.and_then(|a| {
        use umya_spreadsheet::structs::VerticalAlignmentValues;
        match a.vertical() {
            VerticalAlignmentValues::Top => Some("top".to_string()),
            VerticalAlignmentValues::Center => Some("middle".to_string()),
            VerticalAlignmentValues::Bottom => Some("bottom".to_string()),
            _ => None,
        }
    });

    let border = style
        .borders()
        .and_then(|b| extract_border([b.top(), b.left(), b.bottom(), b.right()]));

    if font_weight.is_some()
        || font_style.is_some()
        || text_decoration.is_some()
        || color.is_some()
        || background.is_some()
        || text_align.is_some()
        || border.is_some()
    {
        Some(CellStyle {
            font_family,
            font_size,
            font_weight,
            font_style,
            text_decoration,
            color,
            background,
            text_align,
            vertical_align,
            border,
        })
    } else {
        None
    }
}

/// Reduces a cell's borders to a single CSS border string (the model has one
/// `border` field, not per-side). The first non-`none` side wins — most tables
/// set all four sides identically, so the top/left representative is correct.
///
/// Takes the four sides as `&Border` (public type) instead of the container
/// `umya_spreadsheet::structs::Borders`, which is private in umya 2.3.3 and
/// cannot be named from outside the crate.
pub(crate) fn extract_border(sides: [&umya_spreadsheet::Border; 4]) -> Option<String> {
    let side = sides.into_iter().find(|b| b.border_style() != "none")?;
    let style = border_style_to_css(side.border_style())?;
    let argb = side
        .color()
        .map(|c| c.argb_str())
        .unwrap_or_else(String::new);
    let color = if argb.len() >= 8 {
        format!("#{}", &argb[2..])
    } else if argb.is_empty() {
        "#000000".to_string()
    } else {
        format!("#{argb}")
    };
    Some(format!("{style} {color}"))
}

/// Maps an OOXML border style to a CSS border width/style.
pub(crate) fn border_style_to_css(style: &str) -> Option<&'static str> {
    match style {
        "thin" | "hair" => Some("1px solid"),
        "medium" => Some("2px solid"),
        "thick" => Some("3px solid"),
        "dashed" => Some("1px dashed"),
        "dotted" => Some("1px dotted"),
        "double" => Some("3px double"),
        "none" | "" => None,
        _ => Some("1px solid"),
    }
}
pub fn get_col_letter(col: u32) -> String {
    let mut result = String::new();
    let mut n = col;
    while n > 0 {
        n -= 1;
        result.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    result
}

/// Rewrites the edited cells into the ORIGINAL xlsx package via zip-level
/// preserve-and-passthrough (#788). The real implementation lives in
/// [`crate::storage::xlsx_passthrough`], which copies every unmodelled part
/// (charts, drawings, pivot tables, VML, macros) byte-for-byte.
pub fn merge_into_original(original_bytes: &[u8], sheet: &Spreadsheet) -> Result<Vec<u8>, String> {
    crate::storage::xlsx_passthrough::merge_into_original(original_bytes, sheet)
}
