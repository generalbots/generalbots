use std::fmt;

use super::*;
use crate::display_list::Rect;
use crate::text::{grapheme_clusters, shape_text, FontRegistry, ShapedText, ShapingWarning, TextStyle};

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
    let (lines, shaping_warnings) = wrap_text(
        &paragraph.text,
        registry,
        paragraph,
        width,
    )?;
    for warning in shaping_warnings {
        if let Some(diagnostic) = shaping_diagnostic(&warning, active) {
            diagnostics.push(diagnostic);
        }
    }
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

fn shaping_diagnostic(
    warning: &ShapingWarning,
    active: &ActiveSection,
) -> Option<ApproximationDiagnostic> {
    let (code, label, message) = match warning {
        ShapingWarning::MissingFont { .. } => return None,
        ShapingWarning::UnsupportedShaping { script, approximation } => (
            "shaping-approximation",
            script.to_string(),
            (*approximation).to_string(),
        ),
        ShapingWarning::UnknownGlyph { cluster_byte_offset, .. } => (
            "unknown-glyph",
            cluster_byte_offset.to_string(),
            "unknown glyph replaced with deterministic fallback advance".to_string(),
        ),
        ShapingWarning::DirectionalApproximation { mixed_rtl_numbers } => (
            "directional-approximation",
            mixed_rtl_numbers.to_string(),
            "mixed-direction run ordering is approximated".to_string(),
        ),
    };
    Some(ApproximationDiagnostic {
        code: code.to_string(),
        section_index: active.section_index,
        page_index: Some(active.current_page),
        label,
        message,
        approximate: true,
    })
}

fn split_hard_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    for cluster in grapheme_clusters(text) {
        let slice = text.get(cluster.start_byte..cluster.end_byte).unwrap_or("");
        if slice == "\n" || slice == "\r" || slice == "\r\n" {
            lines.push(text.get(start..cluster.start_byte).unwrap_or(""));
            start = cluster.end_byte;
        }
    }
    lines.push(text.get(start..).unwrap_or(""));
    lines
}

fn wrap_text(
    text: &str,
    registry: &FontRegistry,
    paragraph: &Paragraph,
    max_width_css_px: f64,
) -> Result<(Vec<String>, Vec<ShapingWarning>), PaginationError> {
    if text.trim().is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let style = TextStyle {
        font_family: paragraph.font_family.clone(),
        font_size_css_px: paragraph.font_size_css_px,
        bold: paragraph.bold,
        italic: false,
    };
    let mut lines = Vec::new();
    let mut warnings: Vec<ShapingWarning> = Vec::new();
    for hard_line in split_hard_lines(text) {
        if hard_line.is_empty() {
            lines.push(String::new());
            continue;
        }
        let shaped = shape_text(hard_line, &style, registry)?;
        for warning in &shaped.warnings {
            if matches!(warning, ShapingWarning::MissingFont { .. }) {
                continue;
            }
            if !warnings.contains(warning) {
                warnings.push(warning.clone());
            }
        }
        lines.extend(wrap_shaped_line(&shaped, hard_line, max_width_css_px));
    }
    Ok((lines, warnings))
}

fn wrap_shaped_line(shaped: &ShapedText, line: &str, max_width_css_px: f64) -> Vec<String> {
    const EPSILON: f64 = 1e-9;
    let mut cuts = vec![0usize];
    for &offset in &shaped.break_opportunities {
        if offset > 0
            && offset < line.len()
            && shaped.is_cluster_boundary(offset)
            && cuts.last().copied().unwrap_or(0) < offset
        {
            cuts.push(offset);
        }
    }
    if cuts.last().copied().unwrap_or(0) != line.len() {
        cuts.push(line.len());
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut current_width = 0.0f64;
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start >= end {
            continue;
        }
        let segment = line.get(start..end).unwrap_or("");
        let clusters: Vec<_> = shaped
            .clusters
            .iter()
            .filter(|cluster| cluster.start_byte >= start && cluster.end_byte <= end)
            .collect();
        let segment_width: f64 = clusters.iter().map(|cluster| cluster.advance_css_px).sum();
        if current_width + segment_width <= max_width_css_px + EPSILON {
            current.push_str(segment);
            current_width += segment_width;
            continue;
        }
        if segment_width <= max_width_css_px + EPSILON {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            current.push_str(segment);
            current_width = segment_width;
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
            current_width = 0.0;
        }
        let mut chunk = String::new();
        let mut chunk_width = 0.0f64;
        for cluster in clusters {
            let part = line
                .get(cluster.start_byte..cluster.end_byte)
                .unwrap_or("");
            if !chunk.is_empty() && chunk_width + cluster.advance_css_px > max_width_css_px + EPSILON {
                lines.push(std::mem::take(&mut chunk));
                chunk_width = 0.0;
            }
            chunk.push_str(part);
            chunk_width += cluster.advance_css_px;
        }
        current = chunk;
        current_width = chunk_width;
    }
    if !current.is_empty() {
        lines.push(current);
    } else if lines.is_empty() {
        lines.push(String::new());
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
