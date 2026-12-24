//! #3811 — the real résumé fixture is the proof that a table cell keeps one
//! block per `<w:p>`: the upload endpoint imports through `convert_docx_to_html`
//! and opening for editing goes through `load_docx_preserving`. An edit inside
//! a cell must still patch only that paragraph and leave the cell counts alone.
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

#[path = "storage_docx_source_table_edit_tests.rs"]
mod edit_tests;
