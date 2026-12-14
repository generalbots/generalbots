//! #3811 — the upload endpoint imports through `convert_docx_to_html`, so the
//! real résumé fixture is the best proof that a table cell keeps one block per
//! `<w:p>` and that an edit inside a cell still patches the package.
use super::test_support::*;
use super::*;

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
