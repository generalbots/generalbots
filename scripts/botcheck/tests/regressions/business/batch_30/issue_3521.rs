use super::common::{assert_locale_keys, read_repo};
use serde_json::json;

#[path = "vision_model.rs"]
mod vision_model;

use self::vision_model::{
    digest_match, dimension_text, format_bytes, render_analysis, render_history,
    render_history_item, status_key, status_label,
};

#[test]
fn issue_3521_vision_evidence_model() -> Result<(), String> {
    let module = read_repo("botui/ui/suite/vision/modules/21_vision_evidence.js")?;
    assert!(module.contains("global.GBVisionEvidence ="));
    assert!(module.contains("function renderAnalysis(data, options)"));
    assert!(module.contains("function renderHistory(items, options)"));

    assert_eq!(status_key(Some("unsupported")), "unsupported");
    assert_eq!(status_key(Some("bogus")), "unknown");
    assert_eq!(status_label(Some("rejected")), "Not a recognised image");
    assert_eq!(format_bytes(Some(2048.0)), "2.0 KB");
    assert_eq!(dimension_text(Some(640.0), Some(480.0)), "640 × 480 px");
    assert_eq!(digest_match("abc", "abc"), "match");
    assert_eq!(digest_match("abc", "abd"), "mismatch");
    assert_eq!(digest_match("", "abd"), "unknown");

    let digest = "ab".repeat(32);
    let evidence = json!({
        "sha256": digest.clone(),
        "bytes": 2048,
        "declared_mime": "image/png",
        "detected_mime": "image/png",
        "format": "png",
        "width": 640,
        "height": 480
    });
    let analysis = render_analysis(
        &json!({
            "id": "run-1",
            "status": "unsupported",
            "kind": "ocr",
            "capability": "not_implemented",
            "engine": "none",
            "evidence": evidence.clone(),
            "labels": ["detected"],
            "confidence": "0.95",
            "parameters": {"filename": "receipt.png"},
            "created_at": "2026-12-13T10:00:00Z"
        }),
        Some("match"),
    );
    assert!(analysis.contains(&digest), "the full server digest is rendered");
    assert!(analysis.contains("640 × 480 px"), "the measured dimensions are rendered");
    assert!(analysis.contains("2.0 KB"), "the measured size is rendered");
    assert!(analysis.contains("None connected"), "the missing engine is explicit");
    assert!(analysis.contains("Matches the selected file"), "the client re-check is rendered");
    assert!(
        analysis.contains("No recognition engine is connected"),
        "the unsupported reason is explicit"
    );
    assert!(!analysis.contains("0.95"), "a stored confidence is never rendered");
    assert!(!analysis.contains("\"detected\""), "a stored label is never rendered");
    assert!(!analysis.contains("confidence"), "the review view has no confidence field");

    let legacy = render_analysis(
        &json!({"status": "completed", "labels": ["detected"], "confidence": "0.95"}),
        None,
    );
    assert!(legacy.contains("predates verifiable evidence"), "legacy rows are labelled as legacy");
    assert!(legacy.contains("No verifiable evidence"), "legacy rows render no evidence");
    assert!(!legacy.contains("0.95"), "legacy confidence is hidden");
    assert!(!legacy.contains(">detected<"), "legacy labels are hidden");

    let history = render_history(
        &[
            json!({"id": "run-1", "kind": "ocr", "status": "unsupported", "created_at": "2026-12-13T10:00:00Z", "evidence": evidence}),
            json!({"id": "run-2", "kind": "plates", "status": "rejected", "created_at": "2026-12-13T09:00:00Z"}),
        ],
        Some("run-1"),
    );
    assert!(history.contains("data-review-id=\"run-1\""), "the review row is selectable");
    assert!(history.contains("selected"), "the selected row is marked");
    assert!(history.contains(&digest[..12]), "the row keeps the digest prefix visible");
    assert!(history.contains("Not a recognised image"), "the row states the rejected status");

    let escaped = render_history_item(
        &json!({"id": "\"><script>", "kind": "ocr", "status": "rejected"}),
        false,
    );
    assert!(
        escaped.contains("&quot;&gt;&lt;script&gt;"),
        "review ids are escaped before rendering"
    );
    Ok(())
}

#[test]
fn issue_3521_vision_sources_and_locales() -> Result<(), String> {
    let page = read_repo("botui/ui/suite/vision/vision.html")?;
    assert!(page.contains("/suite/vision/modules/21_vision_evidence.js"));
    assert!(page.contains("id=\"btnBackToUpload\""));
    assert!(page.contains("data-i18n=\"vision-review-heading\""));

    let app = read_repo("botui/ui/suite/vision/vision.js")?;
    assert!(app.contains("window.GBVisionEvidence"));
    assert!(app.contains("renderHistory"));
    assert!(app.contains("clientDigest"));
    assert!(!app.contains("confidenceValue"));
    assert!(!app.contains("result-confidence"));

    let handlers = read_repo("botserver/crates/botvision/src/handlers.rs")?;
    assert!(handlers.contains("evidence::decode_data_url"));
    assert!(handlers.contains("evidence::inspect"));
    assert!(handlers.contains("(\"unsupported\", \"not_implemented\")"));
    assert!(handlers.contains("evidence,"));
    assert!(!handlers.contains("\"detected\""));
    assert!(!handlers.contains("Decimal::new(95"));

    let storage = read_repo("botserver/crates/botvision/src/storage.rs")?;
    assert!(storage.contains("ADD COLUMN IF NOT EXISTS evidence"));

    let manifest_text = read_repo("botserver/crates/botvision/Cargo.toml")?;
    assert!(manifest_text.contains("sha2 ="));
    assert!(manifest_text.contains("hex ="));
    let manifest: toml::Value =
        toml::from_str(&manifest_text).map_err(|error| format!("botvision Cargo.toml: {error}"))?;
    let dependencies = manifest
        .get("dependencies")
        .ok_or_else(|| "botvision dependencies missing".to_string())?;
    assert!(dependencies.get("sha2").is_some(), "the crate hashes evidence with sha2");
    assert!(dependencies.get("hex").is_some(), "the crate renders the digest as hex");

    assert_locale_keys(
        "botlib/locales/{locale}/suite-apps-extra.ftl",
        &[
            "vision-status-unsupported",
            "vision-status-rejected",
            "vision-status-unknown",
            "vision-evidence-heading",
            "vision-evidence-empty",
            "vision-evidence-sha256",
            "vision-evidence-bytes",
            "vision-evidence-dimensions",
            "vision-evidence-declared-type",
            "vision-evidence-detected-type",
            "vision-evidence-engine",
            "vision-evidence-engine-none",
            "vision-evidence-unavailable",
            "vision-evidence-file-match",
            "vision-evidence-matches",
            "vision-evidence-mismatch",
            "vision-evidence-not-compared",
            "vision-evidence-filename",
            "vision-evidence-recorded-at",
            "vision-evidence-raw",
            "vision-explanation-unsupported",
            "vision-explanation-rejected",
            "vision-explanation-unavailable",
            "vision-explanation-failed",
            "vision-explanation-completed",
            "vision-explanation-legacy",
            "vision-review-heading",
            "vision-review-hint",
            "vision-review-empty",
            "vision-review-recorded",
            "vision-review-back",
        ],
    )?;
    Ok(())
}
