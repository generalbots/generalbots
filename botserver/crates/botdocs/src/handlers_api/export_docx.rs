//! Pure DOCX rendering helpers for the Docs export handlers.
//!
//! Split out of `handlers_api/export.rs` (#2452 follow-up) to keep the handler
//! file below the 450-line limit. Behaviour is unchanged: these functions only
//! turn already-redacted HTML into a DOCX package.
//!
//! #3195 — equations travel through this builder as placeholder runs and are
//! swapped for OMML after the package is packed, in document order (fragments
//! and table cells are parsed once, up front, so the order cannot drift).

use crate::math_docx::runs_with_math;
use crate::math_omml::MathBlock;
use crate::re_cache::cached_re;
use crate::storage_core::{ParagraphData, ParsedHtml};
use docx_rs::{AlignmentType, Docx, Paragraph, Run, RunFonts, Table, TableCell, TableRow};

enum HtmlBlock {
    Paragraphs(Vec<ParagraphData>),
    Table(Vec<Vec<String>>),
    Image(String),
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
        match block {
            HtmlBlock::Table(rows) => {
                docx = docx.add_table(build_docx_table(&rows, &mut math_index));
            }
            HtmlBlock::Image(alt) => {
                let label = if alt.is_empty() {
                    "[Image]".to_string()
                } else {
                    format!("[Image: {alt}]")
                };
                docx = docx
                    .add_paragraph(Paragraph::new().add_run(Run::new().add_text(label).italic()));
            }
            HtmlBlock::Paragraphs(paragraphs) => {
                for p in paragraphs {
                    docx = docx.add_paragraph(paragraph_from_data(&p, &mut math_index));
                }
            }
        }
    }

    docx = crate::storage_docx_hf::apply_docx_header_footer(docx, header, footer, page_start);

    let mut buf = std::io::Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buf)
        .map_err(|e| format!("Failed to build DOCX: {e}"))?;
    crate::math_docx::inject_math_into_docx(&buf.into_inner(), &math)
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
                    let Some(end_rel) = html[n..].find("</table>") else {
                        push_paragraphs(&mut blocks, &html[n..], math);
                        break;
                    };
                    let end = n + end_rel + "</table>".len();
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

fn parse_table_html(table: &str, math: &mut Vec<MathBlock>) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let Some(tr_re) = cached_re!(r"<tr[^>]*>(.*?)</tr>") else {
        return rows;
    };
    let Some(cell_re) = cached_re!(r"<t[dh][^>]*>(.*?)</t[dh]>") else {
        return rows;
    };

    for tr in tr_re.captures_iter(table) {
        let mut cells = Vec::new();
        for cell in cell_re.captures_iter(&tr[1]) {
            let ParsedHtml { paragraphs, math: equations } =
                crate::storage_core::parse_html_with_math(&cell[1]);
            math.extend(equations);
            let text = paragraphs
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            cells.push(text.trim().to_string());
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
    }
    rows
}

fn build_docx_table(rows: &[Vec<String>], math_index: &mut usize) -> Table {
    let doc_rows: Vec<TableRow> = rows
        .iter()
        .map(|cells| {
            let doc_cells: Vec<TableCell> = cells
                .iter()
                .map(|c| {
                    let mut paragraph = Paragraph::new();
                    for run in runs_with_math(c, math_index) {
                        paragraph = paragraph.add_run(run);
                    }
                    TableCell::new().add_paragraph(paragraph)
                })
                .collect();
            TableRow::new(doc_cells)
        })
        .collect();
    Table::new(doc_rows)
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
