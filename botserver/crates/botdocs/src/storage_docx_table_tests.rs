//! #3811 — every `<w:p>` inside a table cell is its own paragraph block.
//!
//! A résumé cell holding a job title, dates and a description used to lose its
//! boundaries on import: the converter appended the runs of all three
//! paragraphs straight into one `<td>`, so the editor saw a single concatenated
//! paragraph. These tests build a synthetic cell, assert the blocks survive
//! import, and assert an edit round-trips through the patch without merging the
//! neighbouring paragraphs.

use super::*;
use docx_rs::{BreakType, Docx, Paragraph, Run, Table, TableCell, TableRow};

fn pack(docx: Docx) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buffer)
        .expect("pack the fixture DOCX");
    buffer.into_inner()
}

fn body_paragraph(text: &str) -> Paragraph {
    Paragraph::new().add_run(Run::new().add_text(text))
}

/// One table whose only cell holds `paragraphs`, surrounded by body text.
fn cell_docx(paragraphs: &[&str]) -> Vec<u8> {
    let mut cell = TableCell::new();
    for text in paragraphs {
        cell = cell.add_paragraph(body_paragraph(text));
    }
    let table = Table::new(vec![TableRow::new(vec![cell])]);
    pack(Docx::new()
        .add_paragraph(body_paragraph("Experience"))
        .add_table(table)
        .add_paragraph(body_paragraph("Education")))
}

/// The markup of the single table cell in these fixtures.
fn cell_html(html: &str) -> &str {
    let start = html.find("<td").expect("the import keeps the table cell");
    let end = html[start..].find("</td>").expect("the cell is closed");
    &html[start..start + end]
}

#[test]
fn cell_paragraphs_stay_separate_blocks_on_import() {
    let paragraphs = [
        "Principal AI Architect",
        "HELIX DYNAMICS 2021 - PRESENT",
        "Led the platform team",
    ];
    let html = convert_docx_to_html(&cell_docx(&paragraphs)).expect("import the fixture");
    let cell = cell_html(&html);

    for text in paragraphs {
        assert!(
            cell.contains(&format!("<p>{text}</p>")),
            "cell keeps `{text}` as its own block: {cell}"
        );
    }
    assert_eq!(
        cell.matches("<p>").count(),
        3,
        "one block per cell paragraph: {cell}"
    );
    assert!(
        !cell.contains("ArchitectHELIX"),
        "paragraphs must not be concatenated: {cell}"
    );
    assert!(
        html.contains("<table") && html.contains("</table>"),
        "the table structure is kept: {html}"
    );
}

#[test]
fn empty_and_wrapped_lines_keep_their_cell_blocks() {
    let cell = TableCell::new()
        .add_paragraph(body_paragraph("Before"))
        .add_paragraph(Paragraph::new())
        .add_paragraph(
            Paragraph::new().add_run(
                Run::new()
                    .add_text("Line one")
                    .add_break(BreakType::TextWrapping)
                    .add_text("Line two"),
            ),
        );
    let table = Table::new(vec![TableRow::new(vec![cell])]);
    let docx = Docx::new()
        .add_paragraph(body_paragraph("Experience"))
        .add_table(table)
        .add_paragraph(body_paragraph("Education"));

    let html = convert_docx_to_html(&pack(docx)).expect("import the fixture");
    let cell = cell_html(&html);

    assert_eq!(
        cell.matches("<p>").count(),
        3,
        "the empty paragraph keeps a block and the line break stays inside one: {cell}"
    );
    assert!(cell.contains("<p><br></p>"), "empty block: {cell}");
    assert!(
        cell.contains("<p>Line one<br>Line two</p>"),
        "an explicit line break is one block, not two paragraphs: {cell}"
    );
}

#[test]
fn an_edited_cell_paragraph_round_trips_without_merging() -> Result<(), String> {
    let original = cell_docx(&["Job title", "2020 - 2024", "Led the platform team"]);
    let html = convert_docx_to_html(&original).map_err(|error| format!("import: {error}"))?;
    let mut model = crate::storage_core::html_to_paragraphs(&html);
    assert_eq!(
        model,
        vec![
            "Experience".to_string(),
            "Job title".to_string(),
            "2020 - 2024".to_string(),
            "Led the platform team".to_string(),
            "Education".to_string(),
        ],
        "one model paragraph per `w:p`, cell paragraphs included"
    );

    model[2] = "2021 - 2025".to_string();
    let outcome = crate::docx_patch::patch_docx(&original, &model)
        .map_err(|error| format!("patch: {}", error.code()))?;
    assert!(
        outcome.report.warnings.is_empty(),
        "the edit must apply without refusing: {}",
        outcome.report.warning_codes()
    );
    assert_eq!(
        (outcome.report.preserved, outcome.report.re_emitted),
        (4, 1),
        "only the edited cell paragraph is re-emitted"
    );
    let bytes = outcome
        .bytes
        .ok_or_else(|| "the edited document must be patched".to_string())?;

    let reopened = convert_docx_to_html(&bytes).map_err(|error| format!("reopen: {error}"))?;
    let cell = cell_html(&reopened);
    assert_eq!(
        cell.matches("<p>").count(),
        3,
        "the cell keeps its three paragraphs after the save: {cell}"
    );
    assert!(cell.contains("<p>Job title</p>"), "first paragraph: {cell}");
    assert!(
        cell.contains("<p>2021 - 2025</p>"),
        "the edited paragraph stays on its own: {cell}"
    );
    assert!(
        cell.contains("<p>Led the platform team</p>"),
        "the next paragraph is not merged into the edit: {cell}"
    );
    assert_eq!(
        crate::storage_core::html_to_paragraphs(&reopened),
        model,
        "reopening yields exactly the edited paragraph list"
    );
    Ok(())
}
