//! Artifact classification for the Sheets export/print surface (#3718).
//!
//! The workbook's enterprise policy already decides *whether* an export may
//! happen (`policy::deny_export`). This module projects the same policy into
//! the shared derived-artifact rules so the downloaded file and the print
//! preview carry the label/watermark the policy requires.

use axum::http::{HeaderMap, HeaderValue};
use botsecurity_core::artifact_classification::{
    evaluate, ArtifactDenial, ArtifactGrant, ArtifactKind, ArtifactMetadata, Classification,
    ClassificationLevel,
};
use botsheet_core::types::{enterprise_policy, ExportPolicy, ExternalShare};
use chrono::Utc;

fn level_of(level: botsheet_core::types::ClassificationLevel) -> ClassificationLevel {
    match level {
        botsheet_core::types::ClassificationLevel::Public => ClassificationLevel::Public,
        botsheet_core::types::ClassificationLevel::Internal => ClassificationLevel::Internal,
        botsheet_core::types::ClassificationLevel::Confidential => ClassificationLevel::Confidential,
        botsheet_core::types::ClassificationLevel::Restricted => ClassificationLevel::Restricted,
    }
}

/// Build the classification object for a workbook.
///
/// The policy does not store a tenant-authored label separate from the level,
/// so the level's own name is the authored label the sheet UI shows. The
/// watermark comes from the same policy and is only stamped when required.
fn classification_for(sheet_id: &str) -> Classification {
    let policy = enterprise_policy(sheet_id);
    let level = level_of(policy.classification.level);
    let mut classification = Classification::new(level);
    classification.label = Some(level.label().to_string());
    classification.watermark = policy
        .watermark
        .required
        .then(|| policy.watermark.text.trim().to_string())
        .filter(|text| !text.is_empty());
    classification.export_authorized = matches!(policy.classification.export_policy, ExportPolicy::Allow);
    classification.shareable = matches!(policy.external_share, ExternalShare::Allow);
    classification.cleanup_rule = Some(format!(
        "audit-retention:{}d",
        policy.audit.retention_days
    ));
    classification.storage_owner = Some("workspace-owner".to_string());
    classification
}

/// The classification metadata for one workbook artifact.
pub fn artifact_metadata(
    sheet_id: &str,
    kind: ArtifactKind,
) -> Result<ArtifactMetadata, ArtifactDenial> {
    let classification = classification_for(sheet_id);
    // The handler has already resolved read access and the export/print gate.
    // The grant here mirrors that decision; the source policy is still asked
    // separately by `evaluate`.
    let grant = ArtifactGrant {
        view: true,
        edit: true,
        download: true,
        print: true,
        export: true,
        reshare: false,
    };
    match evaluate(kind, &classification, &grant, Utc::now()) {
        botsecurity_core::artifact_classification::ArtifactDecision::Allow(metadata)
        | botsecurity_core::artifact_classification::ArtifactDecision::Downgrade(metadata) => {
            Ok(metadata)
        }
        botsecurity_core::artifact_classification::ArtifactDecision::Deny(denial) => Err(denial),
    }
}

/// Add the non-sensitive classifier headers to a download or preview response.
pub fn insert_headers(headers: &mut HeaderMap, metadata: &ArtifactMetadata) {
    headers.insert(
        "x-gb-classification-level",
        HeaderValue::from_static(metadata.classification.as_str()),
    );
    if let Ok(label) = HeaderValue::from_str(&metadata.label) {
        headers.insert("x-gb-classification-label", label);
    }
    if let Some(watermark) = metadata.watermark.as_deref() {
        if let Ok(value) = HeaderValue::from_str(watermark) {
            headers.insert("x-gb-classification-watermark", value);
        }
    }
    headers.insert(
        "x-gb-artifact-class",
        HeaderValue::from_static(metadata.artifact),
    );
    if metadata.downgraded {
        headers.insert(
            "x-gb-artifact-downgraded",
            HeaderValue::from_static("true"),
        );
    }
    if let Ok(json) = serde_json::to_string(metadata) {
        if let Ok(value) = HeaderValue::from_str(&json) {
            headers.insert("x-gb-artifact-metadata", value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsheet_core::types::{
        set_enterprise_policy, ClassificationPolicy, ClassificationLevel as SheetLevel,
        WatermarkPolicy,
    };

    fn sheet(id: &str) -> String {
        let id = format!("artifact-test-{id}");
        let mut policy = botsheet_core::types::EnterprisePolicy::default();
        policy.classification = ClassificationPolicy {
            level: SheetLevel::Confidential,
            export_policy: ExportPolicy::Allow,
        };
        policy.watermark = WatermarkPolicy {
            required: true,
            text: "ACME CONFIDENTIAL".to_string(),
        };
        set_enterprise_policy(&id, policy);
        id
    }

    #[test]
    fn the_export_carries_the_policy_label_and_watermark() {
        let id = sheet("export");
        let metadata = artifact_metadata(&id, ArtifactKind::Export).unwrap();
        assert_eq!(metadata.classification, ClassificationLevel::Confidential);
        assert_eq!(metadata.label, "Confidential");
        assert_eq!(metadata.watermark.as_deref(), Some("ACME CONFIDENTIAL"));
        assert!(metadata.durable);
        let mut headers = HeaderMap::new();
        insert_headers(&mut headers, &metadata);
        assert_eq!(headers["x-gb-classification-level"], "confidential");
        assert_eq!(headers["x-gb-classification-label"], "Confidential");
        assert_eq!(headers["x-gb-classification-watermark"], "ACME CONFIDENTIAL");
    }

    #[test]
    fn a_denied_export_policy_is_not_export_authorized() {
        let id = sheet("denied");
        let mut policy = enterprise_policy(&id);
        policy.classification.export_policy = ExportPolicy::Deny;
        set_enterprise_policy(&id, policy);
        let denial = artifact_metadata(&id, ArtifactKind::Export).unwrap_err();
        assert_eq!(
            denial.code,
            botsecurity_core::artifact_classification::codes::EXPORT_POLICY_DENIED
        );
    }

    #[test]
    fn a_print_preview_is_a_hosted_pdf_artifact() {
        let id = sheet("print");
        let metadata = artifact_metadata(&id, ArtifactKind::Pdf).unwrap();
        assert!(!metadata.durable);
        assert_eq!(metadata.watermark.as_deref(), Some("ACME CONFIDENTIAL"));
    }
}
