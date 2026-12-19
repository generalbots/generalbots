//! #4210 — offline verification against the named Drive file: a table style
//! edit leaves the object untouched with a typed warning, an allowed cell edit
//! writes the same key, and undoing it restores the original cell text while
//! keeping the table style and empty row.
use super::test_support::*;
use super::*;
use crate::storage_docx_source::DocxRegenerate;
use crate::storage_drive::DriveSaveReport;
use crate::storage_save_back_error::SaveBackError;
use crate::types_core::{DocsSaveResponse, DriveSource};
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

#[tokio::test]
async fn named_drive_table_refusal_reports_change_and_undo_round_trips() -> Result<(), String> {
    let original = styled_table_docx()?;
    let html = crate::storage_docx::convert_docx_to_html(&original)
        .map_err(|error| format!("import: {error}"))?;
    let store = seeded_source(original.clone());
    let policy = RecordingPolicy::new(&store);
    let save_back = SourceSaveBack::new(&store, BOT, USER, DOC);
    save_back
        .bind(&DriveSource {
            bucket: BOT.to_string(),
            path: SOURCE.to_string(),
        })
        .await
        .map_err(|error| format!("bind named Drive file: {error}"))?;

    let empty_row = html
        .split("<tr")
        .skip(1)
        .map(|row| format!("<tr>{row}"))
        .find(|row| row.contains("<p><br></p>"))
        .and_then(|row| row.find("</tr>").map(|end| row[..end + "</tr>".len()].to_string()))
        .ok_or_else(|| format!("the fixture has an empty row: {html}"))?;
    let style_edit = html.replace(&empty_row, "");
    assert_ne!(style_edit, html);
    let refused = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: &style_edit,
                title: "Table",
                regenerate: DocxRegenerate::Refuse,
                ..Default::default()
            },
        )
        .await;
    let error = match refused {
        Err(error @ SaveBackError::FidelityRefused { .. }) => error,
        Err(other) => return Err(format!("unexpected refusal: {}", other.code())),
        Ok(_) => return Err("a table structure edit must be refused".to_string()),
    };
    assert_eq!(error.code(), "doc_save_fidelity_refused");
    let body = error.body();
    assert_eq!(
        body["docx_patch"]["warnings"][0]["code"].as_str(),
        Some("table_structure_change"),
        "the exact unsupported change travels with the refusal: {body}"
    );
    let report = DriveSaveReport {
        path: format!("users/alice/docs/{DOC}.html"),
        version: 2,
        previous_version: 1,
        size: style_edit.len() as u64,
        overwrote: true,
        docx: None,
    };
    let mut response = DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..DocsSaveResponse::default()
    };
    describe_unwritten_source(&mut response, BOT, &report, &error);
    assert_eq!(response.fidelity.as_deref(), Some("model_only"));
    assert_eq!(response.fidelity_reason.as_deref(), Some("doc_save_fidelity_refused"));
    assert_eq!(
        response.untouched_source.as_ref().map(|target| target.path.as_str()),
        Some(SOURCE)
    );
    assert_eq!(
        response.docx_patch.as_ref().map(|patch| patch.warning_codes()),
        Some("table_structure_change".to_string())
    );
    assert_eq!(
        store.bytes(BOT, SOURCE),
        Some(original.clone()),
        "the named Drive file stays byte-identical after a refusal"
    );
    assert!(
        !store.log().iter().any(|event| event == &format!("write:{BOT}/{SOURCE}")),
        "a refused table edit must not write the named Drive file"
    );

    let edited_html = html.replace("kept", "kept edited");
    let plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: &edited_html,
                title: "Table",
                regenerate: DocxRegenerate::Refuse,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.code().to_string())?
        .ok_or_else(|| "a bound named Drive file has a source".to_string())?;
    assert_eq!(plan.fidelity, SaveFidelity::InPlace);
    let outcome = save_back
        .write(&policy, &plan)
        .await
        .map_err(|error| error.code().to_string())?;
    assert_eq!(outcome.target.path, SOURCE);
    assert_eq!(outcome.target.bucket, BOT);
    assert!(outcome.target.in_place);
    let written = store.bytes(BOT, SOURCE).ok_or_else(|| "named file exists".to_string())?;
    let written_xml = crate::ooxml::main_document_xml(&written)
        .map_err(|error| format!("read named Drive file XML: {error}"))?;
    assert!(written_xml.contains("kept edited"), "{written_xml}");
    assert!(written_xml.contains("TableGrid"), "{written_xml}");
    assert_eq!(written_xml.matches("<w:tr>").count(), 3, "{written_xml}");
    assert_eq!(written_xml.matches("<w:tc>").count(), 5, "{written_xml}");

    let undo_plan = save_back
        .plan(
            &policy,
            &SaveBackRequest {
                content: &html,
                title: "Table",
                regenerate: DocxRegenerate::Refuse,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| error.code().to_string())?
        .ok_or_else(|| "the undo writes the named Drive file".to_string())?;
    save_back
        .write(&policy, &undo_plan)
        .await
        .map_err(|error| error.code().to_string())?;
    let undone = store.bytes(BOT, SOURCE).ok_or_else(|| "named file exists".to_string())?;
    let undone_xml = crate::ooxml::main_document_xml(&undone)
        .map_err(|error| format!("read undone named Drive file XML: {error}"))?;
    assert!(undone_xml.contains("kept"), "undo restores the cell: {undone_xml}");
    assert!(
        !undone_xml.contains("kept edited"),
        "undo removes the stale edit: {undone_xml}"
    );
    assert!(undone_xml.contains("TableGrid"), "style survives undo: {undone_xml}");
    assert_eq!(undone_xml.matches("<w:tr>").count(), 3, "empty row survives undo: {undone_xml}");
    assert_eq!(undone_xml.matches("<w:tc>").count(), 5, "cells survive undo: {undone_xml}");
    Ok(())
}
