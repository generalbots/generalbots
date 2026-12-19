//! #4210 — offline verification of table save, undo, native editor and
//! downloaded Word output. Every fixture is synthetic and deterministic.
use super::test_support::*;
use super::*;
use docx_rs::{Docx, Paragraph, Run, Table, TableCell, TableRow};

fn styled_table_docx() -> Result<Vec<u8>, String> {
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
        .map_err(|error| format!("pack the styled table fixture: {error}"))?;
    Ok(buffer.into_inner())
}

/// #4210 — the native editor opens the package through `load_docx_preserving`,
/// edits one cell, saves, then undoes that edit. The document.xml table style,
/// empty row and cell count survive both saves and the undone text is written
/// back instead of keeping the stale edit.
#[tokio::test]
async fn native_editor_undo_of_a_table_cell_edit_keeps_table_in_document_xml() -> Result<(), String> {
    let original = styled_table_docx()?;
    let opened = crate::ooxml::load_docx_preserving(&original)
        .map_err(|error| format!("open native editor model: {error}"))?;
    let original_html = opened.html;
    assert!(
        original_html.contains("<table") && original_html.contains("TableGrid"),
        "the native editor model carries the table and its style: {original_html}"
    );
    let edited_html = original_html.replace("kept", "kept edited");
    assert_ne!(edited_html, original_html, "the fixture contains the cell text");

    let store = MemoryStore::default();
    let doc_id = new_doc_id("table-undo");
    persist_original_to(&store, "carol", &doc_id, &original, &original_html)
        .await
        .map_err(|error| format!("persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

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
    assert!(saved.patch.warnings.is_empty(), "{}", saved.patch.warning_codes());
    let saved_xml = document_xml(&saved.bytes);
    assert!(saved_xml.contains("kept edited"));
    assert!(saved_xml.contains("TableGrid"), "table style kept: {saved_xml}");
    assert_eq!(saved_xml.matches("<w:tr>").count(), 3, "empty row kept: {saved_xml}");
    assert_eq!(saved_xml.matches("<w:tc>").count(), 5, "cells kept: {saved_xml}");

    // The production save path persists the patched package and the model it
    // represents before the editor sends an undo.
    persist_original_to(&store, "carol", &doc_id, &saved.bytes, &edited_html)
        .await
        .map_err(|error| format!("persist edit: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    let undone = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &original_html,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("undo save: {error}"))?;
    assert_eq!(undone.fidelity, DocxFidelity::Preserved);
    let undone_xml = document_xml(&undone.bytes);
    assert!(undone_xml.contains("kept"), "undone text written back: {undone_xml}");
    assert!(
        !undone_xml.contains("kept edited"),
        "stale edit must not survive an undo: {undone_xml}"
    );
    assert!(undone_xml.contains("TableGrid"), "table style kept after undo: {undone_xml}");
    assert_eq!(undone_xml.matches("<w:tr>").count(), 3, "empty row kept: {undone_xml}");
    assert_eq!(undone_xml.matches("<w:tc>").count(), 5, "cells kept: {undone_xml}");

    let reopened = crate::storage_docx::convert_docx_to_html(&undone.bytes)
        .map_err(|error| format!("reopen after undo: {error}"))?;
    assert!(reopened.contains("TableGrid"), "style reopens: {reopened}");
    assert!(reopened.contains("kept") && !reopened.contains("kept edited"), "{reopened}");
    assert_eq!(reopened.matches("<tr").count(), 3, "rows reopen: {reopened}");
    Ok(())
}

/// #4210 — when a table style edit is refused, the export path answers with a
/// degraded rebuild instead of claiming preserved bytes. The downloaded Word
/// output is a valid OOXML package that reopens cleanly (no repair prompt) and
/// keeps the native table model.
#[tokio::test]
async fn refused_table_edit_downloaded_word_output_reopens_without_repair_prompt() -> Result<(), String> {
    let original = styled_table_docx()?;
    let html = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    let empty_row = html
        .split("<tr")
        .skip(1)
        .map(|row| format!("<tr>{row}"))
        .find(|row| row.contains("<p><br></p>"))
        .and_then(|row| row.find("</tr>").map(|end| row[..end + "</tr>".len()].to_string()))
        .ok_or_else(|| format!("the fixture has an empty row: {html}"))?;
    let style_edit = html.replace(&empty_row, "");
    assert_ne!(style_edit, html);

    let store = MemoryStore::default();
    let doc_id = new_doc_id("table-download");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .map_err(|error| format!("persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    match bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &style_edit,
        DocxRegenerate::Refuse,
    )
    .await
    {
        Err(DocxSourceError::Refused(report)) => {
            assert_eq!(report.warning_codes(), "table_structure_change");
        }
        Err(other) => return Err(format!("unexpected refusal: {other}")),
        Ok(_) => return Err("a table structure edit must not report a preserved save".to_string()),
    }
    assert_eq!(
        store.bytes(&docx_path("carol", &doc_id)),
        Some(original.clone()),
        "the opened package stays byte-identical"
    );

    // This is the fallback builder the DOCX download handler runs on a refusal.
    let downloaded = crate::handlers_api::export::html_to_docx_full("Table", &style_edit)
        .map_err(|error| format!("build downloaded DOCX: {error}"))?;
    assert!(is_docx(&downloaded), "the download is a valid ZIP package");
    docx_rs::read_docx(&downloaded)
        .map_err(|error| format!("docx parser rejects downloaded output: {error}"))?;
    let downloaded_xml = document_xml(&downloaded);
    assert!(downloaded_xml.contains("<w:tbl>"), "native Word table: {downloaded_xml}");
    assert!(downloaded_xml.contains("<w:tblPr>"), "table properties emitted: {downloaded_xml}");
    assert!(downloaded_xml.contains("<w:tblGrid>"), "table grid emitted: {downloaded_xml}");
    assert!(downloaded_xml.contains("kept"), "table text emitted: {downloaded_xml}");

    let reopened = crate::storage_docx::convert_docx_to_html(&downloaded)
        .map_err(|error| format!("reopen downloaded Word output: {error}"))?;
    assert!(reopened.contains("<table") && reopened.contains("kept"), "{reopened}");
    let opened = crate::ooxml::load_docx_preserving(&downloaded)
        .map_err(|error| format!("open downloaded model: {error}"))?;
    assert!(opened.html.contains("<table"), "downloaded output opens without repair: {}", opened.html);
    Ok(())
}
