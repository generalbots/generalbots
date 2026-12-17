//! #4255 — retry exactly once, résumé table/cell retention and the workday
//! header/footer/table fixture, plus the genuinely-new-document positive
//! control.

use super::test_support::*;
use super::*;
use super::cold_failure_tests::{
    assert_refused, cell_count, persist_and_cool, table_count, FaultStore,
};

#[tokio::test]
async fn retry_after_a_refused_cold_save_applies_the_edit_once_and_keeps_resume_tables() {
    let Some(original) = resume_fixture() else {
        return;
    };
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    let original_xml = document_xml(&original);
    assert_eq!(table_count(&original_xml), 7, "the resume has seven tables");
    assert_eq!(cell_count(&original_xml), 34, "the resume has 34 cells");
    let edited = html.replace("HUMAN-MACHINE INTERFACES", "HUMAN-MACHINE INTERFACES EDITED");
    assert_ne!(edited, html);

    let store = FaultStore::default();
    let doc_id = new_doc_id("resume-retry");
    persist_and_cool(&store, "carol", &doc_id, &original, &html).await;
    let package = docx_path("carol", &doc_id);
    let fingerprint = source_fingerprint_path("carol", &doc_id);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.clear_writes();
    store.fail_read(&package, "connection timed out");

    let refused = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Resume",
        &edited,
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(refused, "docx_source_read_failed");
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&package), Some(original.clone()));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before.clone()));

    store.clear_read(&package);
    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Resume",
        &edited,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("retry against the verified source");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert!(saved.patch.warnings.is_empty());
    let saved_xml = document_xml(&saved.bytes);
    assert_eq!(
        saved_xml.matches("HUMAN-MACHINE INTERFACES EDITED").count(),
        1,
        "the retried edit must be applied exactly once"
    );
    assert_eq!(table_count(&saved_xml), 7, "seven tables survive the retry");
    assert_eq!(cell_count(&saved_xml), 34, "34 cells survive the retry");

    persist_original_to(&store, "carol", &doc_id, &saved.bytes, &edited)
        .await
        .expect("persist the retried package");
    assert_eq!(store.bytes(&package), Some(saved.bytes.clone()));
    crate::storage_core::remove_from_cache(&doc_id).await;
    let untouched = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Resume",
        &edited,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("a second save returns the untouched package");
    assert_eq!(untouched.fidelity, DocxFidelity::Preserved);
    assert_eq!(untouched.bytes, saved.bytes);
    assert_eq!(
        document_xml(&untouched.bytes)
            .matches("HUMAN-MACHINE INTERFACES EDITED")
            .count(),
        1
    );
}

fn workday_fixture() -> Vec<u8> {
    use docx_rs::{Docx, Footer, Header, Paragraph, Run, Table, TableCell, TableRow};

    fn cell(text: &str) -> TableCell {
        TableCell::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)))
    }

    let table = Table::new(vec![
        TableRow::new(vec![cell("Fee"), cell("Amount")]),
        TableRow::new(vec![cell("Review fee"), cell("1200 EUR")]),
    ])
    .style("TableGrid");
    let docx = Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("FIN-204 Fee review")))
        .add_table(table)
        .header(Header::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text("Workday Finance Header"))))
        .footer(Footer::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text("Workday Finance Footer"))));
    let mut buffer = std::io::Cursor::new(Vec::new());
    docx.build()
        .pack(&mut buffer)
        .expect("pack the workday fixture");
    buffer.into_inner()
}

#[tokio::test]
async fn a_cold_failure_and_retry_keep_the_workday_header_footer_and_table() {
    let original = workday_fixture();
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    assert!(html.contains("FIN-204 Fee review"), "{html}");
    let edited = html.replace("FIN-204 Fee review", "FIN-204 Fee review EDITED");
    assert_ne!(edited, html);
    let original_parts = parts(&original);
    let header_before = original_parts
        .iter()
        .find(|(name, _)| name.contains("header") && name.ends_with(".xml"))
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).to_string())
        .expect("workday header part");
    let footer_before = original_parts
        .iter()
        .find(|(name, _)| name.contains("footer") && name.ends_with(".xml"))
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).to_string())
        .expect("workday footer part");
    assert!(header_before.contains("Workday Finance Header"));
    assert!(footer_before.contains("Workday Finance Footer"));

    let store = FaultStore::default();
    let doc_id = new_doc_id("workday-cold");
    persist_and_cool(&store, "finance", &doc_id, &original, &html).await;
    let package = docx_path("finance", &doc_id);
    let fingerprint = source_fingerprint_path("finance", &doc_id);
    let fingerprint_before = store.bytes(&fingerprint).expect("fingerprint");
    store.clear_writes();
    store.fail_read(&package, "access denied (403)");

    let refused = bytes_with_fidelity_from(
        &store,
        "finance",
        &doc_id,
        "FIN-204 Fee review",
        &edited,
        DocxRegenerate::Allow,
    )
    .await;
    assert_refused(refused, "docx_source_read_failed");
    assert!(store.writes().is_empty());
    assert_eq!(store.bytes(&package), Some(original.clone()));
    assert_eq!(store.bytes(&fingerprint), Some(fingerprint_before));

    store.clear_read(&package);
    let saved = bytes_with_fidelity_from(
        &store,
        "finance",
        &doc_id,
        "FIN-204 Fee review",
        &edited,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("retry the workday save");
    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    let saved_xml = document_xml(&saved.bytes);
    assert_eq!(saved_xml.matches("FIN-204 Fee review EDITED").count(), 1);
    assert_eq!(table_count(&saved_xml), 1, "the workday table survives");
    assert_eq!(cell_count(&saved_xml), 4, "all four table cells survive");
    let after = parts(&saved.bytes);
    assert_eq!(after.len(), original_parts.len(), "no part is added or dropped");
    for ((name, before), (after_name, after_bytes)) in
        original_parts.iter().zip(after.iter())
    {
        assert_eq!(name, after_name);
        if name != "word/document.xml" {
            assert_eq!(
                before, after_bytes,
                "part {name} must stay byte-identical (header/footer/table markup)"
            );
        }
    }
    assert!(saved_xml.contains("w:tbl"));
}

#[tokio::test]
async fn a_new_document_still_saves_its_first_docx_without_source_history() {
    let store = FaultStore::default();
    let doc_id = new_doc_id("new-document");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let first = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Brand new",
        "<p>Brand new</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect("a genuinely new document still generates its first DOCX");
    assert_eq!(first.fidelity, DocxFidelity::Regenerated);
    assert!(is_docx(&first.bytes));
    assert!(document_xml(&first.bytes).contains("Brand new"));
    assert!(store.writes().is_empty(), "generation itself writes nothing");
    assert_eq!(store.bytes(&docx_path("alice", &doc_id)), None);

    persist_original_to(&store, "alice", &doc_id, &first.bytes, "<p>Brand new</p>")
        .await
        .expect("the first save persists the package and fingerprint");
    assert_eq!(store.bytes(&docx_path("alice", &doc_id)), Some(first.bytes.clone()));
    assert!(
        store.bytes(&source_fingerprint_path("alice", &doc_id)).is_some(),
        "the first save records the source fingerprint"
    );
}
