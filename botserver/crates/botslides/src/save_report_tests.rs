//! #3270 — the slides save response must publish the write-back target and the
//! fidelity vocabulary instead of leaving both in a server log. These tests pin
//! the serialised contract the suite UI renders, so a rename of a field or a
//! dropped `skip_serializing_if` fails here before a user sees a silent save.

use crate::storage::{content_digest, is_not_found_error, storage_failure_kind, StorageFailureKind};
use crate::types::{
    PptxPatchReport, PptxPatchWarning, PresentationSaveResponse, SaveTargetInfo, SourceBinding,
    SourceConflict, SourceVersion, CONFLICT_OPTION_RELOAD, CONFLICT_OPTION_REVIEW,
    CONFLICT_OPTION_SAVE_COPY, SOURCE_CHANGED_CONFLICT, SOURCE_VERSION_CONFLICT,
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
fn a_source_read_failure_reports_retryability_without_a_target() {
    let retryable = PresentationSaveResponse::write_failed(
        "deck-source-retry".to_string(),
        "source_read_failed",
        "Presentation saved, but the Drive copy was not updated".to_string(),
    )
    .with_failure_code("source_read_failed", true);
    let body = value(&retryable);
    assert_eq!(body["fidelity"].as_str(), Some("not_written"));
    assert_eq!(body["reason"].as_str(), Some("source_read_failed"));
    assert_eq!(body["code"].as_str(), Some("source_read_failed"));
    assert_eq!(body["retryable"].as_bool(), Some(true));
    assert!(body.get("target").is_none(), "a transient failure wrote no target");

    let inaccessible = PresentationSaveResponse::write_failed(
        "deck-source-denied".to_string(),
        "source_inaccessible",
        "Presentation saved, but the Drive copy was not updated".to_string(),
    )
    .with_failure_code("source_inaccessible", false);
    let body = value(&inaccessible);
    assert_eq!(body["code"].as_str(), Some("source_inaccessible"));
    assert_eq!(body["retryable"].as_bool(), Some(false));
    assert!(body.get("target").is_none(), "an inaccessible source wrote no target");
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

#[test]
fn applying_a_new_source_version_replaces_and_clears_stale_markers() {
    let mut binding = SourceBinding {
        version: Some("v1".to_string()),
        etag: Some("etag-old".to_string()),
        digest: Some("digest-old".to_string()),
        ..SourceBinding::default()
    };
    binding.apply_source_version(&SourceVersion {
        version: Some("v2".to_string()),
        etag: None,
        digest: Some("digest-new".to_string()),
    });
    assert_eq!(binding.version.as_deref(), Some("v2"));
    assert!(
        binding.etag.is_none(),
        "a marker absent from the new version must not survive as stale state"
    );
    assert_eq!(binding.digest.as_deref(), Some("digest-new"));
    binding.apply_source_version(&SourceVersion {
        digest: Some("digest-only".to_string()),
        ..SourceVersion::default()
    });
    assert!(binding.version.is_none());
    assert!(binding.etag.is_none());
    assert_eq!(binding.digest.as_deref(), Some("digest-only"));
}

#[test]
fn source_conflicts_publish_stable_codes_and_recovery_options() {
    let stored = SourceVersion {
        version: Some("v1".to_string()),
        etag: Some("etag-1".to_string()),
        digest: Some("digest-1".to_string()),
    };
    let incoming = SourceVersion {
        version: Some("v2".to_string()),
        etag: Some("etag-2".to_string()),
        digest: Some("digest-2".to_string()),
    };
    let reopen = SourceConflict::for_reopen(
        "deck-1",
        "bot.gbai",
        "users/user-a/deck.pptx",
        &stored,
        &incoming,
        42,
        Some(10),
    );
    assert_eq!(reopen.code, SOURCE_CHANGED_CONFLICT);
    assert_eq!(
        reopen.options,
        vec![
            CONFLICT_OPTION_REVIEW.to_string(),
            CONFLICT_OPTION_RELOAD.to_string(),
            CONFLICT_OPTION_SAVE_COPY.to_string(),
        ]
    );
    assert_eq!(reopen.stored_digest.as_deref(), Some("digest-1"));
    assert_eq!(reopen.incoming_digest.as_deref(), Some("digest-2"));
    assert_eq!(reopen.model_revision, Some(42));
    assert_eq!(reopen.baseline_revision, Some(10));
    assert!(reopen.pending_edits);

    let save = SourceConflict::for_save_conflict(
        "deck-1",
        "bot.gbai",
        "users/user-a/deck.pptx",
        &stored,
        &incoming,
        Some(43),
    );
    assert_eq!(save.code, SOURCE_VERSION_CONFLICT);
    for option in [
        CONFLICT_OPTION_SAVE_COPY,
        CONFLICT_OPTION_RELOAD,
        CONFLICT_OPTION_REVIEW,
    ] {
        assert!(save.options.iter().any(|value| value == option));
    }
    assert_eq!(save.stored_digest.as_deref(), Some("digest-1"));
    assert_eq!(save.incoming_digest.as_deref(), Some("digest-2"));
    assert_eq!(save.model_revision, Some(43));
    assert!(save.pending_edits);
}

#[test]
fn storage_errors_are_classified_missing_inaccessible_or_temporary() {
    for error in [
        "404 Not Found",
        "NoSuchKey",
        "NotFound",
        "no such object users/user-a/deck.pptx",
        "No such file: deck.pptx",
    ] {
        assert_eq!(
            storage_failure_kind(error),
            StorageFailureKind::Missing,
            "{error}"
        );
    }
    for error in [
        "403 AccessDenied",
        "401 Unauthorized",
        "Forbidden",
        "permission denied",
        "SignatureDoesNotMatch",
    ] {
        assert_eq!(
            storage_failure_kind(error),
            StorageFailureKind::Inaccessible,
            "{error}"
        );
    }
    for error in [
        "connection reset by peer",
        "request timed out after 30s",
        "503 Service Unavailable",
    ] {
        assert_eq!(
            storage_failure_kind(error),
            StorageFailureKind::Temporary,
            "{error}"
        );
    }
    assert!(is_not_found_error("NotFound"));
    assert!(!is_not_found_error("403 AccessDenied"));
}

#[test]
fn content_digest_is_stable_and_sensitive_to_the_bytes() {
    let first = content_digest(b"deck bytes");
    assert_eq!(first, content_digest(b"deck bytes"));
    assert_ne!(first, content_digest(b"changed deck bytes"));
    assert!(first.starts_with("v5:"));
}
