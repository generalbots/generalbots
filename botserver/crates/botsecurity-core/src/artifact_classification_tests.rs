//! Offline policy matrix for #3718.
//!
//! Small synthetic fixtures only: no customer content, no storage, no clock.

use super::*;
use chrono::TimeZone;

fn at(seconds: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 15, 0, 0, seconds as u32)
        .single()
        .unwrap()
}

fn marked(label: &str) -> Classification {
    let mut classification = Classification::new(ClassificationLevel::Restricted);
    classification.label = Some(label.to_string());
    classification
}

#[test]
fn missing_metadata_never_defaults_to_public() {
    assert_eq!(
        Classification::from_metadata(&serde_json::json!({})),
        Err(ClassificationError::Missing)
    );
    assert_eq!(
        Classification::from_metadata(&serde_json::Value::Null),
        Err(ClassificationError::Missing)
    );
    assert_eq!(
        ClassificationError::Missing.code(),
        codes::MISSING
    );
}

#[test]
fn an_empty_string_is_missing_not_public() {
    assert_eq!(
        Classification::from_metadata(&serde_json::json!("   ")),
        Err(ClassificationError::UnknownLevel(String::new()))
    );
}

#[test]
fn explicit_levels_parse_from_every_supported_shape() {
    for level in [
        ClassificationLevel::Public,
        ClassificationLevel::Internal,
        ClassificationLevel::Confidential,
        ClassificationLevel::Restricted,
    ] {
        let string = serde_json::json!(level.as_str());
        assert_eq!(
            Classification::from_metadata(&string).unwrap().level,
            level
        );

        let nested = serde_json::json!({"classification": {"level": level.as_str(), "label": "Tenant label"}});
        let parsed = Classification::from_metadata(&nested).unwrap();
        assert_eq!(parsed.level, level);
        assert_eq!(parsed.visible_label(), "Tenant label");

        let flat = serde_json::json!({"level": level.as_str()});
        assert_eq!(Classification::from_metadata(&flat).unwrap().level, level);
    }
}

#[test]
fn an_unrecognised_level_fails_closed() {
    let error = Classification::from_metadata(&serde_json::json!({"level": "TS-SCI"})).unwrap_err();
    assert!(matches!(error, ClassificationError::UnknownLevel(_)));
    assert_eq!(error.code(), codes::UNKNOWN);
}

#[test]
fn export_requires_both_permission_and_source_policy() {
    let mut classification = Classification::new(ClassificationLevel::Internal);
    classification.export_authorized = true;

    let viewer_export = evaluate(
        ArtifactKind::Export,
        &classification,
        &ArtifactGrant::viewer().with_export(),
        at(0),
    );
    assert!(viewer_export.is_allowed());

    let denied = evaluate(
        ArtifactKind::Export,
        &classification,
        &ArtifactGrant::viewer(),
        at(0),
    );
    assert_eq!(denied.denial().unwrap().code, codes::EXPORT_DENIED);

    let mut policy_denied = Classification::new(ClassificationLevel::Internal);
    policy_denied.export_authorized = false;
    let decision = evaluate(
        ArtifactKind::Export,
        &policy_denied,
        &ArtifactGrant::viewer().with_export(),
        at(0),
    );
    assert_eq!(
        decision.denial().unwrap().code,
        codes::EXPORT_POLICY_DENIED
    );
    assert!(decision.denial().unwrap().alternative.is_some());
}

#[test]
fn print_and_export_are_independent_permissions() {
    let mut classification = Classification::new(ClassificationLevel::Internal);
    classification.export_authorized = true;
    let grant = ArtifactGrant::viewer().with_export();

    let print = evaluate(ArtifactKind::Pdf, &classification, &grant, at(0));
    assert_eq!(print.denial().unwrap().code, codes::PRINT_DENIED);

    let export = evaluate(ArtifactKind::Export, &classification, &grant, at(0));
    assert!(export.is_allowed());
}

#[test]
fn a_restricted_preview_needs_the_authored_label() {
    let classification = Classification::new(ClassificationLevel::Restricted);
    let decision = evaluate(
        ArtifactKind::Preview,
        &classification,
        &ArtifactGrant::viewer(),
        at(0),
    );
    assert_eq!(
        decision.denial().unwrap().code,
        codes::LABEL_REQUIRED
    );

    let labelled = marked("Project X");
    let decision = evaluate(
        ArtifactKind::Preview,
        &labelled,
        &ArtifactGrant::viewer(),
        at(0),
    );
    let metadata = decision.metadata().unwrap();
    assert_eq!(metadata.label, "Project X");
    assert_eq!(metadata.classification, ClassificationLevel::Restricted);
}

#[test]
fn a_thumbnail_without_the_watermark_is_marked_as_a_downgrade() {
    let mut classification = marked("Project X");
    classification.watermark = Some("PROJECT X - INTERNAL USE".to_string());
    let decision = evaluate(
        ArtifactKind::Thumbnail,
        &classification,
        &ArtifactGrant::viewer(),
        at(0),
    );
    assert!(matches!(decision, ArtifactDecision::Downgrade(_)));
    let metadata = decision.metadata().unwrap();
    assert!(metadata.downgraded);
    assert_eq!(metadata.label, "Project X");
}

#[test]
fn a_search_excerpt_never_strips_a_confidential_label() {
    let classification = marked("Project X");
    let decision = evaluate(
        ArtifactKind::SearchExcerpt,
        &classification,
        &ArtifactGrant::viewer(),
        at(0),
    );
    assert_eq!(
        decision.denial().unwrap().code,
        codes::SEARCH_EXCERPT_DENIED
    );
    assert!(decision.denial().unwrap().alternative.is_some());

    let public = Classification::new(ClassificationLevel::Public);
    let allowed = evaluate(
        ArtifactKind::SearchExcerpt,
        &public,
        &ArtifactGrant::viewer(),
        at(0),
    );
    assert!(allowed.is_allowed());
}

#[test]
fn an_expired_hosted_preview_is_refused() {
    let mut classification = Classification::new(ClassificationLevel::Internal);
    classification.expires_at = Some(at(10));
    let decision = evaluate(
        ArtifactKind::Preview,
        &classification,
        &ArtifactGrant::viewer(),
        at(11),
    );
    assert_eq!(decision.denial().unwrap().code, codes::PREVIEW_EXPIRED);
}

#[test]
fn a_temporary_export_without_expiry_is_refused() {
    let mut classification = Classification::new(ClassificationLevel::Internal);
    classification.export_authorized = true;
    let decision = evaluate(
        ArtifactKind::TemporaryExport,
        &classification,
        &ArtifactGrant::viewer().with_export(),
        at(0),
    );
    assert_eq!(decision.denial().unwrap().code, codes::EXPIRY_MISSING);

    classification.expires_at = Some(at(600));
    let allowed = evaluate(
        ArtifactKind::TemporaryExport,
        &classification,
        &ArtifactGrant::viewer().with_export(),
        at(0),
    );
    assert!(allowed.is_allowed());
    assert!(allowed.metadata().unwrap().expires_at.is_some());
}

#[test]
fn reshare_needs_a_source_policy_and_a_named_audience() {
    let mut classification = Classification::new(ClassificationLevel::Confidential);
    classification.label = Some("Partner".to_string());
    classification.shareable = false;
    let denied = evaluate(
        ArtifactKind::Reshare,
        &classification,
        &ArtifactGrant::viewer().with_reshare(),
        at(0),
    );
    assert_eq!(denied.denial().unwrap().code, codes::RESHARE_DENIED);

    classification.shareable = true;
    let no_audience = evaluate(
        ArtifactKind::Reshare,
        &classification,
        &ArtifactGrant::viewer().with_reshare(),
        at(0),
    );
    assert_eq!(
        no_audience.denial().unwrap().code,
        codes::RESHARE_DENIED
    );

    classification.audience = vec!["partner@example.test".to_string()];
    let allowed = evaluate(
        ArtifactKind::Reshare,
        &classification,
        &ArtifactGrant::viewer().with_reshare(),
        at(0),
    );
    assert!(allowed.is_allowed());
    assert_eq!(
        allowed.metadata().unwrap().audience,
        vec!["partner@example.test".to_string()]
    );
}

#[test]
fn durable_copies_require_download_permission() {
    let classification = Classification::new(ClassificationLevel::Internal);
    for kind in [ArtifactKind::Attachment, ArtifactKind::Version] {
        let denied = evaluate(kind, &classification, &ArtifactGrant::viewer(), at(0));
        assert_eq!(denied.denial().unwrap().code, codes::DOWNLOAD_DENIED);
        let allowed = evaluate(
            kind,
            &classification,
            &ArtifactGrant::viewer().with_download(),
            at(0),
        );
        assert!(allowed.is_allowed());
        assert!(allowed.metadata().unwrap().durable);
    }
    assert!(!ArtifactKind::Preview.is_durable());
    assert!(ArtifactKind::Export.is_durable());
}

#[test]
fn metadata_keeps_lineage_but_no_content_slots() {
    let mut classification = marked("Project X");
    classification.source_revision = Some("abc123".to_string());
    classification.storage_owner = Some("security-owner".to_string());
    classification.cleanup_rule = Some("7d".to_string());
    classification.audience = vec!["reviewer@example.test".to_string()];
    let decision = evaluate(
        ArtifactKind::Preview,
        &classification,
        &ArtifactGrant::viewer(),
        at(0),
    );
    let metadata = decision.metadata().unwrap();
    assert_eq!(metadata.source_revision.as_deref(), Some("abc123"));
    assert_eq!(metadata.storage_owner.as_deref(), Some("security-owner"));
    assert_eq!(metadata.cleanup_rule.as_deref(), Some("7d"));
    let json = serde_json::to_string(metadata).unwrap();
    assert!(!json.contains("content"));
    assert!(!json.contains("token"));
    assert!(!json.contains("path"));
}

#[test]
fn a_denied_view_reads_no_other_rule() {
    let classification = Classification::new(ClassificationLevel::Internal);
    let decision = evaluate(
        ArtifactKind::Export,
        &classification,
        &ArtifactGrant::empty().with_export(),
        at(0),
    );
    assert_eq!(decision.denial().unwrap().code, codes::VIEW_DENIED);
}
