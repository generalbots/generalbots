//! DOCX table import: logical grid, style resolution and HTML generation.

mod html;
mod html_style;
mod html_table;
mod layout;
mod layout_conditions;
mod model;
mod parse;
mod parse_cells;
mod style;
mod style_color;
mod style_parse;
mod style_parse_cell;
mod xml;

use std::io::{Cursor, Read};

pub use model::{
    Border, BorderSet, CellMargin, CellMargins, DocxTable, DocxTableImport, DocxTableRow,
    DocxTableCell, Shading, TableLook, TableWidth, VerticalMerge, WidthKind,
};
pub use style::{
    CellStyleProps, ResolvedTableStyle, StyleConditional, StyleSheet, TableStyleDef,
    TableStyleProps, TextStyle, ThemeColors,
};

pub(crate) use html::grid_gap_cell;
pub(crate) use layout::{build_layout, TableLayout};
pub(crate) use model::TableRenderCursor;

/// Reads `word/document.xml`, `word/styles.xml` and the theme from a package
/// and returns the logical tables plus the shared style sheet.
pub fn parse_docx_table_import(bytes: &[u8]) -> DocxTableImport {
    let document_xml = read_part(bytes, "word/document.xml");
    let styles_xml = read_part(bytes, "word/styles.xml");
    let theme_xml = read_part(bytes, "word/theme/theme1.xml")
        .or_else(|| read_part(bytes, "word/theme/theme.xml"));
    let styles = StyleSheet::parse(styles_xml.as_deref(), theme_xml.as_deref());
    let tables = document_xml
        .as_deref()
        .map(|xml| parse::parse_document_tables(xml, &styles.theme))
        .unwrap_or_default();
    DocxTableImport { styles, tables }
}

fn read_part(bytes: &[u8], name: &str) -> Option<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut entry = archive.by_name(name).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    Some(text)
}

#[cfg(test)]
mod tests;
