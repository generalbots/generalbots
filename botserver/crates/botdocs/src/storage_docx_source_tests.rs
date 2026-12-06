//! #2042 — the DOCX source snapshot must survive a restart (persisted beside
//! the document, not only in the process cache), an untouched save returns the
//! package byte for byte and an edit patches only the document part.
use super::test_support::*;
use super::*;

#[tokio::test]
async fn persisted_snapshot_survives_a_restart() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("restart");
    let original = sample_docx("Quarterly report");

    persist_original_to(
        &store,
        "alice",
        &doc_id,
        &original,
        "<p>Quarterly report</p>",
    )
    .await
    .expect("persist the snapshot");

    // A restart empties the process cache, so the package must come back from
    // the bucket copy.
    crate::storage_core::remove_from_cache(&doc_id).await;

    let reloaded = original_docx(&store, "alice", &doc_id)
        .await
        .expect("reload the snapshot");
    assert_eq!(reloaded, original, "the stored package must be unchanged");

    let stored = store
        .stored(&docx_path("alice", &doc_id))
        .expect("the package is stored beside the document");
    assert_eq!(stored.content_type, DOCX_CONTENT_TYPE);
    assert!(
        store
            .stored(&source_fingerprint_path("alice", &doc_id))
            .is_some(),
        "the fingerprint is persisted with the package"
    );
}

#[tokio::test]
async fn untouched_save_returns_the_stored_package() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("untouched");
    let original = sample_docx("Quarterly report");
    let html = "<p>Quarterly report</p>";

    persist_original_to(&store, "alice", &doc_id, &original, html)
        .await
        .expect("persist the snapshot");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Report",
        html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save");

    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert_eq!(saved.fidelity.as_str(), "preserved");
    assert_eq!(
        saved.bytes, original,
        "an untouched save must not rewrite the package"
    );
}

#[tokio::test]
async fn edited_save_patches_only_the_document_part() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("edited");
    let original = sample_docx("Quarterly report");

    persist_original_to(
        &store,
        "alice",
        &doc_id,
        &original,
        "<p>Quarterly report</p>",
    )
    .await
    .expect("persist the snapshot");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Report",
        "<p>Annual report</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save");

    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    let bytes = saved.bytes;
    assert!(document_xml(&bytes).contains("Annual report"));

    let before = parts(&original);
    let after = parts(&bytes);
    assert_eq!(before.len(), after.len(), "the part list must not change");
    for ((name, old), (patched_name, new)) in before.iter().zip(after.iter()) {
        assert_eq!(name, patched_name, "part order must be stable");
        if name != "word/document.xml" {
            assert_eq!(old, new, "part {name} must stay byte-identical");
        }
    }
}

#[tokio::test]
async fn reverting_after_a_save_repairs_the_text_instead_of_reusing_stale_bytes() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("revert");
    let original_html = "<p>Quarterly report</p>";
    let edited_html = "<p>Annual report</p>";

    persist_original_to(
        &store,
        "alice",
        &doc_id,
        &sample_docx("Quarterly report"),
        original_html,
    )
    .await
    .expect("persist the snapshot");

    // Saving an edit writes the patched package and its fingerprint together,
    // exactly like `save_document_as_docx` does.
    let edited = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Report",
        edited_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("edited save")
    .bytes;
    persist_original_to(&store, "alice", &doc_id, &edited, edited_html)
        .await
        .expect("persist the edit");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let reverted = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Report",
        original_html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("revert save");

    assert_eq!(reverted.fidelity, DocxFidelity::Preserved);
    let xml = document_xml(&reverted.bytes);
    assert!(
        xml.contains("Quarterly report"),
        "the reverted text must be written back"
    );
    assert!(
        !xml.contains("Annual report"),
        "stale edited text must not be returned"
    );
}

#[tokio::test]
async fn save_without_a_stored_package_rebuilds_and_reports_it() {
    let store = MemoryStore::default();
    let doc_id = new_doc_id("no-source");

    let saved = bytes_with_fidelity_from(
        &store,
        "bob",
        &doc_id,
        "Report",
        "<p>Fresh document</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save");

    assert_eq!(saved.fidelity, DocxFidelity::Regenerated);
    assert_eq!(saved.fidelity.as_str(), "regenerated");
    assert!(is_docx(&saved.bytes), "the fresh build must produce a DOCX");
    assert!(document_xml(&saved.bytes).contains("Fresh document"));
    assert!(
        store.bytes(&docx_path("bob", &doc_id)).is_none(),
        "the fallback must not invent a stored package"
    );
}

#[tokio::test]
async fn real_resume_survives_persist_and_an_untouched_save() {
    let Some(original) = resume_fixture() else {
        return;
    };
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };

    let store = MemoryStore::default();
    let doc_id = new_doc_id("resume");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .expect("persist the resume");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "carol",
        &doc_id,
        "Resume",
        &html,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("save");

    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert_eq!(
        saved.bytes, original,
        "styles, headers/footers, tables and images must stay byte-identical"
    );
}

#[tokio::test]
async fn edited_resume_keeps_every_part_except_the_document() {
    let Some(original) = resume_fixture() else {
        return;
    };
    // The real import path: paragraphs from the raw document part, exactly what
    // the editor is given, so the paragraph list lines up with the package.
    let imported = crate::ooxml::load_docx_preserving(&original).map(|parsed| {
        crate::storage_core::paragraphs_inner_html_to_html(
            &parsed
                .paragraphs
                .iter()
                .map(|paragraph| paragraph.html.clone())
                .collect::<Vec<_>>(),
        )
    });
    let Ok(html) = imported else {
        return;
    };

    let store = MemoryStore::default();
    let doc_id = new_doc_id("resume-edit");
    persist_original_to(&store, "carol", &doc_id, &original, &html)
        .await
        .expect("persist the resume");
    crate::storage_core::remove_from_cache(&doc_id).await;

    let edited_html = html.replace("</p>", " edited</p>");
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
        "the resume must patch, warnings: {}",
        saved.patch.warning_codes()
    );
    let patch = saved.patch;
    let bytes = saved.bytes;
    assert!(patch.preserved + patch.re_emitted > 0);
    let before = parts(&original);
    let after = parts(&bytes);
    assert_eq!(before.len(), after.len(), "the part list must not change");
    for ((name, old), (patched_name, new)) in before.iter().zip(after.iter()) {
        assert_eq!(name, patched_name, "part order must be stable");
        if name == "word/document.xml" {
            assert_ne!(old, new, "the edited part must change");
        } else {
            assert_eq!(old, new, "part {name} must stay byte-identical");
        }
    }
}

/// #3263 — editing one paragraph must not touch the other paragraph's bytes,
/// and the save says how many paragraphs it preserved vs re-emitted.
#[tokio::test]
async fn a_single_edit_reports_counts_and_leaves_the_other_paragraph_alone() -> Result<(), String> {
    use docx_rs::{Docx, Paragraph, Run};

    let mut buffer = std::io::Cursor::new(Vec::new());
    Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("Keep me")))
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text("Edit me")))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack the two-paragraph DOCX: {error}"))?;
    let original = buffer.into_inner();

    let store = MemoryStore::default();
    let doc_id = new_doc_id("counts");
    persist_original_to(&store, "alice", &doc_id, &original, "<p>Keep me</p><p>Edit me</p>")
        .await
        .map_err(|error| format!("persist the snapshot: {error}"))?;
    crate::storage_core::remove_from_cache(&doc_id).await;

    let saved = bytes_with_fidelity_from(
        &store,
        "alice",
        &doc_id,
        "Doc",
        "<p>Keep me</p><p>Edited</p>",
        DocxRegenerate::Refuse,
    )
    .await
    .map_err(|error| format!("save: {error}"))?;
    let patch = saved.patch;

    assert_eq!(saved.fidelity, DocxFidelity::Preserved);
    assert_eq!((patch.preserved, patch.re_emitted), (1, 1));
    assert!(patch.warnings.is_empty());
    let before = paragraph_fragments(&document_xml(&original));
    let after = paragraph_fragments(&document_xml(&saved.bytes));
    assert_eq!(before.len(), after.len(), "paragraph list must not change");
    assert_eq!(after[0], before[0], "the untouched paragraph keeps its bytes");
    assert_ne!(after[1], before[1], "the edited paragraph changes");
    Ok(())
}

