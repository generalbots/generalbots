//! #3102 — the structure of a parsed document, kept addressable.
//!
//! The layout parser answers with pages, blocks, headings and tables. Flattening
//! that to one string is enough to *find* a phrase again, but not to say where
//! it was: "the fee is in table 2 of the Fees & charges section on page 4" is
//! what a caller actually needs. This module keeps the shape:
//!
//! * [`DocumentStructure`] is the outline — every heading, table and body block
//!   with the page it sits on and the heading that governs it;
//! * [`LayoutLocation`] is the typed answer to "which section/table answers
//!   this", with `Page` and `Document` as the honest fallbacks for a document
//!   whose structure did not survive (a single-paragraph scan);
//! * [`render_structured_text`] is the line format the knowledge-base chunker
//!   reads (`# heading`, `[[PAGE:n]]`, `| cell | cell |`), so ingestion keeps
//!   the same shape instead of one collapsed paragraph.
//!
//! Everything here is pure over an already-parsed [`DocumentLayout`]: no I/O,
//! no clock, no globals, so it is unit tested offline.

use botvision::layout::{Block, BlockKind, DocumentLayout, PageLayout};
use serde::{Deserialize, Serialize};

/// Characters of a matched block carried in a locator. Enough to recognise the
/// answer, short enough to stay in a tool result.
const EXCERPT_CHARS: usize = 240;

/// Rows a table entry describes; the cells themselves stay in the layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableShape {
    pub rows: usize,
    pub columns: usize,
    /// First row joined with ` | `, when the table has one.
    pub header: Option<String>,
}

/// What kind of structure an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// A title or a heading: it opens a section scope.
    Section,
    /// A table block with rows and columns.
    Table,
    /// Text, a list item, a formula, a caption: content inside a scope.
    Body,
}

/// One addressed element of the document outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureEntry {
    /// One-based page the element sits on.
    pub page: u32,
    /// Stable block id from the parser (`p3-b1`).
    pub block_id: String,
    pub kind: EntryKind,
    /// The heading that governs this element, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// Heading breadcrumb, outermost first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heading_path: Vec<String>,
    /// The element's own text.
    pub text: String,
    /// Table geometry, for table entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableShape>,
}

/// The typed answer to "where in the document is this".
///
/// The variants are also the fallback ladder: a phrase inside a table answers
/// `Table`, a phrase under a heading answers `Section`, a document with text
/// but no headings answers `Page`, and a phrase the parser only kept in the
/// flattened text of a multi-page document answers `Document`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayoutLocation {
    Section {
        page: u32,
        heading: String,
        block_id: String,
        /// Heading breadcrumb, outermost first.
        heading_path: Vec<String>,
        excerpt: String,
    },
    Table {
        page: u32,
        block_id: String,
        rows: usize,
        columns: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        header: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<String>,
        excerpt: String,
    },
    Page {
        page: u32,
        excerpt: String,
    },
    Document {
        page_count: u32,
        excerpt: String,
    },
}

impl LayoutLocation {
    /// Short, model-readable name of the fallback branch that answered.
    pub fn branch(&self) -> &'static str {
        match self {
            Self::Section { .. } => "section",
            Self::Table { .. } => "table",
            Self::Page { .. } => "page",
            Self::Document { .. } => "document",
        }
    }
}

/// Outline of one parsed document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentStructure {
    pub page_count: u32,
    pub entries: Vec<StructureEntry>,
    /// Flattened reading order, and its lowercase form: the last-resort
    /// match branch for a phrase no block owns.
    flat_text: String,
    flat_text_lower: String,
}

impl DocumentStructure {
    /// Builds the outline from a parsed layout. Pages that failed contribute
    /// nothing; a document where every page failed is an empty structure.
    pub fn from_layout(layout: &DocumentLayout) -> Self {
        let mut entries = Vec::new();
        for page in &layout.pages {
            collect_page(page, &mut entries);
        }
        Self {
            page_count: layout.page_count,
            entries,
            flat_text: layout.searchable_text.clone(),
            flat_text_lower: layout.searchable_text.to_lowercase(),
        }
    }

    /// True when the document carries headings or tables.
    pub fn has_structure(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.kind != EntryKind::Body)
    }

    /// Section entries, outermost first as the parser emitted them.
    pub fn sections(&self) -> Vec<&StructureEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::Section)
            .collect()
    }

    /// Table entries with their geometry.
    pub fn tables(&self) -> Vec<&StructureEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::Table)
            .collect()
    }

    /// Finds where `query` lives: section, table, page or the whole document.
    ///
    /// Answers `None` only when the phrase is not in the text at all; a
    /// document without structure still gets a `Page`/`Document` locator
    /// instead of a silent miss.
    pub fn locate(&self, query: &str) -> Option<LayoutLocation> {
        let needle = normalize(query);
        if needle.is_empty() {
            return None;
        }
        for entry in &self.entries {
            if !normalize(&entry.text).contains(&needle) {
                continue;
            }
            let excerpt = excerpt(&entry.text);
            if let Some(shape) = &entry.table {
                return Some(LayoutLocation::Table {
                    page: entry.page,
                    block_id: entry.block_id.clone(),
                    rows: shape.rows,
                    columns: shape.columns,
                    header: shape.header.clone(),
                    section: entry.heading.clone(),
                    excerpt,
                });
            }
            if let Some(heading) = &entry.heading {
                return Some(LayoutLocation::Section {
                    page: entry.page,
                    heading: heading.clone(),
                    block_id: entry.block_id.clone(),
                    heading_path: entry.heading_path.clone(),
                    excerpt,
                });
            }
            return Some(LayoutLocation::Page {
                page: entry.page,
                excerpt,
            });
        }
        if !self.flat_text_lower.contains(&needle) {
            return None;
        }
        // The phrase survived only in the flattened text: no block owns it.
        if self.page_count <= 1 {
            Some(LayoutLocation::Page {
                page: 1,
                excerpt: excerpt(&self.flat_text),
            })
        } else {
            Some(self.whole_document())
        }
    }

    /// The last-resort locator: the phrase is somewhere in a document whose
    /// structure did not survive parsing. Never `None` — a caller that already
    /// matched the text always gets an answer.
    pub fn whole_document(&self) -> LayoutLocation {
        LayoutLocation::Document {
            page_count: self.page_count,
            excerpt: excerpt(&self.flat_text),
        }
    }
}

/// Walks one page in reading order, tracking the heading scope.
fn collect_page(page: &PageLayout, entries: &mut Vec<StructureEntry>) {
    let mut path: Vec<String> = Vec::new();
    for block in &page.blocks {
        match block.kind {
            BlockKind::Title => {
                path = vec![block.text.clone()];
            }
            BlockKind::Heading => {
                path.truncate(1);
                path.push(block.text.clone());
            }
            _ => {}
        }
        let heading = path.last().cloned();
        let (kind, table) = match block.kind {
            BlockKind::Title | BlockKind::Heading => (EntryKind::Section, None),
            BlockKind::Table => (EntryKind::Table, Some(table_shape(block))),
            _ => (EntryKind::Body, None),
        };
        // A table block may carry its words only in `cells` (the parser leaves
        // `text` empty for those). Keep the cell text in the entry so `locate`
        // can answer with the table instead of falling back to the page.
        let text = match &table {
            Some(_) if block.text.trim().is_empty() => table_rows(block)
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
            _ => block.text.clone(),
        };
        entries.push(StructureEntry {
            page: page.page,
            block_id: block.id.clone(),
            kind,
            heading,
            heading_path: path.clone(),
            text,
            table,
        });
    }
}

/// Rows and columns of a table block, header included.
fn table_shape(block: &Block) -> TableShape {
    let rows = table_rows(block);
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let header = rows
        .first()
        .filter(|row| !row.is_empty())
        .map(|row| row.join(" | "));
    TableShape {
        rows: rows.len(),
        columns,
        header,
    }
}

/// Row-major cells of a table block. Engine-reported cells win; a block that
/// only carries text is split into one-cell rows so nothing is dropped.
fn table_rows(block: &Block) -> Vec<Vec<String>> {
    let Some(cells) = &block.cells else {
        return block
            .text
            .lines()
            .map(|line| vec![line.trim().to_string()])
            .filter(|row| !row[0].is_empty())
            .collect();
    };
    let mut rows: Vec<(u32, Vec<(u32, String)>)> = Vec::new();
    for cell in cells {
        match rows.iter_mut().find(|(row, _)| *row == cell.row) {
            Some((_, cells)) => cells.push((cell.column, cell.text.clone())),
            None => rows.push((cell.row, vec![(cell.column, cell.text.clone())])),
        }
    }
    rows.sort_by_key(|(row, _)| *row);
    rows.into_iter()
        .map(|(_, mut cells)| {
            cells.sort_by_key(|(column, _)| *column);
            cells.into_iter().map(|(_, text)| text).collect()
        })
        .collect()
}

/// Renders the parsed layout in the line format the structure-aware chunker
/// reads: `# title`, `## heading`, `[[PAGE:n]]` and `| cell | cell |` rows.
pub fn render_structured_text(layout: &DocumentLayout) -> String {
    let mut out = String::new();
    for page in &layout.pages {
        if page.blocks.is_empty() {
            continue;
        }
        out.push_str(&format!("[[PAGE:{}]]\n", page.page));
        for block in &page.blocks {
            let block_text = render_block(block);
            let trimmed = block_text.trim();
            if trimmed.is_empty() {
                continue;
            }
            out.push_str(trimmed);
            out.push_str("\n\n");
        }
    }
    out
}

/// One block as structured text.
fn render_block(block: &Block) -> String {
    match block.kind {
        BlockKind::Title => format!("# {}", block.text.trim()),
        BlockKind::Heading => format!("## {}", block.text.trim()),
        BlockKind::Table => table_rows(block)
            .iter()
            .map(|row| {
                let cells: Vec<String> = row.iter().map(|cell| cell.replace('|', "/")).collect();
                format!("| {} |", cells.join(" | "))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        BlockKind::Formula => block
            .latex
            .clone()
            .filter(|latex| !latex.trim().is_empty())
            .unwrap_or_else(|| block.text.trim().to_string()),
        BlockKind::ListItem => format!("- {}", block.text.trim()),
        _ => block.text.trim().to_string(),
    }
}

fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn excerpt(text: &str) -> String {
    text.chars().take(EXCERPT_CHARS).collect()
}
