//! #3270 — the slides save response must publish the write-back target and the
//! fidelity vocabulary instead of leaving both in a server log. These tests pin
//! the serialised contract the suite UI renders, so a rename of a field or a
//! dropped `skip_serializing_if` fails here before a user sees a silent save.

use crate::types::{
    PptxPatchReport, PptxPatchWarning, PresentationSaveResponse, SaveTargetInfo, SourceBinding,
    SourceVersion,
};

fn value(response: &PresentationSaveResponse) -> serde_json::Value {
    serde_json::to_value(response).expect("save response serialises")
}

#[test]
fn a_written_copy_names_the_object_and_carries_the_reason() {
    let response = PresentationSaveResponse::wrote_target(
        "deck-1".to_string(),
        SaveTargetInfo {
            bucket: "bot.gbai".to_string(),
            path: "deck.gbslides.pptx".to_string(),
            in_place: false,
        },
        "regenerated",
        Some("structural_change"),
        "Saved to deck.gbslides.pptx".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["success"].as_bool(), Some(true));
    assert_eq!(body["target"]["path"].as_str(), Some("deck.gbslides.pptx"));
    assert_eq!(body["target"]["in_place"].as_bool(), Some(false));
    assert_eq!(body["fidelity"].as_str(), Some("regenerated"));
    assert_eq!(body["reason"].as_str(), Some("structural_change"));
    assert_eq!(body["message"].as_str(), Some("Saved to deck.gbslides.pptx"));
}

#[test]
fn a_preserved_write_has_no_reason_field() {
    let response = PresentationSaveResponse::wrote_target(
        "deck-2".to_string(),
        SaveTargetInfo {
            bucket: "bot.gbai".to_string(),
            path: "deck.gbslides.pptx".to_string(),
            in_place: false,
        },
        "preserved",
        None,
        "Saved to deck.gbslides.pptx".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("preserved"));
    assert!(body.get("reason").is_none(), "preserved saves carry no reason");
}

#[test]
fn a_failed_write_back_is_never_reported_as_a_written_file() {
    let response = PresentationSaveResponse::write_failed(
        "deck-3".to_string(),
        "write_failed",
        "Presentation saved, but the Drive copy was not updated".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("not_written"));
    assert_eq!(body["reason"].as_str(), Some("write_failed"));
    assert!(
        body.get("target").is_none(),
        "a failed write-back must not name a written target"
    );
}

#[test]
fn a_deck_saved_as_its_own_object_reports_the_durable_identity() {
    let response = PresentationSaveResponse::model_saved(
        "deck-4".to_string(),
        SaveTargetInfo {
            bucket: "gbo".to_string(),
            path: "users/user-a/presentations/deck-4.json".to_string(),
            in_place: true,
        },
        "Saved to users/user-a/presentations/deck-4.json".to_string(),
    );

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("model_only"));
    assert_eq!(body["success"].as_bool(), Some(true));
    assert_eq!(
        body["target"]["path"].as_str(),
        Some("users/user-a/presentations/deck-4.json"),
        "a success receipt must name the deck object it created (#4140)"
    );
    assert_eq!(body["target"]["bucket"].as_str(), Some("gbo"));
    assert_eq!(
        body["message"].as_str(),
        Some("Saved to users/user-a/presentations/deck-4.json")
    );
}

#[test]
fn a_preserved_save_reports_the_patch_counts() {
    let mut report = PptxPatchReport::new();
    report.preserve_paragraph();
    report.preserve_paragraph();
    report.reemit_paragraph();
    report.patched_slide();
    let response = PresentationSaveResponse::wrote_target(
        "deck-5".to_string(),
        SaveTargetInfo {
            bucket: "bot.gbai".to_string(),
            path: "deck.gbslides.pptx".to_string(),
            in_place: false,
        },
        "preserved",
        None,
        "Saved to deck.gbslides.pptx".to_string(),
    )
    .with_patch(report);

    let body = value(&response);
    assert_eq!(body["patch"]["preserved"].as_u64(), Some(2));
    assert_eq!(body["patch"]["re_emitted"].as_u64(), Some(1));
    assert_eq!(body["patch"]["slides_patched"].as_u64(), Some(1));
    assert!(
        body["patch"].get("warnings").is_none(),
        "a clean patch carries no warning list"
    );
}

#[test]
fn a_refused_patch_names_its_code_and_writes_nothing() {
    let report = PptxPatchReport::refused(PptxPatchWarning::TableStructureChanged {
        slide: 0,
        table: 1,
    });
    let response = PresentationSaveResponse::write_failed(
        "deck-6".to_string(),
        "patch_refused",
        "Presentation saved, but the Drive copy was not updated (patch_refused)".to_string(),
    )
    .with_patch(report);

    let body = value(&response);
    assert_eq!(body["fidelity"].as_str(), Some("not_written"));
    assert_eq!(body["reason"].as_str(), Some("patch_refused"));
    assert!(body.get("target").is_none(), "nothing was written");
    assert_eq!(
        body["patch"]["warnings"][0]["code"].as_str(),
        Some("table_structure_changed")
    );
    assert_eq!(body["patch"]["re_emitted"].as_u64(), Some(0));
}

#[test]
fn legacy_source_bindings_parse_with_backward_compatible_defaults() {
    let binding: SourceBinding = serde_json::from_str(
        r#"{"bucket":"notes","path":"users/user-a/deck.pptx"}"#,
    )
    .expect("legacy binding");
    assert_eq!(binding.bucket, "notes");
    assert_eq!(binding.path, "users/user-a/deck.pptx");
    assert!(binding.version.is_none());
    assert!(binding.etag.is_none());
    assert!(binding.digest.is_none());
    assert!(binding.model_revision.is_none());
    assert!(binding.baseline_revision.is_none());
    assert!(!binding.pending_edits);
    assert!(!binding.resolved_server_side);
}

#[test]
fn source_version_comparison_prefers_digest_then_version_and_etag() {
    let stored = SourceVersion {
        version: Some("v1".to_string()),
        etag: Some("etag-a".to_string()),
        digest: Some("digest-a".to_string()),
    };
    let same_content_new_marker = SourceVersion {
        version: Some("v2".to_string()),
        etag: Some("etag-b".to_string()),
        digest: Some("digest-a".to_string()),
    };
    assert!(!stored.differs_from(&same_content_new_marker));
    assert!(stored.matches(&same_content_new_marker));
    let replacement = SourceVersion {
        digest: Some("digest-b".to_string()),
        ..SourceVersion::default()
    };
    assert!(stored.differs_from(&replacement));
    assert!(!stored.matches(&replacement));
}
