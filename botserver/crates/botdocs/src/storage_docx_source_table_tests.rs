//! #3811 — the real résumé fixture is the proof that a table cell keeps one
//! block per `<w:p>`: the upload endpoint imports through `convert_docx_to_html`
//! and opening for editing goes through `load_docx_preserving`. An edit inside
//! a cell must still patch only that paragraph and leave the cell counts alone.
use super::test_support::*;
use super::*;
use docx_rs::{Docx, Paragraph, Run, Table, TableCell, TableRow};

#[tokio::test]
async fn imported_resume_cell_paragraphs_survive_an_edited_save() {
    let Some(original) = resume_fixture() else {
        return;
    };
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };

    let cells = cell_paragraph_texts(&html);
    let block_counts: Vec<usize> = cells.iter().map(Vec::len).collect();
    assert_eq!(
        block_counts.iter().filter(|count| **count == 3).count(),
        1,
        "the header cell keeps three separate paragraphs: {block_counts:?}"
    );
    assert_eq!(
        block_counts.iter().filter(|count| **count == 2).count(),
        3,
        "the three experience cells keep two separate paragraphs: {block_counts:?}"
    );
    let header_index = block_counts
        .iter()
        .position(|count| *count == 3)
        .expect("the three-paragraph cell is present");
    let header_texts = &cells[header_index];
    assert_eq!(header_texts[0], "ALEX RIVERA");
    assert!(
        header_texts[1].starts_with("AI SYSTEMS ARCHITECT"),
        "title block: {header_texts:?}"
    );
    assert!(
        header_texts[2].starts_with("alex.rivera@nexusmail.io"),
        "contact block: {header_texts:?}"
    );

    let edited_html = html.replace("HUMAN-MACHINE INTERFACES", "HUMAN-MACHINE INTERFACES EDITED");
    assert_ne!(edited_html, html, "the fixture contains the edited cell text");

    let store = MemoryStore::default();
    let doc_id = new_doc_id("resume-cells");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .expect("persist the resume");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Resume",
        &edited_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save");
    assert_eq!(
        saved.fidelity,
        DocxFidelity::Preserved,
        "the edited cell must patch, warnings: {}",
        saved.patch.warning_codes()
    );
    assert_eq!(
        saved.patch.re_emitted, 1,
        "only the edited cell paragraph is re-emitted, warnings: {}",
        saved.patch.warning_codes()
    );

    let reopened =
        crate::storage_docx::convert_docx_to_html(&saved.bytes).expect("reopen the saved package");
    let reopened_cells = cell_paragraph_texts(&reopened);
    assert_eq!(
        reopened_cells.iter().map(Vec::len).collect::<Vec<_>>(),
        block_counts,
        "no cell loses or gains a paragraph block on save"
    );
    let reopened_header = &reopened_cells[header_index];
    assert_eq!(
        reopened_header[0], "ALEX RIVERA",
        "the cell paragraph above the edit is untouched"
    );
    assert!(
        reopened_header[1].contains("HUMAN-MACHINE INTERFACES EDITED"),
        "the edit stays inside its own cell paragraph: {reopened_header:?}"
    );
    assert!(
        reopened_header[2].starts_with("alex.rivera@nexusmail.io"),
        "the cell paragraph below the edit is untouched"
    );
}

/// #3811 — opening the real résumé for editing goes through
/// `load_docx_preserving`, not through the converter used by preview/upload.
/// Edit the middle paragraph of the first affected cell, save, reopen: every
/// affected cell keeps its paragraph blocks — 3 in table 2's header cell and 2
/// in the first cell of tables 4, 5 and 6.
#[tokio::test]
async fn production_open_edit_save_reopen_keeps_the_resume_cell_counts() {
    let Some(original) = resume_fixture() else {
        return;
    };
    let Ok(imported) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    let before = table_cell_paragraph_counts(&imported);
    assert_eq!(before.len(), 7, "the fixture has seven tables: {before:?}");
    assert_eq!(
        before[1],
        vec![3],
        "table 2's header cell keeps three paragraphs: {before:?}"
    );
    for table in [3, 4, 5] {
        assert_eq!(
            before[table],
            vec![2, 1],
            "table {} starts with a two-paragraph cell: {before:?}",
            table + 1
        );
    }

    let opened = crate::ooxml::load_docx_preserving(&original).expect("open for editing");
    let inline: Vec<String> = opened.paragraphs.iter().map(|p| p.html.clone()).collect();
    let html = crate::storage_core::paragraphs_inner_html_to_html(&inline);
    let model = crate::storage_core::html_to_paragraphs(&html);

    // Edit the MIDDLE paragraph of the three-paragraph header cell.
    let middle = model
        .iter()
        .position(|text| text.contains("HUMAN-MACHINE INTERFACES"))
        .expect("the header paragraph is in the editor model");
    assert_eq!(
        model[middle - 1], "ALEX RIVERA",
        "the edited paragraph keeps its neighbour above"
    );
    assert!(
        model[middle + 1].starts_with("alex.rivera@nexusmail.io"),
        "the edited paragraph keeps its neighbour below: {:?}",
        model[middle + 1]
    );
    let edited_html = html.replace(
        "HUMAN-MACHINE INTERFACES",
        "HUMAN-MACHINE INTERFACES EDITED",
    );
    assert_ne!(edited_html, html, "the fixture contains the edited cell text");
    assert_eq!(
        crate::storage_core::html_to_paragraphs(&edited_html).len(),
        model.len(),
        "the edit changes one paragraph, it does not add or drop one"
    );

    let store = MemoryStore::default();
    let doc_id = new_doc_id("resume-open-edit");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .expect("persist the resume");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Resume",
        &edited_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save");
    assert!(
        saved.patch.warnings.is_empty(),
        "the edit must apply without refusing: {}",
        saved.patch.warning_codes()
    );
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert_eq!(
        saved.patch.re_emitted, 1,
        "only the edited cell paragraph is re-emitted, warnings: {}",
        saved.patch.warning_codes()
    );
    assert_eq!(
        saved.patch.preserved + saved.patch.re_emitted,
        model.len(),
        "every opened paragraph is accounted for"
    );

    let reopened =
        crate::storage_docx::convert_docx_to_html(&saved.bytes).expect("reopen the saved package");
    let after = table_cell_paragraph_counts(&reopened);
    assert_eq!(
        after, before,
        "no cell gains or loses a paragraph block on save: {after:?}"
    );
    assert_eq!(after[1], vec![3], "table 2 still has three: {after:?}");
    for table in [3, 4, 5] {
        assert_eq!(
            after[table],
            vec![2, 1],
            "table {} still starts with two: {after:?}",
            table + 1
        );
    }

    let reopened_cells = cell_paragraph_texts(&reopened);
    let header = reopened_cells
        .iter()
        .find(|cell| cell.len() == 3)
        .expect("the reopened header cell keeps three paragraphs");
    assert_eq!(
        header[0], "ALEX RIVERA",
        "the paragraph above the edit is untouched"
    );
    assert!(
        header[1].contains("HUMAN-MACHINE INTERFACES EDITED"),
        "the edit stays inside its own cell paragraph: {header:?}"
    );
    assert!(
        header[2].starts_with("alex.rivera@nexusmail.io"),
        "the paragraph below the edit is untouched: {header:?}"
    );

    // Opening the saved file again on the editing path sees the same edit.
    let reopened_open =
        crate::ooxml::load_docx_preserving(&saved.bytes).expect("reopen for editing");
    let reopened_inline: Vec<String> = reopened_open
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.html.clone())
        .collect();
    let reopened_model = crate::storage_core::html_to_paragraphs(
        &crate::storage_core::paragraphs_inner_html_to_html(&reopened_inline),
    );
    let edited_at = reopened_model
        .iter()
        .position(|text| text.contains("HUMAN-MACHINE INTERFACES EDITED"))
        .expect("the saved paragraph reopens on the editing path");
    assert_eq!(reopened_model[edited_at - 1], "ALEX RIVERA");
    assert!(reopened_model[edited_at + 1].starts_with("alex.rivera@nexusmail.io"));
}

fn styled_table_docx() -> Vec<u8> {
    fn cell(text: &str) -> TableCell {
        TableCell::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)))
    }
    let table = Table::new(vec![
        TableRow::new(vec![cell("Header"), cell("Value")]),
        TableRow::new(vec![cell("Row"), cell("kept")]),
        TableRow::new(vec![TableCell::new().add_paragraph(Paragraph::new())]),
    ])
    .style("TableGrid");
    let docx = Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("Before")))
        .add_table(table)
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("After")));
    let mut buffer = std::io::Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buffer)
        .expect("pack the styled table fixture");
    buffer.into_inner()
}

/// #4210 — a table style and empty row survive an untouched save and a cell
/// text edit; neither is silently dropped or rebuilt away.
#[tokio::test]
async fn table_style_and_empty_row_survive_an_edited_save() -> Result<(), String> {
    let original = styled_table_docx();
    let html = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    assert!(
        html.contains(r#"data-docx-tbl-style="TableGrid""#),
        "the source table style is carried into the HTML model: {html}"
    );
    assert_eq!(html.matches("<tr>").count(), 3, "empty row imported: {html}");

    let store = MemoryStore::default();
    let doc_id = new_doc_id("styled-table");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .map_err(|error| format!("persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    let untouched = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &html,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("untouched save: {error}"))?;
    assert_eq!(untouched.bytes, original, "untouched save returns the source package");

    let edited_html = html.replace("kept", "kept edited");
    assert_ne!(edited_html, html, "the fixture contains the edited cell text");
    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &edited_html,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("edited save: {error}"))?;
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(
        saved.patch.warnings.is_empty(),
        "the cell edit must preserve the table: {}",
        saved.patch.warning_codes()
    );

    let xml = document_xml(&saved.bytes);
    assert!(xml.contains("kept edited"), "the edit landed in its cell");
    assert!(
        xml.contains("<w:tblPr>") && xml.contains("w:tblStyle") && xml.contains("TableGrid"),
        "tblPr/tblStyle must survive the save: {xml}"
    );
    assert_eq!(xml.matches("<w:tr>").count(), 3, "the empty row survives: {xml}");
    assert_eq!(
        xml.matches("<w:tc>").count(),
        document_xml(&original).matches("<w:tc>").count(),
        "no cell is dropped or added: {xml}"
    );
    Ok(())
}

/// #4210/#4207 — table style patches in place; row structure edits refuse.
#[tokio::test]
async fn edited_table_style_patches_and_empty_rows_refuse() -> Result<(), String> {
    let original = styled_table_docx();
    let html = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    let empty_row = html
        .split("<tr>")
        .skip(1)
        .map(|row| format!("<tr>{row}"))
        .find(|row| row.contains("<p><br></p>"))
        .and_then(|row| row.find("</tr>").map(|end| row[..end + "</tr>".len()].to_string()))
        .ok_or_else(|| format!("the fixture has an empty row: {html}"))?;

    let store = MemoryStore::default();
    let doc_id = new_doc_id("table-edits");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .map_err(|error| format!("persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    let style_edit = html.replace(
        "<table ",
        r#"<table class="docs-table docs-tbl-style-grid" "#,
    );
    assert_ne!(style_edit, html);
    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &style_edit,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("style edit: {error}"))?;
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(
        saved.patch.warnings.is_empty(),
        "style edit must patch: {}",
        saved.patch.warning_codes()
    );
    let saved_xml = document_xml(&saved.bytes);
    assert!(saved_xml.contains("<w:tblBorders>"), "borders written: {saved_xml}");
    assert!(saved_xml.contains("TableGrid"), "existing style kept");

    let removed_row = html
        .replace(&empty_row, "")
        .replace("After", "After edited");
    assert_ne!(removed_row, html);
    let added_row = html.replace("</table>", &format!("{empty_row}</table>"));
    assert_ne!(added_row, html);
    for content in [removed_row.as_str(), added_row.as_str()] {
        match bytes_with_fidelity_from(
            &store,
            "carol",
            &doc_id,
            "Table",
            content,
            DocxRegenerate::Refuse,
        )
        .await
        {
            Err(DocxSourceError::Refused(report)) => {
                assert_eq!(report.warning_codes(), "table_structure_change");
                assert!(report.is_refused());
            }
            Err(other) => return Err(format!("unexpected refusal: {other}")),
            Ok(_) => return Err("row structure edit must be refused".to_string()),
        }
        assert_eq!(store.bytes(&docx_path("carol", &doc_id)), Some(original.clone()));
    }
    Ok(())
}

fn blank_cell_storage_docx() -> Result<Vec<u8>, String> {
    let document_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#,
        r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p>"#,
        r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/>"#,
        r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
        r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="112233"/></w:tblBorders></w:tblPr>"#,
        r#"<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>"#,
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>"#,
        r#"<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>"#,
        r#"<w:shd w:val="clear" w:color="auto" w:fill="FCE4D6"/></w:tcPr>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="CellQuote"/></w:pPr></w:p></w:tc>"#,
        r#"</w:tr>"#,
        r#"<w:tr>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t>Sibling</w:t></w:r></w:p></w:tc>"#,
        r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>"#,
        r#"<w:p><w:r><w:t>Other</w:t></w:r></w:p></w:tc>"#,
        r#"</w:tr></w:tbl>"#,
        r#"<w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
        r#"</w:body></w:document>"#
    );
    let seed = Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("seed")))
        .build();
    let mut buffer = std::io::Cursor::new(Vec::new());
    seed.pack(&mut buffer)
        .map_err(|error| format!("pack seed: {error}"))?;
    let seed = buffer.into_inner();
    crate::package_zip::rewrite_package(
        &seed,
        &[crate::docx_patch::DOCUMENT_PART],
        |name, _content| {
            if name == crate::docx_patch::DOCUMENT_PART {
                Ok(Some(document_xml.as_bytes().to_vec()))
            } else {
                Ok(None)
            }
        },
    )
    .map_err(|error| format!("rewrite package: {error}"))
}

/// #4679 — blank cell -> text -> blank survives two storage reopen/save
/// cycles while preserving cell/table/paragraph style and sibling cells.
#[tokio::test]
async fn blank_table_cell_roundtrips_through_storage_blank_text_blank() -> Result<(), String> {
    let original = blank_cell_storage_docx()?;
    let baseline = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    assert_eq!(
        baseline.matches("<p><br></p>").count(),
        1,
        "fixture has one blank cell paragraph: {baseline}"
    );
    let typed_html = baseline.replace("<p><br></p>", "<p>Typed storage text</p>");
    assert_ne!(typed_html, baseline);

    let store = MemoryStore::default();
    let doc_id = new_doc_id("blank-cell");
    persist_original_to(&store, "carol", &doc_id, &original, &baseline)
        .await
        .map_err(|error| format!("persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Blank cell",
        &typed_html,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("blank->text save: {error}"))?;
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(saved.patch.warnings.is_empty(), "{}", saved.patch.warning_codes());
    assert_eq!(saved.patch.re_emitted, 1);
    let saved_xml = document_xml(&saved.bytes);
    let original_xml = document_xml(&original);
    assert!(saved_xml.contains("<w:t>Typed storage text</w:t>"), "{saved_xml}");
    assert!(
        saved_xml.contains(
            r#"<w:p><w:pPr><w:pStyle w:val="CellQuote"/></w:pPr><w:r><w:t>Typed storage text</w:t></w:r></w:p>"#
        ),
        "{saved_xml}"
    );
    for preserved in [
        r#"w:fill="FCE4D6""#,
        "<w:tblBorders>",
        "TableGrid",
        r#"<w:gridCol w:w="3000"/><w:gridCol w:w="3000"/>"#,
        "<w:t>Sibling</w:t>",
        "<w:t>Other</w:t>",
    ] {
        assert!(saved_xml.contains(preserved), "lost {preserved}: {saved_xml}");
    }
    assert_eq!(
        saved_xml.matches("<w:tr>").count(),
        original_xml.matches("<w:tr>").count()
    );
    assert_eq!(
        saved_xml.matches("<w:tc>").count(),
        original_xml.matches("<w:tc>").count()
    );

    let reopened_html = crate::storage_docx::convert_docx_to_html(&saved.bytes)
        .map_err(|error| format!("reopen: {error}"))?;
    assert!(reopened_html.contains("Typed storage text"));

    // Reopen from storage: persist the saved package as the new source before
    // clearing the cell back to blank.
    persist_original_to(&store, "carol", &doc_id, &saved.bytes, &reopened_html)
        .await
        .map_err(|error| format!("re-persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;
    let cleared_html = reopened_html.replace("<p>Typed storage text</p>", "<p><br></p>");
    assert_ne!(cleared_html, reopened_html);
    let blanked = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Blank cell",
        &cleared_html,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("text->blank save: {error}"))?;
    assert_eq!(blanked.fidelity, DocxFidelity::Preserved);
    assert!(blanked.patch.warnings.is_empty(), "{}", blanked.patch.warning_codes());
    let blanked_xml = document_xml(&blanked.bytes);
    assert!(!blanked_xml.contains("Typed storage text"), "{blanked_xml}");
    for preserved in [
        r#"<w:p><w:pPr><w:pStyle w:val="CellQuote"/></w:pPr></w:p>"#,
        r#"w:fill="FCE4D6""#,
        "<w:tblBorders>",
        "TableGrid",
        r#"<w:gridCol w:w="3000"/><w:gridCol w:w="3000"/>"#,
        "<w:t>Sibling</w:t>",
        "<w:t>Other</w:t>",
    ] {
        assert!(blanked_xml.contains(preserved), "lost {preserved}: {blanked_xml}");
    }
    assert_eq!(
        blanked_xml.matches("<w:tr>").count(),
        original_xml.matches("<w:tr>").count()
    );
    assert_eq!(
        blanked_xml.matches("<w:tc>").count(),
        original_xml.matches("<w:tc>").count()
    );
    assert_eq!(
        blanked_xml.matches("<w:p").count(),
        original_xml.matches("<w:p").count()
    );
    let final_html = crate::storage_docx::convert_docx_to_html(&blanked.bytes)
        .map_err(|error| format!("reopen blank: {error}"))?;
    assert!(final_html.contains("<p><br></p>"), "{final_html}");
    Ok(())
}

/// Paragraph count of every `<td>` of every table, in document order.
fn table_cell_paragraph_counts(html: &str) -> Vec<Vec<usize>> {
    html.split("<table")
        .skip(1)
        .map(|table| {
            table
                .split("</table>")
                .next()
                .unwrap_or_default()
                .split("<td")
                .skip(1)
                .map(|cell| {
                    cell.split("</td>")
                        .next()
                        .unwrap_or_default()
                        .matches("<p>")
                        .count()
                })
                .collect()
        })
        .collect()
}

/// Text of every `<p>` block of every table cell, in document order.
fn cell_paragraph_texts(html: &str) -> Vec<Vec<String>> {
    html.split("<td")
        .skip(1)
        .map(|cell| {
            cell.split("</td>")
                .next()
                .unwrap_or_default()
                .split("<p>")
                .skip(1)
                .map(|block| block.split("</p>").next().unwrap_or_default())
                .map(crate::storage_core::strip_html)
                .collect()
        })
        .collect()
}
