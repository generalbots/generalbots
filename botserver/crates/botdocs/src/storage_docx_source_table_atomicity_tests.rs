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

/// #4210 — table style, cell format and whole-table deletion refusals leave
/// both the stored package and its source fingerprint byte-identical; the
/// caller only gets a typed warning. Also proves the explicit opt-in labels a
/// table refusal rebuild as degraded.
#[tokio::test]
async fn table_editors_refuse_atomically_and_keep_fingerprint() -> Result<(), String> {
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
    let table_start = html
        .find("<table")
        .ok_or_else(|| format!("fixture has a table: {html}"))?;
    let table_end = html[table_start..]
        .find("</table>")
        .map(|offset| table_start + offset + "</table>".len())
        .ok_or_else(|| format!("fixture closes its table: {html}"))?;
    let deleted_table = format!("{}{}", &html[..table_start], &html[table_end..]);

    for (content, expected_code) in [
        (table_style.as_str(), "table_style_change"),
        (first_cell.as_str(), "table_style_change"),
        (deleted_table.as_str(), "table_structure_change"),
    ] {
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
                assert_eq!(report.warning_codes(), expected_code);
            }
            Err(other) => return Err(format!("unexpected refusal for {expected_code}: {other}")),
            Ok(_) => return Err(format!("{expected_code} must be refused")),
        }
        assert_eq!(
            store.bytes(&docx_path("carol", &doc_id)),
            Some(original.clone()),
            "the package must stay untouched after {expected_code}"
        );
        assert_eq!(
            store.bytes(&fingerprint_path),
            Some(fingerprint.clone()),
            "the fingerprint must not advance after {expected_code}"
        );
    }

    let rebuilt = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Table",
        &table_style,
        DocxRegenerate::Allow,
    )
    .await
    .map_err(|error| format!("explicit rebuild: {error}"))?;
    assert_eq!(rebuilt.fidelity, DocxFidelity::Degraded);
    assert_eq!(rebuilt.patch.warning_codes(), "table_style_change");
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
