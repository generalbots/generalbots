use std::fmt;

use super::*;
use crate::display_list::Rect;
use crate::text::{grapheme_clusters, FontRegistry};

pub(super) struct ActiveSection {
    pub(super) section_index: usize,
    pub(super) geometry: PageGeometry,
    pub(super) header: Option<String>,
    pub(super) footer: Option<String>,
    pub(super) header_height: f64,
    pub(super) footer_height: f64,
    pub(super) content_top: f64,
    pub(super) content_bottom: f64,
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) y: f64,
    pub(super) current_page: usize,
    pub(super) first_page: usize,
}

pub(super) fn effective_for_section(
    sections: &[SectionSpec],
    index: usize,
) -> (Option<String>, Option<String>) {
    let mut header = None;
    let mut footer = None;
    for spec in sections.iter().take(index + 1) {
        if spec.header_footer.inherit_header {
            if let Some(explicit) = &spec.header_footer.header {
                header = Some(explicit.clone());
            }
        } else {
            header = spec.header_footer.header.clone();
        }
        if spec.header_footer.inherit_footer {
            if let Some(explicit) = &spec.header_footer.footer {
                footer = Some(explicit.clone());
            }
        } else {
            footer = spec.header_footer.footer.clone();
        }
    }
    (header, footer)
}

pub(super) fn substitute_tokens(text: &str, page_number: usize, page_count: usize) -> String {
    text.replace("{{page}}", &page_number.to_string())
        .replace("{{pages}}", &page_count.to_string())
}

pub(super) fn validate_geometry(geometry: PageGeometry) -> Result<(), PaginationError> {
    for value in [geometry.width_css_px, geometry.height_css_px, geometry.margin_css_px] {
        if !value.is_finite() || value < 0.0 {
            return Err(PaginationError::InvalidGeometry);
        }
    }
    if geometry.width_css_px <= 0.0
        || geometry.height_css_px <= 0.0
        || geometry.margin_css_px * 2.0 >= geometry.width_css_px
        || geometry.margin_css_px * 2.0 >= geometry.height_css_px
    {
        return Err(PaginationError::InvalidGeometry);
    }
    Ok(())
}

pub(super) fn open_page(active: &mut ActiveSection, pages: &mut Vec<PageRecord>) {
    let page_index = pages.len();
    pages.push(PageRecord {
        page_index,
        section_index: active.section_index,
        geometry: active.geometry,
        lines: Vec::new(),
        tables: Vec::new(),
    });
    active.current_page = page_index;
    active.y = active.content_top;
    let _ = (
        active.header_height,
        active.footer_height,
        active.header.as_deref(),
        active.footer.as_deref(),
    );
}

pub(super) fn layout_paragraph(
    active: &mut ActiveSection,
    pages: &mut Vec<PageRecord>,
    diagnostics: &mut Vec<ApproximationDiagnostic>,
    registry: &FontRegistry,
    paragraph: &Paragraph,
    paragraph_index: usize,
) -> Result<(), PaginationError> {
    if !paragraph.font_size_css_px.is_finite() || paragraph.font_size_css_px <= 0.0 {
        return Err(PaginationError::InvalidFontSize);
    }
    for value in [paragraph.spacing_before_css_px, paragraph.spacing_after_css_px, paragraph.line_height_multiplier] {
        if !value.is_finite() || value < 0.0 {
            return Err(PaginationError::InvalidFontSize);
        }
    }
    if paragraph.line_height_multiplier <= 0.0 {
        return Err(PaginationError::InvalidFontSize);
    }
    let resolved = registry.resolve(&paragraph.font_family);
    let font_substituted = resolved.warning.is_some();
    if font_substituted {
        diagnostics.push(ApproximationDiagnostic {
            code: "font-substitution".to_string(),
            section_index: active.section_index,
            page_index: Some(active.current_page),
            label: paragraph.font_family.clone(),
            message: format!("font substituted with {}", resolved.face.family),
            approximate: true,
        });
    }
    let metrics = resolved.face.metrics(paragraph.font_size_css_px, paragraph.bold)?;
    let line_height = metrics.line_height_css_px * paragraph.line_height_multiplier;
    if line_height > active.content_bottom - active.content_top {
        return Err(PaginationError::PageOverflow {
            section_index: active.section_index,
        });
    }
    let width = active.right - active.left;
    let lines = wrap_text(
        &paragraph.text,
        &resolved.face,
        paragraph.font_size_css_px,
        paragraph.bold,
        width,
    );
    if lines.is_empty() {
        return Ok(());
    }
    active.y += paragraph.spacing_before_css_px;
    for (line_index, line_text) in lines.iter().enumerate() {
        if active.y + line_height > active.content_bottom {
            open_page(active, pages);
        }
        let top = active.y;
        let page = match pages.get_mut(active.current_page) {
            Some(page) => page,
            None => return Err(PaginationError::InvalidDocument("missing active page")),
        };
        page.lines.push(LineBox {
            section_index: active.section_index,
            page_index: active.current_page,
            paragraph_index,
            line_index,
            text: line_text.clone(),
            bounds_css_px: Rect::new(active.left, top, width, line_height),
            baseline_css_px: top + metrics.ascent_css_px,
            font_substituted,
        });
        active.y += line_height;
    }
    active.y += paragraph.spacing_after_css_px;
    Ok(())
}

fn wrap_text(
    text: &str,
    face: &crate::text::FontFace,
    font_size_css_px: f64,
    bold: bool,
    max_width_css_px: f64,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_width = 0.0f64;
    let space_advance = face.advance_em(' ', bold, false) * font_size_css_px;
    for word in text.split_whitespace() {
        let word_width: f64 = word
            .chars()
            .map(|ch| face.advance_em(ch, bold, false) * font_size_css_px)
            .sum();
        let needed = if current.is_empty() {
            word_width
        } else {
            current_width + space_advance + word_width
        };
        if needed <= max_width_css_px {
            if !current.is_empty() {
                current.push(' ');
                current_width += space_advance;
            }
            current.push_str(word);
            current_width += word_width;
            continue;
        }
        if !current.is_empty() {
            lines.push(current);
            current = String::new();
            current_width = 0.0;
        }
        if word_width <= max_width_css_px {
            current.push_str(word);
            current_width = word_width;
        } else {
            let mut chunk = String::new();
            let mut chunk_width = 0.0f64;
            for grapheme in grapheme_clusters(word) {
                let part = word.get(grapheme.start_byte..grapheme.end_byte).unwrap_or("");
                let part_width: f64 = part
                    .chars()
                    .map(|ch| face.advance_em(ch, bold, false) * font_size_css_px)
                    .sum();
                if chunk_width + part_width > max_width_css_px && !chunk.is_empty() {
                    lines.push(chunk);
                    chunk = String::new();
                    chunk_width = 0.0;
                }
                chunk.push_str(part);
                chunk_width += part_width;
            }
            if !chunk.is_empty() {
                current = chunk;
                current_width = chunk_width;
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

pub(super) fn layout_table(
    active: &mut ActiveSection,
    pages: &mut Vec<PageRecord>,
    table: &SimpleTable,
    table_index: usize,
) -> Result<(), PaginationError> {
    if table.rows.is_empty() {
        return Ok(());
    }
    if table.column_widths_css_px.is_empty()
        || table.column_widths_css_px.len() > 64
        || !table.row_height_css_px.is_finite()
        || table.row_height_css_px <= 0.0
    {
        return Err(PaginationError::InvalidTable);
    }
    let mut total_width = 0.0f64;
    for width in &table.column_widths_css_px {
        if !width.is_finite() || *width <= 0.0 {
            return Err(PaginationError::InvalidTable);
        }
        total_width += *width;
    }
    for row in &table.rows {
        if row.len() != table.column_widths_css_px.len() {
            return Err(PaginationError::InvalidTable);
        }
    }
    if table.row_height_css_px > active.content_bottom - active.content_top {
        return Err(PaginationError::PageOverflow {
            section_index: active.section_index,
        });
    }
    let cols = table.column_widths_css_px.len();
    let mut segment_start_y = active.y;
    let mut segment_rows = 0usize;
    for _row in &table.rows {
        if active.y + table.row_height_css_px > active.content_bottom {
            flush_table_segment(
                active,
                pages,
                table_index,
                segment_start_y,
                segment_rows,
                total_width,
                cols,
                table.row_height_css_px,
            );
            open_page(active, pages);
            segment_start_y = active.y;
            segment_rows = 0;
        }
        active.y += table.row_height_css_px;
        segment_rows += 1;
    }
    flush_table_segment(
        active,
        pages,
        table_index,
        segment_start_y,
        segment_rows,
        total_width,
        cols,
        table.row_height_css_px,
    );
    Ok(())
}

fn flush_table_segment(
    active: &ActiveSection,
    pages: &mut Vec<PageRecord>,
    table_index: usize,
    start_y: f64,
    rows: usize,
    width: f64,
    cols: usize,
    row_height: f64,
) {
    if rows == 0 {
        return;
    }
    if let Some(page) = pages.get_mut(active.current_page) {
        page.tables.push(TableBoundary {
            section_index: active.section_index,
            page_index: active.current_page,
            table_index,
            bounds_css_px: Rect::new(active.left, start_y, width, rows as f64 * row_height),
            rows,
            cols,
        });
    }
}
