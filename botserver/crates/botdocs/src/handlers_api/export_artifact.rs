//! #3718 — classify Docs export artifacts before bytes leave the server.
//!
//! Docs stores its classification in the document sidecar (`meta.json`) and
//! returns it on `Document.classification`. The export ACL is the source
//! policy for export permission; the classifier supplies the label, watermark
//! and sharing rules.
//!
//! Missing classification is a typed `422 classification_missing`: an export is
//! a durable artifact, so it is never emitted with an implicit public label.

use crate::state::DocState;
use crate::types::Document;
use botsecurity_core::artifact_classification::{
    evaluate, ArtifactDecision, ArtifactGrant, ArtifactKind, ArtifactMetadata, Classification,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::Json;
use std::sync::Arc;

/// Resolve the source classification and apply the export rule.
pub(crate) fn export_classification(
    doc: &Document,
    kind: ArtifactKind,
) -> Result<(Classification, ArtifactMetadata), (StatusCode, Json<serde_json::Value>)> {
    let value = doc.classification.as_ref().ok_or_else(|| {
        refusal(
            "classification_missing",
            "The document has no classification; the export was not produced.",
            Some("Set the document classification, then retry the export."),
        )
    })?;
    let mut classification = Classification::from_metadata(value).map_err(|error| {
        refusal(
            error.code(),
            &error.to_string(),
            Some("Correct the document classification, then retry the export."),
        )
    })?;
    // Docs has no separate enterprise-policy editor: the export ACL is the
    // source policy, and `load_export_document` has already allowed it. An
    // explicit `exportAuthorized: false` in the sidecar still wins, so a
    // classification that forbids export is never overridden by the ACL.
    if explicitly_denies_export(value) {
        return Err(refusal(
            "artifact_export_policy_denied",
            "The source classification policy does not authorize export.",
            Some("Ask the document owner for an export-approved copy."),
        ));
    }
    classification.export_authorized = true;

    let grant = ArtifactGrant {
        view: true,
        edit: true,
        download: true,
        print: true,
        export: true,
        reshare: false,
    };
    match evaluate(kind, &classification, &grant, chrono::Utc::now()) {
        ArtifactDecision::Allow(metadata) | ArtifactDecision::Downgrade(metadata) => {
            Ok((classification, metadata))
        }
        ArtifactDecision::Deny(denial) => Err(refusal(
            denial.code,
            &denial.explanation,
            denial.alternative.as_deref(),
        )),
    }
}

/// Add the classifier headers to an already-built download response.
pub(crate) fn insert_headers(headers: &mut HeaderMap, metadata: &ArtifactMetadata) {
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
    if let Ok(json) = serde_json::to_string(metadata) {
        if let Ok(value) = HeaderValue::from_str(&json) {
            headers.insert("x-gb-artifact-metadata", value);
        }
    }
}

/// True when the classifier explicitly forbids export. An absent field is not
/// a denial; the Docs export ACL is the source policy in that case.
fn explicitly_denies_export(value: &serde_json::Value) -> bool {
    fn denies(object: &serde_json::Value) -> bool {
        object
            .get("exportAuthorized")
            .or_else(|| object.get("export_authorized"))
            .and_then(serde_json::Value::as_bool)
            == Some(false)
    }
    denies(value)
        || value
            .get("classification")
            .is_some_and(denies)
}

fn refusal(
    code: &str,
    explanation: &str,
    alternative: Option<&str>,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({
            "error": explanation,
            "code": code,
            "alternative": alternative,
        })),
    )
}

/// #3718 — a sidecar written before classification existed can still recover
/// the label from the package saved beside the HTML. This is a source read, not
/// a default: a package without custom properties leaves the document
/// unclassified and the export gate refuses it.
pub(crate) async fn resolve_package_classification(
    state: &Arc<DocState>,
    doc: &mut crate::types::Document,
) {
    if doc.classification.is_some() {
        return;
    }
    let Some(path) = doc
        .storage_path
        .strip_suffix(".html")
        .map(|stem| format!("{stem}.docx"))
    else {
        return;
    };
    let key = path
        .strip_prefix(&format!("{}/", state.bucket_name))
        .unwrap_or(&path)
        .to_string();
    let Ok(bytes) = state.drive.get_object(&state.bucket_name, &key).await else {
        return;
    };
    if let Ok(classification) =
        botsecurity_core::artifact_classification::read_ooxml_classification(&bytes)
    {
        if let Ok(value) = serde_json::to_value(classification) {
            doc.classification = Some(value);
        }
    }
}
