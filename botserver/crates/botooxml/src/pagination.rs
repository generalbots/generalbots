//! Constrained Docs fixture pagination into a portable display-list preview.
//!
//! The legacy `botdocs` layout remains the HTML→PDF exporter. This pure crate
//! provides the shared document-side paginator for two sections, margins,
//! paragraph spacing, a simple table, inherited header/footer, one page break,
//! line boxes, section-to-page mapping, table boundaries and explicit
//! approximation diagnostics. Preview failure never touches source bytes.

use std::fmt;

use crate::display_list::Rect;
use crate::text::{grapheme_clusters, FontRegistry, ShapingError};

#[path = "pagination_layout.rs"]
mod layout;

pub const DEFAULT_LINE_HEIGHT_MULTIPLIER: f64 = 1.2;

#[derive(Debug, Clone, PartialEq)]
pub enum PaginationError {
    InvalidDocument(&'static str),
    InvalidGeometry,
    InvalidFontSize,
    InvalidTable,
    PageOverflow { section_index: usize },
    Shaping(ShapingError),
}

impl fmt::Display for PaginationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PaginationError::InvalidDocument(label) => write!(f, "document is invalid: {label}"),
            PaginationError::InvalidGeometry => write!(f, "page geometry or margin is invalid"),
            PaginationError::InvalidFontSize => write!(f, "paragraph font size is invalid"),
            PaginationError::InvalidTable => write!(f, "table column widths or row height are invalid"),
            PaginationError::PageOverflow { section_index } => write!(f, "section {section_index} overflows a page"),
            PaginationError::Shaping(error) => write!(f, "text shaping failed: {error}"),
        }
    }
}

impl From<ShapingError> for PaginationError {
    fn from(error: ShapingError) -> Self {
        PaginationError::Shaping(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewFailure {
    MissingParagraph { section_index: usize, paragraph_index: usize },
    PageOverflow { page_index: usize },
    MissingHeaderFooterBinding { page_index: usize },
}

impl fmt::Display for PreviewFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PreviewFailure::MissingParagraph { section_index, paragraph_index } => {
                write!(f, "missing paragraph {paragraph_index} in section {section_index}")
            }
            PreviewFailure::PageOverflow { page_index } => write!(f, "page {page_index} has content outside its bounds"),
            PreviewFailure::MissingHeaderFooterBinding { page_index } => {
                write!(f, "page {page_index} has no inherited header/footer binding")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGeometry {
    pub width_css_px: f64,
    pub height_css_px: f64,
    pub margin_css_px: f64,
}

impl PageGeometry {
    pub const fn new(width_css_px: f64, height_css_px: f64, margin_css_px: f64) -> Self {
        Self {
            width_css_px,
            height_css_px,
            margin_css_px,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    pub text: String,
    pub font_family: String,
    pub font_size_css_px: f64,
    pub bold: bool,
    pub spacing_before_css_px: f64,
    pub spacing_after_css_px: f64,
    pub line_height_multiplier: f64,
}

impl Paragraph {
    pub fn new(text: &str, font_size_css_px: f64) -> Self {
        Self {
            text: text.to_string(),
            font_family: "Helvetica".to_string(),
            font_size_css_px,
            bold: false,
            spacing_before_css_px: 0.0,
            spacing_after_css_px: 0.0,
            line_height_multiplier: DEFAULT_LINE_HEIGHT_MULTIPLIER,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimpleTable {
    pub rows: Vec<Vec<String>>,
    pub column_widths_css_px: Vec<f64>,
    pub row_height_css_px: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DocBlock {
    Paragraph(Paragraph),
    Table(SimpleTable),
    PageBreak,
    UnresolvedFloat { label: String },
    NestedTable { label: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderFooterBinding {
    pub header: Option<String>,
    pub footer: Option<String>,
    pub inherit_header: bool,
    pub inherit_footer: bool,
}

impl HeaderFooterBinding {
    pub fn new(header: Option<&str>, footer: Option<&str>) -> Self {
        Self {
            header: header.map(str::to_string),
            footer: footer.map(str::to_string),
            inherit_header: false,
            inherit_footer: false,
        }
    }

    pub fn inherited() -> Self {
        Self {
            header: None,
            footer: None,
            inherit_header: true,
            inherit_footer: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectionSpec {
    pub geometry: PageGeometry,
    pub header_footer: HeaderFooterBinding,
    pub blocks: Vec<DocBlock>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstrainedDocument {
    pub sections: Vec<SectionSpec>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LineBox {
    pub section_index: usize,
    pub page_index: usize,
    pub paragraph_index: usize,
    pub line_index: usize,
    pub text: String,
    pub bounds_css_px: Rect,
    pub baseline_css_px: f64,
    pub font_substituted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionPageMap {
    pub section_index: usize,
    pub first_page: usize,
    pub last_page: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableBoundary {
    pub section_index: usize,
    pub page_index: usize,
    pub table_index: usize,
    pub bounds_css_px: Rect,
    pub rows: usize,
    pub cols: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedHeaderFooter {
    pub section_index: usize,
    pub page_index: usize,
    pub header: Option<String>,
    pub footer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproximationDiagnostic {
    pub code: String,
    pub section_index: usize,
    pub page_index: Option<usize>,
    pub label: String,
    pub message: String,
    pub approximate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewQuality {
    Exact,
    Approximate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageRecord {
    pub page_index: usize,
    pub section_index: usize,
    pub geometry: PageGeometry,
    pub lines: Vec<LineBox>,
    pub tables: Vec<TableBoundary>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaginatedPreview {
    pub pages: Vec<PageRecord>,
    pub section_pages: Vec<SectionPageMap>,
    pub header_footer: Vec<ResolvedHeaderFooter>,
    pub diagnostics: Vec<ApproximationDiagnostic>,
    pub quality: PreviewQuality,
    pub page_count: usize,
}

impl PaginatedPreview {
    /// Verifies every source paragraph has line boxes and every line/table is
    /// inside its page bounds. Missing paragraphs and overflow fail preview.
    pub fn validate_against(&self, document: &ConstrainedDocument) -> Result<(), PreviewFailure> {
        for (section_index, section) in document.sections.iter().enumerate() {
            let mut paragraph_index = 0usize;
            for block in &section.blocks {
                if let DocBlock::Paragraph(_) = block {
                    let has_lines = self.pages.iter().any(|page| {
                        page.lines.iter().any(|line| {
                            line.section_index == section_index && line.paragraph_index == paragraph_index
                        })
                    });
                    if !has_lines {
                        return Err(PreviewFailure::MissingParagraph {
                            section_index,
                            paragraph_index,
                        });
                    }
                    paragraph_index += 1;
                }
            }
        }
        if self.header_footer.len() != self.pages.len() {
            let page_index = self.header_footer.len();
            return Err(PreviewFailure::MissingHeaderFooterBinding { page_index });
        }
        for page in &self.pages {
            let margin = page.geometry.margin_css_px;
            let right = page.geometry.width_css_px - margin;
            let bottom = page.geometry.height_css_px - margin;
            const EPSILON: f64 = 0.01;
            for line in &page.lines {
                let bounds = line.bounds_css_px;
                let inside = bounds.x_css_px >= margin - EPSILON
                    && bounds.y_css_px >= margin - EPSILON
                    && bounds.right() <= right + EPSILON
                    && bounds.bottom() <= bottom + EPSILON;
                if !inside || !bounds.x_css_px.is_finite() || !bounds.y_css_px.is_finite() {
                    return Err(PreviewFailure::PageOverflow {
                        page_index: page.page_index,
                    });
                }
            }
            for table in &page.tables {
                let bounds = table.bounds_css_px;
                let inside = bounds.x_css_px >= margin - EPSILON
                    && bounds.y_css_px >= margin - EPSILON
                    && bounds.right() <= right + EPSILON
                    && bounds.bottom() <= bottom + EPSILON;
                if !inside {
                    return Err(PreviewFailure::PageOverflow {
                        page_index: page.page_index,
                    });
                }
            }
        }
        Ok(())
    }
}

use layout::{
    effective_for_section, layout_paragraph, layout_table, open_page, substitute_tokens,
    validate_geometry, ActiveSection,
};

pub fn paginate_document(document: &ConstrainedDocument) -> Result<PaginatedPreview, PaginationError> {
    if document.sections.is_empty() {
        return Err(PaginationError::InvalidDocument("no sections"));
    }
    let registry = FontRegistry::pinned_defaults();
    let mut pages: Vec<PageRecord> = Vec::new();
    let mut section_pages = Vec::new();
    let mut diagnostics = Vec::new();
    let mut header_footer_effective: Option<(Option<String>, Option<String>)> = None;
    for (section_index, section) in document.sections.iter().enumerate() {
        validate_geometry(section.geometry)?;
        let (inherited_header, inherited_footer) = match &header_footer_effective {
            Some((header, footer)) => (header.clone(), footer.clone()),
            None => (None, None),
        };
        let header = if section.header_footer.inherit_header {
            section.header_footer.header.clone().or(inherited_header)
        } else {
            section.header_footer.header.clone()
        };
        let footer = if section.header_footer.inherit_footer {
            section.header_footer.footer.clone().or(inherited_footer)
        } else {
            section.header_footer.footer.clone()
        };
        header_footer_effective = Some((header.clone(), footer.clone()));
        let header_height = if header.is_some() { 18.0 } else { 0.0 };
        let footer_height = if footer.is_some() { 18.0 } else { 0.0 };
        let margin = section.geometry.margin_css_px;
        let content_top = margin + header_height;
        let content_bottom = section.geometry.height_css_px - margin - footer_height;
        if content_bottom <= content_top {
            return Err(PaginationError::InvalidGeometry);
        }
        let first_page = pages.len();
        let mut active = ActiveSection {
            section_index,
            geometry: section.geometry,
            header,
            footer,
            header_height,
            footer_height,
            content_top,
            content_bottom,
            left: margin,
            right: section.geometry.width_css_px - margin,
            y: content_top,
            current_page: usize::MAX,
            first_page,
        };
        open_page(&mut active, &mut pages);
        let mut paragraph_index = 0usize;
        let mut table_index = 0usize;
        for block in &section.blocks {
            match block {
                DocBlock::PageBreak => {
                    open_page(&mut active, &mut pages);
                }
                DocBlock::Paragraph(paragraph) => {
                    layout_paragraph(
                        &mut active,
                        &mut pages,
                        &mut diagnostics,
                        &registry,
                        paragraph,
                        paragraph_index,
                    )?;
                    paragraph_index += 1;
                }
                DocBlock::Table(table) => {
                    layout_table(
                        &mut active,
                        &mut pages,
                        table,
                        table_index,
                    )?;
                    table_index += 1;
                }
                DocBlock::UnresolvedFloat { label } => {
                    diagnostics.push(ApproximationDiagnostic {
                        code: "unresolved-float".to_string(),
                        section_index,
                        page_index: Some(active.current_page),
                        label: label.clone(),
                        message: "unresolved float is approximated in flow order".to_string(),
                        approximate: true,
                    });
                }
                DocBlock::NestedTable { label } => {
                    diagnostics.push(ApproximationDiagnostic {
                        code: "nested-table".to_string(),
                        section_index,
                        page_index: Some(active.current_page),
                        label: label.clone(),
                        message: "nested table is approximated as a single-level table".to_string(),
                        approximate: true,
                    });
                }
            }
        }
        let last_page = pages.len().saturating_sub(1);
        section_pages.push(SectionPageMap {
            section_index,
            first_page,
            last_page,
        });
    }
    let total_pages = pages.len();
    let mut header_footer = Vec::with_capacity(pages.len());
    for page in &pages {
        let (header, footer) = effective_for_section(&document.sections, page.section_index);
        header_footer.push(ResolvedHeaderFooter {
            section_index: page.section_index,
            page_index: page.page_index,
            header: header.map(|text| substitute_tokens(&text, page.page_index + 1, total_pages)),
            footer: footer.map(|text| substitute_tokens(&text, page.page_index + 1, total_pages)),
        });
    }
    let quality = if diagnostics.is_empty() {
        PreviewQuality::Exact
    } else {
        PreviewQuality::Approximate
    };
    Ok(PaginatedPreview {
        pages,
        section_pages,
        header_footer,
        diagnostics,
        quality,
        page_count: total_pages,
    })
}


#[cfg(test)]
#[path = "pagination_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pagination_shaping_wrapping_tests.rs"]
mod shaping_wrapping_tests;
