use super::classification::{
    classification_from_html, metadata_from_header, read_response, Decision, Grant, Policy,
};
use super::support::{
    count_matches, locale_key_value, occurrences, read, require_source, LOCALES,
};
use serde_json::{json, Map, Value};

fn classification_value(level: &str, extra: Option<Value>) -> Value {
    let mut map = Map::new();
    map.insert("level".to_string(), json!(level));
    map.insert("label".to_string(), json!(format!("Fixture {level}")));
    map.insert("exportAuthorized".to_string(), json!(false));
    map.insert("shareable".to_string(), json!(false));
    map.insert("audience".to_string(), json!([]));
    if let Some(Value::Object(extra_map)) = extra {
        for (key, value) in extra_map {
            map.insert(key, value);
        }
    }
    Value::Object(map)
}

fn header_response(headers: &[(&str, &str)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect()
}

fn normalize_outcome(input: &Value, kind: &str) -> Value {
    let object = input.as_object().cloned().unwrap_or_default();
    let ok = object.get("success") != Some(&json!(false));
    json!({
        "kind": if kind == "export" { "export" } else { "save" },
        "ok": ok,
        "classification": object.get("classification").cloned().unwrap_or(Value::Null),
    })
}

#[test]
fn classification_policy_copies_and_labels() {
    let english = Policy::new(false);
    assert_eq!(english.label_for("confidential"), "Confidential");
    let missing = english.evaluate(
        "preview",
        &english.normalize(&json!({})),
        &Grant::default(),
    );
    assert_eq!(missing.code.as_deref(), Some("classification_missing"));
    assert!(missing
        .explanation
        .as_deref()
        .unwrap_or("")
        .contains("no classification"));
    assert_eq!(
        english.message_for_code("classification_missing"),
        missing.explanation
    );

    let localized = Policy::new(true);
    assert_eq!(
        localized.label_for("restricted"),
        "T:artifact-classification-level-restricted"
    );
    let labelled = localized.evaluate(
        "preview",
        &localized.normalize(&json!({ "level": "restricted", "label": "" })),
        &Grant {
            view: true,
            ..Grant::default()
        },
    );
    assert_eq!(labelled.code.as_deref(), Some("classification_label_missing"));
    assert_eq!(
        labelled.explanation.as_deref(),
        Some("T:artifact-classification-label-missing")
    );
    assert_eq!(
        labelled.alternative.as_deref(),
        Some("T:artifact-classification-label-missing-alt")
    );
    assert_eq!(
        localized.alternative_for_code("artifact_export_policy_denied"),
        Some("T:artifact-classification-export-policy-alt".to_string())
    );
    let audience = localized.evaluate(
        "reshare",
        &localized.normalize(&classification_value(
            "confidential",
            Some(json!({ "label": "Brief", "shareable": true })),
        )),
        &Grant {
            view: true,
            reshare: true,
            ..Grant::default()
        },
    );
    assert_eq!(
        audience.explanation.as_deref(),
        Some("T:artifact-classification-reshare-audience")
    );
}

#[test]
fn classification_artifact_wire_and_thumbnail() {
    let policy = Policy::new(false);
    let empty = classification_from_html(&policy, "<div class=\"gb-office-preview\">body</div>");
    assert!(empty.is_none());
    let preview = classification_from_html(
        &policy,
        "<div class=\"gb-office-preview\" data-classification=\"restricted\" data-classification-label=\"Project &lt;X&gt; &#x27;Y&#x27;\" data-watermark=\"PROJECT &amp; X\"><span class=\"gb-classification-badge\">Project &lt;X&gt;</span></div>",
    );
    let preview = match preview {
        Some(value) => value,
        None => {
            assert!(false, "preview classification missing");
            return;
        }
    };
    assert_eq!(preview.level.as_deref(), Some("restricted"));
    assert_eq!(preview.label.as_deref(), Some("Project <X> 'Y'"));
    assert_eq!(preview.watermark.as_deref(), Some("PROJECT & X"));

    let metadata = json!({
        "artifact": "export",
        "classification": "confidential",
        "label": "Customer data",
        "durable": true,
        "downgraded": false
    });
    let metadata_text = metadata.to_string();
    let headers = header_response(&[("x-gb-artifact-metadata", metadata_text.as_str())]);
    let parsed = metadata_from_header(&policy, &headers);
    assert_eq!(
        parsed.as_ref().and_then(|value| value["label"].as_str()),
        Some("Customer data")
    );
    let read = read_response(&policy, &headers).unwrap_or_default();
    assert_eq!(read.level.as_deref(), Some("confidential"));
    assert_eq!(read.label.as_deref(), Some("Customer data"));
    assert!(metadata_from_header(&policy, &header_response(&[])).is_none());
    let invalid = read_response(
        &policy,
        &header_response(&[("x-gb-artifact-metadata", "{bad")]),
    )
    .unwrap_or_default();
    assert_eq!(invalid.code.as_deref(), Some("classification_invalid"));

    let watermarked = policy.normalize(&classification_value(
        "restricted",
        Some(json!({
            "label": "Project <X>",
            "watermark": "PROJECT & X",
            "exportAuthorized": true
        })),
    ));
    let decision: Decision = policy.evaluate(
        "thumbnail",
        &watermarked,
        &Grant {
            view: true,
            ..Grant::default()
        },
    );
    assert_eq!(decision.outcome, "downgrade");
    let metadata = match decision.metadata {
        Some(metadata) => metadata,
        None => {
            assert!(false, "thumbnail decision metadata missing");
            return;
        }
    };
    assert!(metadata.downgraded);
    let banner = policy.banner_html(&metadata);
    assert!(banner.contains("Project &lt;X&gt;"));
    assert!(banner.contains("PROJECT &amp; X"));
    assert!(banner.contains("role=\"status\" aria-live=\"polite\""));
    assert!(banner.contains("data-artifact-classified=\"1\""));
}

const DRIVE_KEYS: [&str; 21] = [
    "artifact-classification-downgrade",
    "artifact-classification-missing",
    "artifact-classification-expired",
    "artifact-classification-level-public",
    "artifact-classification-level-internal",
    "artifact-classification-level-confidential",
    "artifact-classification-level-restricted",
    "artifact-classification-unknown",
    "artifact-classification-view-denied",
    "artifact-classification-expiry-missing",
    "artifact-classification-label-missing",
    "artifact-classification-label-missing-alt",
    "artifact-classification-search-excerpt",
    "artifact-classification-search-excerpt-alt",
    "artifact-classification-reshare-policy",
    "artifact-classification-reshare-audience",
    "artifact-classification-print-denied",
    "artifact-classification-download-denied",
    "artifact-classification-export-denied",
    "artifact-classification-export-policy",
    "artifact-classification-export-policy-alt",
];

const SAVE_KEYS: [&str; 2] = [
    "office-save-classification-export",
    "office-save-classification-downgrade",
];

fn values_for(locale: &str, file: &str, keys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for key in keys {
        let value = locale_key_value(locale, file, key).unwrap_or_default();
        assert!(
            !value.trim().is_empty(),
            "botlib/locales/{locale}/{file} has {key}"
        );
        out.push(value);
    }
    out
}

#[test]
fn classification_catalogs_cover_all_locales() {
    let english_drive = values_for("en", "ui-drive.ftl", &DRIVE_KEYS);
    let english_save = values_for("en", "office-save.ftl", &SAVE_KEYS);
    for locale in LOCALES {
        if *locale == "en" {
            continue;
        }
        let drive = values_for(*locale, "ui-drive.ftl", &DRIVE_KEYS);
        let save = values_for(*locale, "office-save.ftl", &SAVE_KEYS);
        let translated = drive
            .iter()
            .zip(english_drive.iter())
            .filter(|(value, english)| value != english)
            .count();
        assert!(
            translated >= 15,
            "{locale} translates the classification copy ({translated}/{})",
            DRIVE_KEYS.len()
        );
        for (index, key) in SAVE_KEYS.iter().enumerate() {
            assert_ne!(
                save[index], english_save[index],
                "{locale} translates {key}"
            );
        }
    }
    assert!(english_save[0].contains("{label}"));
    assert!(english_save[1].contains("{label}"));
    for locale in LOCALES {
        let text = read(&format!("botlib/locales/{locale}/office-save.ftl"));
        assert_eq!(
            occurrences(&text, "office-save-classification-export"),
            1,
            "{locale} declares the export notice once"
        );
    }
}

#[test]
fn classification_shipped_wiring_checks() {
    let drive_api = read("botui/ui/suite/drive/modules/02_api.js");
    require_source(
        &drive_api,
        &["classificationFromHtml", "stampDriveClassification", "messageForCode"],
        "drive preview API",
    );
    let render = read("botui/ui/suite/drive/modules/06_render.js");
    assert_eq!(
        count_matches(&render, r"\+ driveClassificationAttributes\(file\) \+"),
        2,
        "both grid card and list row emit classifier attributes"
    );
    assert!(render.contains("file.classification"));
    let preview = read("botui/ui/suite/drive/modules/08_preview.js");
    assert!(preview.contains("classification: classification"));
    let docs_export = read("botui/ui/suite/docs/docs-export-helpers.js");
    assert!(docs_export.contains("messageForCode") && docs_export.contains("alternativeForCode"));
    assert!(docs_export.contains("exportHeaders = response.headers"));
    let notice = read("botui/ui/suite/js/office-save-notice.js");
    assert!(notice.contains("x-gb-artifact-metadata"));
    assert!(notice.contains("classificationLine"));
    let outcome_source = read("botui/ui/suite/js/office-save-outcome.js");
    assert!(outcome_source.contains("classification: response.classification || null"));
    let outcome = normalize_outcome(
        &json!({
            "success": true,
            "classification": { "classification": "confidential", "label": "Customer data" }
        }),
        "export",
    );
    assert_eq!(outcome["classification"]["label"], json!("Customer data"));
    let shell = read("botserver/crates/botdocs/src/preview/shell.rs");
    assert!(shell.contains("data-classification-label"));
    assert!(shell.contains("data-watermark"));
    assert!(read("botui/ui/suite/drive/styles/drive-file-meta.css")
        .contains(".gb-artifact-classification"));
}
