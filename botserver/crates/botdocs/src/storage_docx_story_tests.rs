//! #4681/#4792 — service tests for the story-scoped DOCX save route.
//!
//! Exercises the real storage service against an in-memory source store: body
//! and header targets, byte preservation of every other package part, revision
//! handling and typed refusals before any object is written.

use serde_json::Value;

use super::test_support::*;
use super::*;
use crate::docx_fidelity::StoryMapError;
use crate::docx_patch::StoryPatchError;
use crate::storage_docx::convert_docx_to_html;
use crate::storage_docx_source::content_fingerprint;

#[tokio::test]
async fn body_story_patch_updates_html_and_preserves_other_package_parts() -> Result<(), String> {
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let store = MemoryStore::default();
    seed_document(&store, "alice", "doc-body", &package, &initial_html, 4);

    let receipt = patch_story_in_store(
        &store,
        "alice",
        "doc-body",
        "word/document.xml",
        "BODY_B",
        "Second edited",
        Some(4),
    )
    .await
    .map_err(|error| error.code().to_string())?;
    assert!(receipt.changed);
    assert_eq!((receipt.previous_version, receipt.version), (4, 5));
    assert_eq!(receipt.report.re_emitted, 1);
    assert!(receipt.report.warnings.is_empty());
    assert!(
        receipt.content.contains("Second edited"),
        "body HTML must reflect the patched body: {}",
        receipt.content
    );
    assert_eq!(
        store.bytes(&doc_path("alice", "doc-body")),
        Some(receipt.content.as_bytes().to_vec())
    );
    let stored_package = store
        .bytes(&package_path("alice", "doc-body"))
        .ok_or("stored package missing")?;
    let before = zip_parts(&package)?;
    let after = zip_parts(&stored_package)?;
    assert_only_part_changed(&before, &after, "word/document.xml");
    let document = String::from_utf8(after["word/document.xml"].clone())
        .map_err(|error| format!("document utf8: {error}"))?;
    assert!(document.contains("Second edited"));
    assert!(
        document.contains(r#"<w:p w14:paraId="BODY_A"><w:r><w:t xml:space="preserve">Repeated </w:t></w:r></w:p>"#),
        "sibling paragraph must stay byte-identical: {document}"
    );

    let meta: Value = serde_json::from_slice(
        &store
            .bytes(&meta_path("alice", "doc-body"))
            .ok_or("metadata missing")?,
    )
    .map_err(|error| format!("metadata json: {error}"))?;
    assert_eq!(meta["version"], 5);
    assert_eq!(meta["title"], "Report");
    assert_eq!(meta["created_at"], "2026-01-01T00:00:00Z");
    assert_eq!(meta["classification"]["level"], "internal");
    assert_eq!(meta["collaborators"][0], "bob");
    let fingerprint: Value = serde_json::from_slice(
        &store
            .bytes(&fingerprint_path("alice", "doc-body"))
            .ok_or("fingerprint missing")?,
    )
    .map_err(|error| format!("fingerprint json: {error}"))?;
    assert_eq!(
        fingerprint["content_hash"],
        content_fingerprint(&receipt.content)
    );
    assert_eq!(store.write_count(), 4, "body, metadata, package, fingerprint");
    Ok(())
}

#[tokio::test]
async fn header_story_patch_preserves_body_html_and_every_other_part() -> Result<(), String> {
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let store = MemoryStore::default();
    seed_document(&store, "alice", "doc-header", &package, &initial_html, 2);

    let receipt = patch_story_in_store(
        &store,
        "alice",
        "doc-header",
        "word/header1.xml",
        "HDR_ONCE",
        "Edited header",
        None,
    )
    .await
    .map_err(|error| error.code().to_string())?;
    assert!(receipt.changed);
    assert_eq!(receipt.version, 3);
    assert_eq!(receipt.content, initial_html, "body model stays untouched");
    assert_eq!(
        store.bytes(&doc_path("alice", "doc-header")),
        Some(initial_html.into_bytes())
    );
    let stored_package = store
        .bytes(&package_path("alice", "doc-header"))
        .ok_or("stored package missing")?;
    let before = zip_parts(&package)?;
    let after = zip_parts(&stored_package)?;
    assert_only_part_changed(&before, &after, "word/header1.xml");
    let header = String::from_utf8(after["word/header1.xml"].clone())
        .map_err(|error| format!("header utf8: {error}"))?;
    assert!(header.contains("Edited header"));
    assert!(
        header.contains(r#"w14:paraId="HDR_FIELD""#)
            && header.contains(r#"w:instr=" PAGE ""#),
        "protected field paragraph stays intact: {header}"
    );
    Ok(())
}

#[tokio::test]
async fn ambiguous_missing_protected_stale_and_multiline_targets_write_nothing()
-> Result<(), String> {
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let store = MemoryStore::default();
    let doc_id = "doc-refuse";
    seed_document(&store, "alice", doc_id, &package, &initial_html, 4);

    let missing = patch_story_in_store(
        &store,
        "alice",
        doc_id,
        "word/document.xml",
        "NOPE",
        "Edited",
        Some(4),
    )
    .await
    .expect_err("unknown paraId must refuse");
    assert!(
        matches!(
            missing,
            DocxStorySaveError::Target(StoryPatchError::Story(
                StoryMapError::UnresolvableStory(_)
            ))
        ),
        "unexpected missing-target error: {missing:?}"
    );

    let protected = patch_story_in_store(
        &store,
        "alice",
        doc_id,
        "word/header1.xml",
        "HDR_FIELD",
        "Edited field",
        Some(4),
    )
    .await
    .expect_err("protected field must refuse");
    match protected {
        DocxStorySaveError::Refused(report) => {
            assert_eq!(report.warning_codes(), "docx_preservation_conflict");
        }
        other => panic!("unexpected protected-target error: {other:?}"),
    }

    let stale = patch_story_in_store(
        &store,
        "alice",
        doc_id,
        "word/document.xml",
        "BODY_B",
        "Edited",
        Some(3),
    )
    .await
    .expect_err("stale expected_version must refuse");
    match stale {
        DocxStorySaveError::VersionConflict(conflict) => {
            assert_eq!(conflict.expected_version, 3);
            assert_eq!(conflict.current_version, 4);
            assert_eq!(
                conflict.current_content.as_deref(),
                Some(initial_html.as_str())
            );
        }
        other => panic!("unexpected stale error: {other:?}"),
    }

    let multiline = patch_story_in_store(
        &store,
        "alice",
        doc_id,
        "word/document.xml",
        "BODY_B",
        "two\nlines",
        Some(4),
    )
    .await
    .expect_err("multi-line text must refuse");
    assert!(
        matches!(
            multiline,
            DocxStorySaveError::Target(StoryPatchError::UnsupportedTarget(_))
        ),
        "unexpected multiline error: {multiline:?}"
    );

    let duplicate_package = story_package_with_body(concat!(
        r#"<w:p w14:paraId="DUP"><w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="DUP"><w:r><w:t>Two</w:t></w:r></w:p>"#
    ))?;
    seed_document(
        &store,
        "alice",
        "doc-dup",
        &duplicate_package,
        &initial_html,
        1,
    );
    let before_dup = store.snapshot();
    let ambiguous = patch_story_in_store(
        &store,
        "alice",
        "doc-dup",
        "word/document.xml",
        "DUP",
        "Edited",
        None,
    )
    .await
    .expect_err("reused paraId must refuse as ambiguous");
    assert!(
        matches!(
            ambiguous,
            DocxStorySaveError::Target(StoryPatchError::Story(
                StoryMapError::AmbiguousParagraphId(_)
            ))
        ),
        "unexpected ambiguous error: {ambiguous:?}"
    );
    assert_eq!(store.snapshot(), before_dup, "ambiguous target wrote objects");

    store.seed(
        &doc_path("alice", "doc-missing-package"),
        initial_html.as_bytes().to_vec(),
    );
    let missing_package = patch_story_in_store(
        &store,
        "alice",
        "doc-missing-package",
        "word/document.xml",
        "BODY_B",
        "Edited",
        None,
    )
    .await
    .expect_err("document without package must refuse");
    assert!(
        matches!(missing_package, DocxStorySaveError::MissingPackage),
        "unexpected missing-package error: {missing_package:?}"
    );
    assert_eq!(store.write_count(), 0, "refusals must write nothing");
    assert_eq!(
        store.bytes(&package_path("alice", doc_id)),
        Some(package),
        "original package must stay byte-for-byte untouched"
    );
    Ok(())
}

#[tokio::test]
async fn noop_story_patch_returns_unchanged_version_without_rewriting() -> Result<(), String> {
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let store = MemoryStore::default();
    seed_document(&store, "alice", "doc-noop", &package, &initial_html, 7);
    let before = store.snapshot();
    let receipt = patch_story_in_store(
        &store,
        "alice",
        "doc-noop",
        "word/document.xml",
        "BODY_B",
        "Second",
        Some(7),
    )
    .await
    .map_err(|error| error.code().to_string())?;
    assert!(!receipt.changed);
    assert_eq!((receipt.previous_version, receipt.version), (7, 7));
    assert_eq!(receipt.report.re_emitted, 0);
    assert_eq!(store.write_count(), 0, "no-op must not rewrite objects");
    assert_eq!(store.snapshot(), before);
    Ok(())
}

#[tokio::test]
async fn drive_bound_document_is_refused_without_writing() -> Result<(), String> {
    let package = story_package()?;
    let initial_html = convert_docx_to_html(&package)?;
    let store = MemoryStore::default();
    let doc_id = "doc-bound";
    seed_document(&store, "alice", doc_id, &package, &initial_html, 3);
    let binding_key = format!(
        "{}/{}.source.json",
        crate::storage_core::get_user_docs_path("alice"),
        doc_id
    );
    let binding = serde_json::json!({
        "bucket": "tenant-a",
        "key": "users/alice/.gbdrive/report.docx",
        "version": "\"v1\"",
        "size": package.len(),
    });
    store.seed(&binding_key, binding.to_string().into_bytes());
    let before = store.snapshot();
    let error = patch_story_in_store(
        &store,
        "alice",
        doc_id,
        "word/document.xml",
        "BODY_B",
        "Edited",
        Some(3),
    )
    .await
    .expect_err("drive-bound document must not silently desync");
    assert!(
        matches!(error, DocxStorySaveError::DriveBound { .. }),
        "unexpected bound-source error: {error:?}"
    );
    assert_eq!(store.write_count(), 0);
    assert_eq!(store.snapshot(), before);
    Ok(())
}
