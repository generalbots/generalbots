//! Pure DOCX rendering helpers for the Docs export handlers.
//!
//! Split out of `handlers_api/export.rs` (#2452 follow-up) to keep the handler
//! file below the 450-line limit. Behaviour is unchanged: these functions only
//! turn already-redacted HTML into a DOCX package.
//!
//! #3195 — equations travel through this builder as placeholder runs and are
//! swapped for OMML after the package is packed, in document order (fragments
//! and table cells are parsed once, up front, so the order cannot drift).
//!
//! #4210 — tables are emitted as native Word tables (`w:tbl`) with their
//! column grid, colspan/rowspan merges, per-cell paragraph boundaries and
//! nested tables/blocks, instead of being flattened into body paragraphs.

use crate::math_docx::runs_with_math;
use crate::math_omml::MathBlock;
use crate::math_omml_scan::next_tag;
use crate::storage_core::{ParagraphData, ParsedHtml};
use docx_rs::{
    AlignmentType, Docx, Paragraph, Run, RunFonts, Shading, Table, TableCell, TableLayoutType,
    TableRow, VAlignType, VMergeType, WidthType,
};

enum HtmlBlock {
    Paragraphs(Vec<ParagraphData>),
    Table(HtmlTable),
    Image(String),
}

struct HtmlTable {
    rows: Vec<HtmlTableRow>,
    grid: Vec<usize>,
    width: Option<(usize, WidthType)>,
    fixed_layout: bool,
    borderless: bool,
    banded: bool,
    minimal: bool,
}

struct HtmlTableRow {
    header: bool,
    cells: Vec<HtmlTableCell>,
}

struct HtmlTableCell {
    header: bool,
    colspan: usize,
    rowspan: usize,
    blocks: Vec<HtmlBlock>,
    shading: Option<String>,
    valign: Option<VAlignType>,
}

impl HtmlTable {
    fn new() -> Self {
        Self {
            rows: Vec::new(),
            grid: Vec::new(),
            width: None,
            fixed_layout: false,
            borderless: false,
            banded: false,
            minimal: false,
        }
    }
}

pub(crate) fn html_to_docx_full(title: &str, html: &str) -> Result<Vec<u8>, String> {
    let (body, header, footer) = crate::storage_docx_hf::extract_header_footer_zones(html);
    let page_start = crate::storage_docx_hf::extract_page_start(html);
    let mut docx = Docx::new();
    let mut math: Vec<MathBlock> = Vec::new();

    if !title.is_empty() {
        let title_para = Paragraph::new()
            .add_run(Run::new().add_text(title).bold().size(48))
            .align(AlignmentType::Center);
        docx = docx.add_paragraph(title_para);
        docx = docx.add_paragraph(Paragraph::new());
    }

    let mut math_index = 0usize;
    for block in split_html_blocks(&body, &mut math) {
        docx = add_html_block(docx, &block, &mut math_index);
    }

    docx = crate::storage_docx_hf::apply_docx_header_footer(docx, header, footer, page_start);

    let mut buf = std::io::Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buf)
        .map_err(|e| format!("Failed to build DOCX: {e}"))?;
    let bytes = crate::math_docx::inject_math_into_docx(&buf.into_inner(), &math)?;
    // #4210/#4206 — docx-rs emits empty comments parts plus the commentsExtended
    // relationship/content type even when no comments exist. A generated package
    // has no comment anchors, so remove those orphan parts cleanly.
    crate::docx_comment_cleanup::strip_orphan_comment_parts(&bytes)
}

fn add_html_block(mut docx: Docx, block: &HtmlBlock, math_index: &mut usize) -> Docx {
    match block {
        HtmlBlock::Table(table) => {
            docx = docx.add_table(build_docx_table(table, math_index));
        }
        HtmlBlock::Image(alt) => {
            let label = if alt.is_empty() {
                "[Image]".to_string()
            } else {
                format!("[Image: {alt}]")
            };
            docx = docx.add_paragraph(
                Paragraph::new().add_run(Run::new().add_text(label).italic()),
            );
        }
        HtmlBlock::Paragraphs(paragraphs) => {
            for p in paragraphs {
                docx = docx.add_paragraph(paragraph_from_data(p, math_index));
            }
        }
    }
    docx
}

fn paragraph_from_data(p: &ParagraphData, math_index: &mut usize) -> Paragraph {
    let runs = runs_with_math(&p.text, math_index);
    match p.style.as_str() {
        "h1" => {
            let mut paragraph = Paragraph::new().style("Heading1");
            for run in runs {
                paragraph = paragraph.add_run(run.bold().size(32));
            }
            paragraph
        }
        "h2" => {
            let mut paragraph = Paragraph::new().style("Heading2");
            for run in runs {
                paragraph = paragraph.add_run(run.bold().size(28));
            }
            paragraph
        }
        "h3" => {
            let mut paragraph = Paragraph::new().style("Heading3");
            for run in runs {
                paragraph = paragraph.add_run(run.bold().size(24));
            }
            paragraph
        }
        "li" => {
            let mut paragraph = Paragraph::new().add_run(Run::new().add_text("• "));
            for run in runs {
                paragraph = paragraph.add_run(run);
            }
            paragraph
        }
        "blockquote" => {
            let mut paragraph = Paragraph::new().indent(Some(720), None, None, None);
            for run in runs {
                paragraph = paragraph.add_run(run.italic());
            }
            paragraph
        }
        "code" => {
            let mut paragraph = Paragraph::new();
            for run in runs {
                paragraph = paragraph.add_run(run.fonts(RunFonts::new().ascii("Courier New")));
            }
            paragraph
        }
        _ => {
            let mut paragraph = Paragraph::new();
            for mut run in runs {
                if p.bold {
                    run = run.bold();
                }
                if p.italic {
                    run = run.italic();
                }
                if p.underline {
                    run = run.underline("single");
                }
                paragraph = paragraph.add_run(run);
            }
            paragraph
        }
    }
}

fn split_html_blocks(html: &str, math: &mut Vec<MathBlock>) -> Vec<HtmlBlock> {
    let mut blocks = Vec::new();
    let mut pos = 0usize;

    while pos < html.len() {
        let table_start = html[pos..].find("<table").map(|r| pos + r);
        let img_start = html[pos..].find("<img").map(|r| pos + r);

        let next = match (table_start, img_start) {
            (Some(t), Some(i)) => Some((std::cmp::min(t, i), t <= i)),
            (Some(t), None) => Some((t, true)),
            (None, Some(i)) => Some((i, false)),
            (None, None) => None,
        };

        match next {
            None => {
                push_paragraphs(&mut blocks, &html[pos..], math);
                break;
            }
            Some((n, is_table)) => {
                push_paragraphs(&mut blocks, &html[pos..n], math);

                if is_table {
                    let end = match matching_close_tag(html, n + "<table".len(), "table") {
                        Some((_, end)) => end,
                        None => {
                            push_paragraphs(&mut blocks, &html[n..], math);
                            break;
                        }
                    };
                    blocks.push(HtmlBlock::Table(parse_table_html(&html[n..end], math)));
                    pos = end;
                } else {
                    let Some(end_rel) = html[n..].find('>') else {
                        break;
                    };
                    let end = n + end_rel + 1;
                    blocks.push(HtmlBlock::Image(extract_img_alt(&html[n..end])));
                    pos = end;
                }
            }
        }
    }

    blocks
}

fn push_paragraphs(blocks: &mut Vec<HtmlBlock>, fragment: &str, math: &mut Vec<MathBlock>) {
    if fragment.trim().is_empty() {
        return;
    }
    let ParsedHtml { paragraphs, math: equations } = crate::storage_core::parse_html_with_math(fragment);
    math.extend(equations);
    blocks.push(HtmlBlock::Paragraphs(paragraphs));
}

/// Start/end offset of the closing tag matching the named opening tag whose
/// content begins at `from`. Nested same-name tags are honoured.
fn matching_close_tag(html: &str, from: usize, name: &str) -> Option<(usize, usize)> {
    let mut depth = 1usize;
    let mut pos = from;
    while let Some(tag) = next_tag(html, pos) {
        pos = tag.end;
        if !tag.local.eq_ignore_ascii_case(name) {
            continue;
        }
        if tag.closing {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((tag.start, tag.end));
            }
        } else if tag.opening {
            depth += 1;
        }
    }
    None
}

fn parse_table_html(table: &str, math: &mut Vec<MathBlock>) -> HtmlTable {
    let mut parsed = HtmlTable::new();
    let Some(open) = next_tag(table, 0) else {
        return parsed;
    };
    let table_attrs = parse_attrs(open.body);
    let classes = attr_value(&table_attrs, "class").unwrap_or_default();
    let style = attr_value(&table_attrs, "style").unwrap_or_default();
    let has_class = |name: &str| classes.split_whitespace().any(|token| token == name);
    let plain = has_class("docs-tbl-style-plain");
    let borders_off = attr_value(&table_attrs, "data-docs-tbl-borders").as_deref() == Some("0")
        || has_class("docs-tbl-noborders")
        || (plain && attr_value(&table_attrs, "data-docs-tbl-borders").as_deref() != Some("1"));
    parsed.borderless = borders_off || style.to_ascii_lowercase().contains("border:none");
    parsed.banded = (has_class("docs-tbl-style-banded") || has_class("docs-tbl-banded"))
        && attr_value(&table_attrs, "data-docs-tbl-banded").as_deref() != Some("0");
    parsed.minimal = has_class("docs-tbl-style-minimal");
    parsed.fixed_layout = style_decl(&style, "table-layout")
        .map(|value| value.eq_ignore_ascii_case("fixed"))
        .unwrap_or(false)
        || attr_value(&table_attrs, "data-layout").as_deref() == Some("fixed");
    parsed.width = table_width_from(&table_attrs, &style);

    let (close_start, _) = matching_close_tag(table, open.end, "table")
        .unwrap_or((table.len(), table.len()));
    let mut pos = open.end;
    let mut section = "tbody".to_string();
    while let Some(tag) = next_tag(table, pos) {
        if tag.start >= close_start {
            break;
        }
        pos = tag.end;
        let name = tag.local.to_ascii_lowercase();
        if name == "table" {
            if tag.opening {
                if let Some((_, end)) = matching_close_tag(table, tag.end, "table") {
                    pos = end;
                }
            }
            continue;
        }
        match name.as_str() {
            "thead" | "tbody" | "tfoot" => {
                if tag.opening {
                    section = name.clone();
                } else if tag.closing {
                    section = "tbody".to_string();
                }
            }
            "col" => {
                if tag.opening || tag.self_closing {
                    let attrs = parse_attrs(tag.body);
                    if let Some(width) = col_width_from(&attrs) {
                        parsed.grid.push(width);
                    }
                }
            }
            "tr" => {
                if tag.opening {
                    if let Some((row_close_start, row_close_end)) =
                        matching_close_tag(table, tag.end, "tr")
                    {
                        let inner = &table[tag.end..row_close_start];
                        let cells = parse_row_cells(inner, math);
                        let header = section == "thead"
                            || (!cells.is_empty() && cells.iter().all(|cell| cell.header));
                        parsed.rows.push(HtmlTableRow { header, cells });
                        pos = row_close_end;
                    }
                }
            }
            _ => {}
        }
    }
    parsed
}

fn parse_row_cells(inner: &str, math: &mut Vec<MathBlock>) -> Vec<HtmlTableCell> {
    let mut cells = Vec::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(inner, pos) {
        pos = tag.end;
        let name = tag.local.to_ascii_lowercase();
        if name == "table" {
            if tag.opening {
                if let Some((_, end)) = matching_close_tag(inner, tag.end, "table") {
                    pos = end;
                }
            }
            continue;
        }
        if name != "td" && name != "th" {
            continue;
        }
        let Some((cell_close_start, cell_close_end)) = matching_close_tag(inner, tag.end, &name)
        else {
            continue;
        };
        let attrs = parse_attrs(tag.body);
        let content = &inner[tag.end..cell_close_start];
        let blocks = split_html_blocks(content, math);
        let style = attr_value(&attrs, "style").unwrap_or_default();
        let classes = attr_value(&attrs, "class").unwrap_or_default();
        let shading = shading_from(&attrs, &style, &classes);
        let valign = valign_from(&attrs, &style, &classes);
        cells.push(HtmlTableCell {
            header: name == "th",
            colspan: attr_usize(&attrs, "colspan").unwrap_or(1).clamp(1, 64),
            rowspan: attr_usize(&attrs, "rowspan").unwrap_or(1).clamp(1, 64),
            blocks,
            shading,
            valign,
        });
        pos = cell_close_end;
    }
    cells
}

struct Cover {
    colspan: usize,
}

struct Placement<'a> {
    cell: &'a HtmlTableCell,
    col: usize,
    colspan: usize,
    rowspan: usize,
}

fn layout_table(table: &HtmlTable) -> (usize, Vec<Vec<Placement<'_>>>, Vec<Vec<Option<Cover>>>) {
    let row_count = table.rows.len();
    let mut covers: Vec<Vec<Option<Cover>>> = Vec::with_capacity(row_count);
    covers.resize_with(row_count, Vec::new);
    let mut placements: Vec<Vec<Placement<'_>>> = Vec::with_capacity(row_count);
    placements.resize_with(row_count, Vec::new);
    let mut columns = 0usize;
    for (row_index, row) in table.rows.iter().enumerate() {
        let mut col = 0usize;
        for cell in &row.cells {
            let colspan = cell.colspan.max(1);
            let rowspan = cell.rowspan.max(1);
            loop {
                let blocked = (col..col.saturating_add(colspan)).any(|slot| {
                    covers
                        .get(row_index)
                        .and_then(|row| row.get(slot))
                        .is_some_and(|cover| cover.is_some())
                });
                if !blocked {
                    break;
                }
                col += 1;
            }
            let end_col = col.saturating_add(colspan);
            let end_row = row_index.saturating_add(rowspan).min(row_count);
            for covered_row_index in row_index..end_row {
                let covered_row = &mut covers[covered_row_index];
                if covered_row.len() < end_col {
                    covered_row.resize_with(end_col, || None);
                }
                for slot in col..end_col {
                    covered_row[slot] = Some(Cover { colspan });
                }
            }
            placements[row_index].push(Placement {
                cell,
                col,
                colspan,
                rowspan,
            });
            columns = columns.max(end_col);
            col = end_col;
        }
        if let Some(covered) = covers.get(row_index) {
            columns = columns.max(covered.len());
        }
    }
    (columns, placements, covers)
}

fn build_docx_table(table: &HtmlTable, math_index: &mut usize) -> Table {
    let (columns, placements, covers) = layout_table(table);
    let grid = resolve_grid(table, columns);
    let mut rows = Vec::with_capacity(table.rows.len());
    let mut body_row_index = 0usize;
    for (row_index, row) in table.rows.iter().enumerate() {
        let banded_row = table.banded && !row.header && body_row_index % 2 == 1;
        if !row.header {
            body_row_index += 1;
        }
        let mut row_cells = Vec::new();
        let mut col = 0usize;
        let mut placement_index = 0usize;
        while col < columns {
            if placement_index < placements[row_index].len()
                && placements[row_index][placement_index].col == col
            {
                let placement = &placements[row_index][placement_index];
                placement_index += 1;
                let mut cell = build_cell(
                    placement.cell,
                    row.header,
                    banded_row && placement.cell.shading.is_none(),
                    math_index,
                );
                if placement.colspan > 1 {
                    cell = cell.grid_span(placement.colspan);
                }
                if placement.rowspan > 1 {
                    cell = cell.vertical_merge(VMergeType::Restart);
                }
                row_cells.push(cell);
                col += placement.colspan;
                continue;
            }
            if let Some(cover) = covers
                .get(row_index)
                .and_then(|row| row.get(col))
                .and_then(|cover| cover.as_ref())
            {
                let mut cell = TableCell::new()
                    .add_paragraph(Paragraph::new())
                    .vertical_merge(VMergeType::Continue);
                if cover.colspan > 1 {
                    cell = cell.grid_span(cover.colspan);
                }
                row_cells.push(cell);
                col += cover.colspan;
                continue;
            }
            row_cells.push(TableCell::new().add_paragraph(Paragraph::new()));
            col += 1;
        }
        rows.push(TableRow::new(row_cells));
    }
    let mut docx_table = if table.borderless {
        Table::without_borders(rows)
    } else {
        Table::new(rows)
    };
    if table.minimal && !table.borderless {
        docx_table = docx_table.clear_all_border();
    }
    if !grid.is_empty() {
        docx_table = docx_table.set_grid(grid);
    }
    if let Some((width, kind)) = table.width {
        docx_table = docx_table.width(width, kind);
    }
    if table.fixed_layout {
        docx_table = docx_table.layout(TableLayoutType::Fixed);
    }
    docx_table
}

fn build_cell(
    cell: &HtmlTableCell,
    row_header: bool,
    banded_fill: bool,
    math_index: &mut usize,
) -> TableCell {
    let header = row_header || cell.header;
    let mut docx_cell = TableCell::new();
    for block in &cell.blocks {
        match block {
            HtmlBlock::Paragraphs(paragraphs) => {
                for paragraph in paragraphs {
                    let mut paragraph = paragraph.clone();
                    if header {
                        paragraph.bold = true;
                    }
                    docx_cell = docx_cell.add_paragraph(paragraph_from_data(&paragraph, math_index));
                }
            }
            HtmlBlock::Table(nested) => {
                docx_cell = docx_cell.add_table(build_docx_table(nested, math_index));
            }
            HtmlBlock::Image(alt) => {
                let label = if alt.is_empty() {
                    "[Image]".to_string()
                } else {
                    format!("[Image: {alt}]")
                };
                docx_cell = docx_cell.add_paragraph(
                    Paragraph::new().add_run(Run::new().add_text(label).italic()),
                );
            }
        }
    }
    if docx_cell.children.is_empty() {
        docx_cell = docx_cell.add_paragraph(Paragraph::new());
    }
    let fill = cell
        .shading
        .clone()
        .or_else(|| banded_fill.then(|| "F2F6FC".to_string()));
    if let Some(fill) = fill {
        if let Some(fill) = normalize_hex_color(&fill) {
            docx_cell = docx_cell.shading(Shading::new().fill(fill));
        }
    }
    if let Some(valign) = cell.valign.clone() {
        docx_cell = docx_cell.vertical_align(valign);
    }
    docx_cell
}

fn resolve_grid(table: &HtmlTable, columns: usize) -> Vec<usize> {
    if columns == 0 {
        return Vec::new();
    }
    const DEFAULT_TOTAL: usize = 9000;
    let mut grid = vec![0usize; columns];
    for (index, width) in table.grid.iter().enumerate().take(columns) {
        if *width > 0 {
            grid[index] = *width;
        }
    }
    let known: Vec<usize> = grid.iter().copied().filter(|width| *width > 0).collect();
    let fallback = if known.is_empty() {
        (DEFAULT_TOTAL / columns).max(200)
    } else {
        let average = known.iter().sum::<usize>() / known.len();
        average.max(200)
    };
    for slot in grid.iter_mut() {
        if *slot == 0 {
            *slot = fallback;
        }
    }
    grid
}

fn table_width_from(attrs: &[(String, String)], style: &str) -> Option<(usize, WidthType)> {
    if let (Some(kind), Some(value)) = (
        attr_value(attrs, "data-width-type"),
        attr_usize(attrs, "data-width"),
    ) {
        if value > 0 {
            return match kind.as_str() {
                "dxa" => Some((value, WidthType::Dxa)),
                "pct" => Some((value, WidthType::Pct)),
                _ => None,
            };
        }
    }
    let width = style_decl(style, "width")?;
    if let Some(percent) = width.strip_suffix('%') {
        let value = percent.trim().parse::<f32>().ok()?;
        if value > 0.0 {
            return Some(((value * 50.0).round() as usize, WidthType::Pct));
        }
    }
    if let Some(px) = width.strip_suffix("px") {
        let value = px.trim().parse::<f32>().ok()?;
        if value > 0.0 {
            return Some(((value * 15.0).round() as usize, WidthType::Dxa));
        }
    }
    None
}

fn col_width_from(attrs: &[(String, String)]) -> Option<usize> {
    if let Some(twips) = attr_usize(attrs, "data-twips") {
        if twips > 0 {
            return Some(twips);
        }
    }
    let style = attr_value(attrs, "style")?;
    let width = style_decl(&style, "width")?;
    if let Some(px) = width.strip_suffix("px") {
        let value = px.trim().parse::<f32>().ok()?;
        if value > 0.0 {
            return Some((value * 15.0).round() as usize);
        }
    }
    None
}

fn shading_from(
    attrs: &[(String, String)],
    style: &str,
    classes: &str,
) -> Option<String> {
    for property in ["background-color", "background"] {
        if let Some(value) = style_decl(style, property) {
            if let Some(color) = normalize_hex_color(&value) {
                return Some(color);
            }
        }
    }
    if let Some(fill) = attr_value(attrs, "bgcolor") {
        if let Some(color) = normalize_hex_color(&fill) {
            return Some(color);
        }
    }
    if classes.split_whitespace().any(|token| token == "docs-cell-shade") {
        return Some("EDF2FA".to_string());
    }
    None
}

fn valign_from(_attrs: &[(String, String)], style: &str, classes: &str) -> Option<VAlignType> {
    if classes.split_whitespace().any(|token| token == "docs-cell-valign-middle") {
        return Some(VAlignType::Center);
    }
    if classes.split_whitespace().any(|token| token == "docs-cell-valign-bottom") {
        return Some(VAlignType::Bottom);
    }
    if classes.split_whitespace().any(|token| token == "docs-cell-valign-top") {
        return Some(VAlignType::Top);
    }
    match style_decl(style, "vertical-align")?.trim().to_ascii_lowercase().as_str() {
        "middle" | "center" => Some(VAlignType::Center),
        "bottom" => Some(VAlignType::Bottom),
        "top" => Some(VAlignType::Top),
        _ => None,
    }
}

fn normalize_hex_color(raw: &str) -> Option<String> {
    let value = raw.trim().trim_matches('"').trim_matches('\'');
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() == 6 && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Some(hex.to_ascii_uppercase());
    }
    if hex.len() == 3 && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        let expanded: String = hex.chars().flat_map(|ch| [ch, ch]).collect();
        return Some(expanded.to_ascii_uppercase());
    }
    match value.to_ascii_lowercase().as_str() {
        "white" => Some("FFFFFF".to_string()),
        "black" => Some("000000".to_string()),
        "transparent" | "none" | "inherit" | "initial" => None,
        _ => None,
    }
}

fn attr_value(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

fn attr_usize(attrs: &[(String, String)], name: &str) -> Option<usize> {
    attr_value(attrs, name)?.trim().parse::<usize>().ok()
}

fn style_decl(style: &str, property: &str) -> Option<String> {
    for declaration in style.split(';') {
        if let Some((name, value)) = declaration.split_once(':') {
            if name.trim().eq_ignore_ascii_case(property) {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

fn parse_attrs(body: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'/' {
        pos += 1;
    }
    while pos < bytes.len() {
        while pos < bytes.len() && (bytes[pos].is_ascii_whitespace() || bytes[pos] == b'/') {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let name_start = pos;
        while pos < bytes.len()
            && !bytes[pos].is_ascii_whitespace()
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
        {
            pos += 1;
        }
        if name_start == pos {
            pos += 1;
            continue;
        }
        let name = body[name_start..pos].to_ascii_lowercase();
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let mut value = String::new();
        if pos < bytes.len() && bytes[pos] == b'=' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < bytes.len() && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                let quote = bytes[pos];
                pos += 1;
                let value_start = pos;
                while pos < bytes.len() && bytes[pos] != quote {
                    pos += 1;
                }
                value = body[value_start..pos].to_string();
                if pos < bytes.len() {
                    pos += 1;
                }
            } else {
                let value_start = pos;
                while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                value = body[value_start..pos].trim_end_matches('/').to_string();
            }
        }
        attrs.push((name, value));
    }
    attrs
}

fn extract_img_alt(tag: &str) -> String {
    if let Some(pos) = tag.find("alt=\"") {
        let rest = &tag[pos + 5..];
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    String::new()
}
