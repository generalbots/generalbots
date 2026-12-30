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

/// #4210 — new files/regeneration emit a native Word table with the authored
/// grid, colspan/rowspan merges and one Word paragraph per cell paragraph,
/// instead of flattening the table into body paragraphs.
#[test]
fn new_docx_export_emits_native_table_with_paragraphs_and_spans() -> Result<(), String> {
    let html = concat!(
        "<p>Before</p>",
        "<table class=\"docs-table docs-tbl-style-grid\">",
        "<colgroup><col data-twips=\"2000\" style=\"width:133px\">",
        "<col data-twips=\"4000\" style=\"width:267px\"></colgroup>",
        "<thead><tr><th>Header A</th><th>Header B</th></tr></thead>",
        "<tbody>",
        "<tr><td><p>First paragraph</p><p>Second paragraph</p></td>",
        "<td rowspan=\"2\"><p>Tall</p></td></tr>",
        "<tr><td><p>Row two</p></td></tr>",
        "<tr><td colspan=\"2\"><p>Wide footer</p></td></tr>",
        "</tbody></table>",
        "<p>After</p>"
    );
    let bytes = convert_html_to_docx("Report", html).map_err(|error| format!("export: {error}"))?;
    let xml = crate::ooxml::main_document_xml(&bytes)
        .map_err(|error| format!("document xml: {error}"))?;

    assert!(xml.contains("<w:tbl>"), "table is a native Word table: {xml}");
    assert!(xml.contains("<w:gridCol w:w=\"2000\""), "authored colgroup width kept: {xml}");
    assert!(xml.contains("<w:gridCol w:w=\"4000\""), "second grid column kept: {xml}");
    assert!(xml.contains("<w:gridSpan w:val=\"2\""), "colspan became gridSpan: {xml}");
    assert!(xml.contains("<w:vMerge w:val=\"restart\""), "rowspan start kept: {xml}");
    assert!(xml.contains("<w:vMerge w:val=\"continue\""), "rowspan continuation emitted: {xml}");

    let opened = crate::ooxml::load_docx_preserving(&bytes).map_err(|error| format!("open: {error}"))?;
    let paragraphs: Vec<&str> = opened
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.as_str())
        .collect();
    for expected in [
        "Before",
        "Header A",
        "First paragraph",
        "Second paragraph",
        "Tall",
        "Row two",
        "Wide footer",
        "After",
    ] {
        assert!(
            paragraphs.contains(&expected),
            "missing paragraph `{expected}` in {paragraphs:?}"
        );
    }
    assert!(
        !paragraphs.iter().any(|text| text.contains("First paragraphSecond paragraph")),
        "cell paragraphs must not be concatenated: {paragraphs:?}"
    );

    let reopened = convert_docx_to_html(&bytes).map_err(|error| format!("reopen: {error}"))?;
    assert!(reopened.contains("<table"), "reopened package has a table: {reopened}");
    assert!(reopened.contains("data-grid=\"2000 4000\""), "grid round-trips: {reopened}");
    assert!(reopened.contains("colspan=\"2\""), "gridSpan round-trips: {reopened}");
    assert!(reopened.contains("rowspan=\"2\""), "vMerge round-trips: {reopened}");
    Ok(())
}

#[test]
fn new_docx_export_keeps_plain_table_borderless_and_table_text_out_of_body() -> Result<(), String> {
    let html = concat!(
        "<p>Before</p>",
        "<table class=\"docs-table docs-tbl-style-plain\" data-docs-tbl-borders=\"0\">",
        "<tbody><tr><td>Plain cell</td><td>Second cell</td></tr></tbody></table>",
        "<p>After</p>"
    );
    let bytes = convert_html_to_docx("Plain", html).map_err(|error| format!("export: {error}"))?;
    let xml = crate::ooxml::main_document_xml(&bytes)
        .map_err(|error| format!("document xml: {error}"))?;
    assert!(xml.contains("<w:tbl>"), "native table emitted");
    assert!(xml.contains("Plain cell") && xml.contains("Second cell"));
    assert!(
        !xml.contains(r#"w:val="single""#),
        "plain table must not print cell borders: {xml}"
    );
    Ok(())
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

/// Opening a DOCX for editing goes through `load_docx_preserving`, not through
/// the converter used by preview/upload. The three paragraphs of one résumé cell
/// must stay three model paragraphs on that path too, and an untouched save must
/// leave the package byte-identical.
#[test]
fn production_open_path_keeps_three_cell_paragraphs() -> Result<(), String> {
    let original = cell_docx(&[
        "Principal AI Architect",
        "HELIX DYNAMICS 2021 - PRESENT",
        "Led the platform team",
    ]);
    let opened =
        crate::ooxml::load_docx_preserving(&original).map_err(|error| format!("open: {error}"))?;
    let inline: Vec<String> = opened.paragraphs.iter().map(|p| p.html.clone()).collect();
    let html = crate::storage_core::paragraphs_inner_html_to_html(&inline);
    let model = crate::storage_core::html_to_paragraphs(&html);

    assert_eq!(
        model,
        vec![
            "Experience".to_string(),
            "Principal AI Architect".to_string(),
            "HELIX DYNAMICS 2021 - PRESENT".to_string(),
            "Led the platform team".to_string(),
            "Education".to_string(),
        ],
        "the editor model keeps one paragraph per `w:p`, cell included: {html}"
    );

    let outcome = crate::docx_patch::patch_docx(&original, &model)
        .map_err(|error| error.code().to_string())?;
    assert_eq!(
        (outcome.report.preserved, outcome.report.re_emitted),
        (5, 0),
        "opening and saving without an edit rewrites nothing"
    );
    assert_eq!(
        outcome.bytes.as_deref(),
        Some(original.as_slice()),
        "an untouched open/save hands back the original package"
    );
    Ok(())
}

/// A `<w:br/>` inside a cell paragraph has no `w:t` text. The open path used to
/// concatenate the words around it ("Line oneLine two") and the save then saw a
/// changed paragraph. It must stay one paragraph that keeps its line break.
#[test]
fn production_open_path_keeps_a_cell_line_break() -> Result<(), String> {
    let cell = TableCell::new().add_paragraph(
        Paragraph::new().add_run(
            Run::new()
                .add_text("Line one")
                .add_break(BreakType::TextWrapping)
                .add_text("Line two"),
        ),
    );
    let table = Table::new(vec![TableRow::new(vec![cell])]);
    let original = pack(
        Docx::new()
            .add_paragraph(body_paragraph("Experience"))
            .add_table(table)
            .add_paragraph(body_paragraph("Education")),
    );

    let opened =
        crate::ooxml::load_docx_preserving(&original).map_err(|error| format!("open: {error}"))?;
    let cell_paragraph = opened
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.html.contains("Line one"))
        .ok_or_else(|| "the cell paragraph is imported".to_string())?;
    assert_eq!(
        cell_paragraph.html, "Line one<br>Line two",
        "the explicit line break keeps its place inside the paragraph"
    );

    let inline: Vec<String> = opened.paragraphs.iter().map(|p| p.html.clone()).collect();
    let model = crate::storage_core::html_to_paragraphs(
        &crate::storage_core::paragraphs_inner_html_to_html(&inline),
    );
    assert!(
        model.iter().any(|text| text == "Line one\nLine two"),
        "the break is one paragraph, not two: {model:?}"
    );
    assert!(
        !model.iter().any(|text| text.contains("Line oneLine two")),
        "the words around the break are not concatenated: {model:?}"
    );

    let outcome = crate::docx_patch::patch_docx(&original, &model)
        .map_err(|error| error.code().to_string())?;
    assert_eq!(
        outcome.report.re_emitted, 0,
        "a paragraph with a line break is not treated as dirty"
    );
    assert_eq!(
        outcome.bytes.as_deref(),
        Some(original.as_slice()),
        "the untouched package is returned byte for byte"
    );
    Ok(())
}

/// #4210 — a downloaded Word file built from an authored table opens through
/// the native editor, round-trips a cell edit, and undoes that edit without a
/// Word repair prompt (the package is valid OOXML and reopens cleanly).
#[test]
fn downloaded_word_output_opens_in_native_editor_without_repair_prompt_and_undoes_edits() -> Result<(), String> {
    let html = concat!(
        "<p>Before</p>",
        "<table class=\"docs-table docs-tbl-style-grid\">",
        "<colgroup><col data-twips=\"3000\" style=\"width:200px\">",
        "<col data-twips=\"3000\" style=\"width:200px\"></colgroup>",
        "<tbody>",
        "<tr><td><p>Header</p><p>Second line</p></td><td><p>kept</p></td></tr>",
        "<tr><td colspan=\"2\"><p>Wide footer</p></td></tr>",
        "</tbody></table>",
        "<p>After</p>"
    );
    let downloaded = convert_html_to_docx("Report", html)
        .map_err(|error| format!("downloaded export: {error}"))?;
    docx_rs::read_docx(&downloaded)
        .map_err(|error| format!("Word parser would repair the download: {error}"))?;
    let xml = crate::ooxml::main_document_xml(&downloaded)
        .map_err(|error| format!("downloaded document.xml: {error}"))?;
    assert!(xml.contains("<w:tbl>"), "native Word table in download: {xml}");
    assert!(xml.contains("<w:tblGrid>"), "table grid in download: {xml}");
    assert!(xml.contains("<w:gridSpan"), "colspan in download: {xml}");
    assert!(xml.contains("Header") && xml.contains("Second line") && xml.contains("kept"), "{xml}");
    assert!(
        !xml.to_ascii_lowercase().contains("<w:repair"),
        "no repair marker is emitted: {xml}"
    );

    let opened = crate::ooxml::load_docx_preserving(&downloaded)
        .map_err(|error| format!("native editor open: {error}"))?;
    assert!(opened.html.contains("<table") && opened.html.contains("Second line"), "{}", opened.html);
    let editor_html = convert_docx_to_html(&downloaded)
        .map_err(|error| format!("reopen editor html: {error}"))?;
    let edited = editor_html.replace("kept", "kept edited");
    let edited_model = crate::storage_core::html_to_paragraphs(&edited);
    let patched = crate::docx_patch::patch_docx_with_content(&downloaded, &edited_model, &edited)
        .map_err(|error| error.code().to_string())?;
    let patched_bytes = patched.bytes.ok_or_else(|| format!("edit refused: {}", patched.report.warning_codes()))?;
    let patched_xml = crate::ooxml::main_document_xml(&patched_bytes)
        .map_err(|error| format!("patched download xml: {error}"))?;
    assert!(patched_xml.contains("kept edited") && patched_xml.contains("<w:tbl>"), "{patched_xml}");

    let original_model = crate::storage_core::html_to_paragraphs(&editor_html);
    let undone = crate::docx_patch::patch_docx_with_content(&patched_bytes, &original_model, &editor_html)
        .map_err(|error| error.code().to_string())?;
    let undone_bytes = undone.bytes.ok_or_else(|| format!("undo refused: {}", undone.report.warning_codes()))?;
    let undone_xml = crate::ooxml::main_document_xml(&undone_bytes)
        .map_err(|error| format!("undone download xml: {error}"))?;
    assert!(undone_xml.contains("kept") && !undone_xml.contains("kept edited"), "{undone_xml}");
    assert!(undone_xml.contains("<w:tbl>") && undone_xml.contains("<w:gridSpan"), "{undone_xml}");
    docx_rs::read_docx(&undone_bytes)
        .map_err(|error| format!("undone download needs repair: {error}"))?;
    Ok(())
}

/// #4203/#4206 — importing a coloured Word run keeps that colour in the
/// editor HTML so a later rebuild can write it back instead of flattening it.
#[test]
fn imported_docx_keeps_run_color_in_editor_html() -> Result<(), String> {
    let docx = Docx::new().add_paragraph(
        Paragraph::new().add_run(
            Run::new()
                .add_text("Keep red bold")
                .color("CC0000")
                .bold(),
        ),
    );
    let bytes = pack(docx);
    let html = convert_docx_to_html(&bytes).map_err(|error| format!("import: {error}"))?;
    assert!(
        html.to_ascii_lowercase().contains("color:#cc0000"),
        "run colour must survive import into the editor HTML: {html}"
    );
    Ok(())
}

/// #4203/#4206 — a lower-fidelity rebuild from the editor model still keeps
/// the retained OOXML table style id, repeated header row, cell borders,
/// shading and inline run colour, and encodes preset header/banding paint.
#[test]
fn rebuilt_table_keeps_retained_style_header_borders_and_colors() -> Result<(), String> {
    let retained = concat!(
        "<p><strong style=\"color:#cc0000;font-weight:700\">Keep red bold</strong>",
        " <em>Italic</em></p>",
        "<table class=\"docs-table\" data-docx-tbl-style=\"WaveAccent4203\" ",
        "data-docx-table-style=\"WaveAccent4203\" data-docs-tbl-repeat=\"1\" ",
        "data-docx-direct=\"style width\">",
        "<thead><tr data-tbl-header=\"1\">",
        "<th data-tbl-header=\"1\" style=\"border-top:2px solid #FF0000;",
        "background-color:#F4B183;\">Item</th></tr></thead>",
        "<tbody><tr><td style=\"border-top:2px solid #FF0000;",
        "background-color:#F2F6FC;\"><p>Apple</p></td></tr></tbody></table>"
    );
    let bytes = convert_html_to_docx("Report", retained)
        .map_err(|error| format!("rebuild retained table: {error}"))?;
    let xml = crate::ooxml::main_document_xml(&bytes)
        .map_err(|error| format!("retained table xml: {error}"))?;
    docx_rs::read_docx(&bytes)
        .map_err(|error| format!("rebuilt table needs Word repair: {error}"))?;
    assert!(xml.contains("w:tblStyle") && xml.contains("WaveAccent4203"), "{xml}");
    assert!(xml.contains("w:tblHeader"), "header row repeats: {xml}");
    assert!(xml.contains("w:tcBorders") && xml.contains("FF0000"), "cell border kept: {xml}");
    assert!(xml.contains("F4B183") && xml.contains("F2F6FC"), "cell shading kept: {xml}");
    assert!(xml.contains("CC0000"), "red inline run colour kept: {xml}");

    let dark = concat!(
        "<table class=\"docs-table docs-tbl-style-dark docs-tbl-banded\" ",
        "data-docs-tbl-style=\"dark\" data-docs-tbl-banded=\"1\">",
        "<thead><tr><th>Header</th></tr></thead>",
        "<tbody><tr><td>One</td></tr><tr><td>Two</td></tr></tbody></table>"
    );
    let dark_bytes = convert_html_to_docx("Dark", dark)
        .map_err(|error| format!("rebuild dark table: {error}"))?;
    let dark_xml = crate::ooxml::main_document_xml(&dark_bytes)
        .map_err(|error| format!("dark table xml: {error}"))?;
    assert!(dark_xml.contains("w:tblHeader"), "dark header repeats: {dark_xml}");
    assert!(dark_xml.contains("2C2C2C"), "dark preset header fill encoded: {dark_xml}");
    assert!(dark_xml.contains("F1F5F9"), "dark preset banding encoded: {dark_xml}");
    Ok(())
}
