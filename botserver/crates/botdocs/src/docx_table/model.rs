//! Import model for WordprocessingML tables.
//!
//! The model keeps the authored structure (grid, cell widths, spans, vertical
//! merge continuation cells, repeating headers and style references) instead of
//! flattening a table into a generic HTML box.

use super::style::StyleSheet;

/// Width unit used by `w:tblW` / `w:tcW`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidthKind {
    #[default]
    Auto,
    Dxa,
    Pct,
    Nil,
}

impl WidthKind {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "dxa" => Self::Dxa,
            "pct" => Self::Pct,
            "nil" => Self::Nil,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dxa => "dxa",
            Self::Pct => "pct",
            Self::Nil => "nil",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TableWidth {
    pub kind: WidthKind,
    pub value: u32,
}

impl TableWidth {
    pub fn new(kind: WidthKind, value: u32) -> Self {
        Self { kind, value }
    }

    /// Width in CSS pixels for absolute twips; `None` for relative/auto.
    pub fn css_pixels(self) -> Option<f32> {
        (self.kind == WidthKind::Dxa && self.value > 0)
            .then_some(self.value as f32 / 15.0)
    }
}

/// One border definition. `size` is in eighths of a point as Word stores it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Border {
    pub style: String,
    pub size: u32,
    pub color: String,
    pub space: u32,
}

impl Border {
    pub fn is_visible(&self) -> bool {
        let style = self.style.trim().to_ascii_lowercase();
        !style.is_empty()
            && !matches!(style.as_str(), "nil" | "none" | "zero")
            && self.size > 0
    }

    pub fn css_style(&self) -> &'static str {
        match self.style.trim().to_ascii_lowercase().as_str() {
            "double" | "triple" => "double",
            "dashed" | "dashsmallgap" | "dashdotstroked" | "dashdotstrok" => "dashed",
            "dotted" | "dotdash" | "dotdotdash" => "dotted",
            "thick" | "thickthin..." => "solid",
            "inset" | "outset" | "threedengrave" | "threedemboss" => "groove",
            _ => "solid",
        }
    }

    /// CSS width: Word stores eighths of a point, CSS uses px at 96 dpi.
    pub fn css_width_px(&self) -> f32 {
        (self.size as f32 / 8.0 * 96.0 / 72.0).max(0.5)
    }

    pub fn css_color(&self) -> String {
        let value = self.color.trim().trim_start_matches('#');
        if value.is_empty() || value.eq_ignore_ascii_case("auto") {
            return "#000000".to_string();
        }
        if value.len() == 6 && value.chars().all(|ch| ch.is_ascii_hexdigit()) {
            format!("#{}", value.to_ascii_uppercase())
        } else {
            "#000000".to_string()
        }
    }
}

/// Per-side border declarations; `None` means inherited/unspecified.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BorderSet {
    pub top: Option<Border>,
    pub left: Option<Border>,
    pub bottom: Option<Border>,
    pub right: Option<Border>,
    pub inside_h: Option<Border>,
    pub inside_v: Option<Border>,
}

impl BorderSet {
    pub fn is_empty(&self) -> bool {
        self.top.is_none()
            && self.left.is_none()
            && self.bottom.is_none()
            && self.right.is_none()
            && self.inside_h.is_none()
            && self.inside_v.is_none()
    }

    pub fn overlay(&self, other: &BorderSet) -> BorderSet {
        BorderSet {
            top: other.top.clone().or_else(|| self.top.clone()),
            left: other.left.clone().or_else(|| self.left.clone()),
            bottom: other.bottom.clone().or_else(|| self.bottom.clone()),
            right: other.right.clone().or_else(|| self.right.clone()),
            inside_h: other.inside_h.clone().or_else(|| self.inside_h.clone()),
            inside_v: other.inside_v.clone().or_else(|| self.inside_v.clone()),
        }
    }

    pub fn has_visible(&self) -> bool {
        [&self.top, &self.left, &self.bottom, &self.right, &self.inside_h, &self.inside_v]
            .into_iter()
            .flatten()
            .any(Border::is_visible)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shading {
    pub pattern: Option<String>,
    pub color: Option<String>,
    pub fill: Option<String>,
}

impl Shading {
    pub fn visible_fill(&self) -> Option<&str> {
        let pattern = self
            .pattern
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("clear");
        if pattern.eq_ignore_ascii_case("nil") || pattern.eq_ignore_ascii_case("none") {
            return None;
        }
        fn usable(value: Option<&str>) -> Option<&str> {
            value
                .map(str::trim)
                .filter(|fill| !fill.is_empty() && !fill.eq_ignore_ascii_case("auto"))
        }
        let fill = usable(self.fill.as_deref());
        if pattern.eq_ignore_ascii_case("solid") {
            usable(self.color.as_deref()).or(fill)
        } else {
            fill
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CellMargin {
    pub kind: WidthKind,
    pub value: u32,
}

impl CellMargin {
    pub fn css_pixels(&self) -> Option<f32> {
        match self.kind {
            WidthKind::Dxa => Some(self.value as f32 / 15.0),
            WidthKind::Pct => Some(self.value as f32 / 50.0), // caller treats as %
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CellMargins {
    pub top: Option<CellMargin>,
    pub left: Option<CellMargin>,
    pub bottom: Option<CellMargin>,
    pub right: Option<CellMargin>,
}

impl CellMargins {
    pub fn is_empty(&self) -> bool {
        self.top.is_none() && self.left.is_none() && self.bottom.is_none() && self.right.is_none()
    }

    pub fn overlay(&self, other: &CellMargins) -> CellMargins {
        CellMargins {
            top: other.top.clone().or_else(|| self.top.clone()),
            left: other.left.clone().or_else(|| self.left.clone()),
            bottom: other.bottom.clone().or_else(|| self.bottom.clone()),
            right: other.right.clone().or_else(|| self.right.clone()),
        }
    }

    pub fn side_pixels(&self, side: &str) -> Option<f32> {
        let margin = match side {
            "top" => self.top.as_ref(),
            "left" => self.left.as_ref(),
            "bottom" => self.bottom.as_ref(),
            "right" => self.right.as_ref(),
            _ => None,
        }?;
        (margin.kind == WidthKind::Dxa).then_some(margin.value as f32 / 15.0)
    }
}

/// `w:tblLook` switches. In particular, `first_row` is a styling switch and is
/// not a semantic repeating header row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TableLook {
    pub first_row: bool,
    pub last_row: bool,
    pub first_column: bool,
    pub last_column: bool,
    pub no_h_band: bool,
    pub no_v_band: bool,
    pub bits: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalMerge {
    Restart,
    Continue,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocxTableRow {
    pub cells: Vec<DocxTableCell>,
    pub height: Option<u32>,
    pub height_rule: Option<String>,
    pub header: bool,
    pub grid_before: usize,
    pub grid_after: usize,
    pub cant_split: bool,
    pub unsupported: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocxTableCell {
    pub width: Option<TableWidth>,
    pub borders: BorderSet,
    pub shading: Option<Shading>,
    pub grid_span: usize,
    pub v_merge: Option<VerticalMerge>,
    pub vertical_align: Option<String>,
    pub margins: CellMargins,
    pub text_direction: Option<String>,
    pub no_wrap: bool,
    /// Whether `w:noWrap` was authored on this cell (so `w:val="0"` can clear
    /// a style-level `noWrap`).
    pub no_wrap_specified: bool,
    pub text_align: Option<String>,
    pub rtl: bool,
    pub nested_tables: Vec<DocxTable>,
    pub unsupported: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DocxTable {
    pub style_id: Option<String>,
    pub width: Option<TableWidth>,
    pub justification: Option<String>,
    pub indent: Option<CellMargin>,
    pub cell_spacing: Option<CellMargin>,
    pub layout: Option<String>,
    pub look: TableLook,
    pub row_band_size: Option<usize>,
    pub col_band_size: Option<usize>,
    pub shading: Option<Shading>,
    pub borders: BorderSet,
    pub cell_margins: CellMargins,
    pub grid: Vec<u32>,
    pub rows: Vec<DocxTableRow>,
    pub caption: Option<String>,
    pub description: Option<String>,
    pub bidi_visual: bool,
    pub unsupported: Vec<String>,
}

impl DocxTable {
    /// Column count implied by tblGrid and the widest row.
    pub fn column_count(&self) -> usize {
        let mut columns = self.grid.len();
        let mut active: Vec<(usize, usize)> = Vec::new();
        for row in &self.rows {
            let mut next_active: Vec<(usize, usize)> = Vec::new();
            let mut count = row.grid_before;
            for cell in &row.cells {
                let mut span = cell.grid_span.max(1);
                if cell.v_merge == Some(VerticalMerge::Continue) {
                    if let Some((_, origin_span)) = active
                        .iter()
                        .find(|entry| entry.0 == count)
                        .copied()
                    {
                        span = origin_span.max(1);
                        next_active.push((count, span));
                    }
                } else if cell.v_merge == Some(VerticalMerge::Restart) {
                    next_active.push((count, span));
                }
                count += span;
            }
            count += row.grid_after;
            columns = columns.max(count);
            active = next_active;
        }
        columns
    }
}

/// Parsed package tables plus the style/theme sheet shared by all of them.
#[derive(Debug, Clone, Default)]
pub struct DocxTableImport {
    pub styles: StyleSheet,
    pub tables: Vec<DocxTable>,
}

impl DocxTableImport {
    /// Tables in preorder (parent before its nested tables). This is the same
    /// order the docx-rs document walk visits tables in.
    pub fn table_refs(&self) -> Vec<&DocxTable> {
        let mut out = Vec::new();
        for table in &self.tables {
            flatten_table(table, &mut out);
        }
        out
    }
}

fn flatten_table<'a>(table: &'a DocxTable, out: &mut Vec<&'a DocxTable>) {
    out.push(table);
    for row in &table.rows {
        for cell in &row.cells {
            for nested in &cell.nested_tables {
                flatten_table(nested, out);
            }
        }
    }
}

/// Cursor shared while walking docx-rs tables and their raw OOXML models.
pub(crate) struct TableRenderCursor<'a> {
    pub(crate) styles: &'a StyleSheet,
    pub(crate) tables: Vec<&'a DocxTable>,
    pub(crate) next: usize,
}

impl<'a> TableRenderCursor<'a> {
    pub(crate) fn new(import: &'a DocxTableImport) -> Self {
        Self {
            styles: &import.styles,
            tables: import.table_refs(),
            next: 0,
        }
    }

    pub(crate) fn take(&mut self) -> Option<&'a DocxTable> {
        let table = self.tables.get(self.next).copied();
        if table.is_some() {
            self.next += 1;
        }
        table
    }

    /// Drops nested tables that belong to a cell skipped by a vertical merge.
    pub(crate) fn skip_nested_tables(&mut self, nested: &[DocxTable]) {
        self.next = self.next.saturating_add(count_tables(nested));
    }
}

fn count_tables(tables: &[DocxTable]) -> usize {
    tables
        .iter()
        .map(|table| {
            1 + table
                .rows
                .iter()
                .flat_map(|row| row.cells.iter())
                .map(|cell| count_tables(&cell.nested_tables))
                .sum::<usize>()
        })
        .sum()
}
