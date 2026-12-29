//! #4210 — table refusals are atomic and edits round-trip in place.
use super::test_support::*;
use super::*;
use docx_rs::{Docx, Paragraph, Run, Table, TableCell, TableRow};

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

/// #4210/#4207/#4203/#4206 — a design-only preset edit refuses atomically
/// without touching the package/fingerprint, direct cell format edits patch in
/// place, and a whole-table deletion refuses as well. Only an explicit opt-in
/// labels either rebuild as degraded.
#[tokio::test]
async fn table_design_refusal_cell_format_patch_and_table_deletion_refuse_atomically() -> Result<(), String> {
    let original = styled_table_docx();
    let html = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    let store = MemoryStore::default();
    let doc_id = new_doc_id("table-atomic");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .map_err(|error| format!("persist: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;
    let fingerprint_path = source_fingerprint_path("carol", &doc_id);
    let fingerprint = store
        .bytes(&fingerprint_path)
        .ok_or_else(|| "the fingerprint must be stored".to_string())?;

    let table_style = html.replace(
        "<table ",
        r#"<table class="docs-table docs-tbl-style-accent" "#,
    );
    assert_ne!(table_style, html);
    match bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &table_style,
        DocxRegenerate::Refuse,
    )
    .await
    {
        Err(DocxSourceError::Refused(report)) => {
            assert_eq!(report.warning_codes(), "table_style_change");
            assert!(report.is_refused());
        }
        Err(other) => return Err(format!("unexpected refusal: {other}")),
        Ok(_) => return Err("a table design preset must be refused, not preserved".to_string()),
    }
    assert_eq!(
        store.bytes(&docx_path("carol", &doc_id)),
        Some(original.clone()),
        "the package must stay untouched after a refused design preset"
    );
    assert_eq!(
        store.bytes(&fingerprint_path),
        Some(fingerprint.clone()),
        "the fingerprint must not advance after a refused design preset"
    );
    let styled = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &table_style,
        DocxRegenerate::Allow,
    )
    .await
    .map_err(|error| format!("explicit table design rebuild: {error}"))?;
    assert_eq!(styled.fidelity, DocxFidelity::Degraded);
    assert_eq!(styled.patch.warning_codes(), "table_style_change");
    let styled_xml = document_xml(&styled.bytes);
    assert!(styled_xml.contains("F28C28"), "accent border colour rebuilt: {styled_xml}");
    assert!(!styled_xml.contains("4472C4"), "default blue must not be emitted: {styled_xml}");
    assert!(styled_xml.contains("TableGrid"), "{styled_xml}");

    let first_cell = html
        .find("<td")
        .map(|index| {
            format!(
                "{} class=\"docs-cell-shade\"{}",
                &html[..index + 3],
                &html[index + 3..]
            )
        })
        .ok_or_else(|| format!("fixture has a cell: {html}"))?;
    let shaded = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &first_cell,
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("cell format edit: {error}"))?;
    assert_eq!(shaded.fidelity, DocxFidelity::Preserved);
    assert!(shaded.patch.warnings.is_empty());
    let shaded_xml = document_xml(&shaded.bytes);
    assert!(shaded_xml.contains("D9E2F3"), "cell fill patched: {shaded_xml}");

    let table_start = html
        .find("<table")
        .ok_or_else(|| format!("fixture has a table: {html}"))?;
    let table_end = html[table_start..]
        .find("</table>")
        .map(|offset| table_start + offset + "</table>".len())
        .ok_or_else(|| format!("fixture closes its table: {html}"))?;
    let deleted_table = format!("{}{}", &html[..table_start], &html[table_end..]);
    match bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &deleted_table,
        DocxRegenerate::Refuse,
    )
    .await
    {
        Err(DocxSourceError::Refused(report)) => {
            assert_eq!(report.warning_codes(), "table_structure_change");
        }
        Err(other) => return Err(format!("unexpected refusal: {other}")),
        Ok(_) => return Err("table_structure_change must be refused".to_string()),
    }
    assert_eq!(
        store.bytes(&docx_path("carol", &doc_id)),
        Some(original.clone()),
        "the package must stay untouched after a refused deletion"
    );
    assert_eq!(
        store.bytes(&fingerprint_path),
        Some(fingerprint.clone()),
        "the fingerprint must not advance after a refused edit"
    );

    let rebuilt = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &deleted_table,
        DocxRegenerate::Allow,
    )
    .await
    .map_err(|error| format!("explicit rebuild: {error}"))?;
    assert_eq!(rebuilt.fidelity, DocxFidelity::Degraded);
    assert_eq!(rebuilt.patch.warning_codes(), "table_structure_change");
    Ok(())
}

/// #4210 — the reopened package keeps the table style, all rows including the
/// empty one, and the edited cell text, proving the save preserves the table
/// in place instead of rebuilding a flat document.
#[tokio::test]
async fn styled_table_edit_reopens_with_style_rows_and_cells_intact() -> Result<(), String> {
    let original = styled_table_docx();
    let html = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    let edited_html = html.replace("kept", "kept edited");
    assert_ne!(edited_html, html);
    let store = MemoryStore::default();
    let doc_id = new_doc_id("table-roundtrip");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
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
    let reopened = crate::storage_docx::convert_docx_to_html(&saved.bytes)
        .map_err(|error| format!("reopen: {error}"))?;
    assert!(
        reopened.contains(r#"data-docx-tbl-style="TableGrid""#),
        "{reopened}"
    );
    assert_eq!(reopened.matches("<tr").count(), 3, "{reopened}");
    assert_eq!(
        reopened.matches("<td").count() + reopened.matches("<th").count(),
        5,
        "{reopened}"
    );
    assert!(reopened.contains("kept edited"), "{reopened}");
    assert!(
        reopened.contains("<p><br></p>"),
        "empty cell survives: {reopened}"
    );
    Ok(())
}
