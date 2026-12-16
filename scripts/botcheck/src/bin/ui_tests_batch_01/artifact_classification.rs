//! Rust port of the classification policy in
//! `botui/ui/suite/js/artifact-classification.js` (#3718).
//!
//! The JavaScript test runs the shipped policy in a VM. This module mirrors
//! the policy functions (`normalize`, `evaluate`, `bannerHtml`, `readResponse`,
//! `decorateThumbnails`) with serde_json for the header payload, so the same
//! fixture matrix can run as Rust tests. The accompanying test also asserts
//! that the browser module still exports the contracted API.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Public,
    Internal,
    Confidential,
    Restricted,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Public => "public",
            Level::Internal => "internal",
            Level::Confidential => "confidential",
            Level::Restricted => "restricted",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Level::Public => 0,
            Level::Internal => 1,
            Level::Confidential => 2,
            Level::Restricted => 3,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Input {
    pub level: Option<String>,
    pub label: Option<String>,
    pub watermark: Option<String>,
    pub export_authorized: bool,
    pub shareable: bool,
    pub audience: Vec<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Classification {
    pub missing: bool,
    pub code: Option<String>,
    pub level: Option<Level>,
    pub label: Option<String>,
    pub watermark: Option<String>,
    pub export_authorized: bool,
    pub shareable: bool,
    pub audience: Vec<String>,
    pub expires_at: Option<String>,
    pub source_revision: Option<String>,
    pub storage_owner: Option<String>,
    pub cleanup_rule: Option<String>,
}

impl Classification {
    pub fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Grant {
    pub view: bool,
    pub edit: bool,
    pub download: bool,
    pub print: bool,
    pub export: bool,
    pub reshare: bool,
}

#[derive(Debug, Clone)]
pub struct Metadata {
    pub artifact: String,
    pub classification: String,
    pub label: String,
    pub watermark: Option<String>,
    pub source_revision: Option<String>,
    pub audience: Vec<String>,
    pub expires_at: Option<String>,
    pub storage_owner: Option<String>,
    pub cleanup_rule: Option<String>,
    pub durable: bool,
    pub downgraded: bool,
}

#[derive(Debug, Clone)]
pub struct Decision {
    pub outcome: &'static str,
    pub code: Option<&'static str>,
    pub metadata: Option<Metadata>,
    pub alternative: Option<String>,
}

const HOSTED: [&str; 4] = ["thumbnail", "preview", "pdf", "presentation_preview"];
const DURABLE: [&str; 3] = ["attachment", "version", "export"];
const LABELLED: [&str; 7] = [
    "thumbnail",
    "preview",
    "pdf",
    "presentation_preview",
    "attachment",
    "version",
    "export",
];

pub fn parse_level(value: &str) -> Option<Level> {
    let normalised = value
        .trim()
        .to_ascii_lowercase()
        .replace('_', " ")
        .replace('-', " ");
    match normalised.as_str() {
        "unclassified" | "open" | "shareable" => Some(Level::Public),
        "general" | "company" | "company internal" => Some(Level::Internal),
        "private" | "secret" | "company confidential" => Some(Level::Confidential),
        "highly confidential" | "top secret" | "top secret restricted" => Some(Level::Restricted),
        "public" => Some(Level::Public),
        "internal" => Some(Level::Internal),
        "confidential" => Some(Level::Confidential),
        "restricted" => Some(Level::Restricted),
        _ => None,
    }
}

pub fn label_for(level: Level) -> &'static str {
    match level {
        Level::Public => "Public",
        Level::Internal => "Internal",
        Level::Confidential => "Confidential",
        Level::Restricted => "Restricted",
    }
}

fn text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
}

fn text_string(value: &str) -> Option<String> {
    text(Some(value))
}

pub fn normalize(input: &Input) -> Classification {
    let Some(raw_level) = text(input.level.as_deref()) else {
        return Classification {
            missing: true,
            code: Some("classification_missing".to_string()),
            ..Classification::default()
        };
    };
    let Some(level) = parse_level(&raw_level) else {
        return Classification {
            missing: false,
            code: Some("classification_unknown".to_string()),
            ..Classification::default()
        };
    };
    let mut label = text(input.label.as_deref());
    if label.is_none() && level.rank() < Level::Confidential.rank() {
        label = Some(label_for(level).to_string());
    }
    let audience = input
        .audience
        .iter()
        .filter_map(|entry| text_string(entry))
        .collect::<Vec<_>>();
    Classification {
        missing: false,
        code: None,
        level: Some(level),
        label,
        watermark: text(input.watermark.as_deref()),
        export_authorized: input.export_authorized,
        shareable: input.shareable,
        audience,
        expires_at: text(input.expires_at.as_deref()),
        source_revision: None,
        storage_owner: None,
        cleanup_rule: None,
    }
}

fn alternative_for(code: &str) -> Option<String> {
    match code {
        "classification_label_missing" => Some(
            "Ask the document owner to set the classification label, then retry.".to_string(),
        ),
        "artifact_search_excerpt_denied" => Some(
            "Open the labeled preview instead of indexing an excerpt.".to_string(),
        ),
        "artifact_export_policy_denied" => Some(
            "Ask the document owner for an export-approved copy.".to_string(),
        ),
        _ => None,
    }
}

fn deny(code: &'static str) -> Decision {
    Decision {
        outcome: "deny",
        code: Some(code),
        metadata: None,
        alternative: alternative_for(code),
    }
}

fn valid_iso_utc(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 20 {
        return false;
    }
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':'), (19, b'Z')];
    for (index, expected) in separators {
        if bytes[index] != expected {
            return false;
        }
    }
    for (index, byte) in bytes.iter().enumerate() {
        if separators.iter().any(|(sep_index, _)| *sep_index == index) {
            continue;
        }
        if !byte.is_ascii_digit() {
            return false;
        }
    }
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    let hour: u32 = value[11..13].parse().unwrap_or(99);
    let minute: u32 = value[14..16].parse().unwrap_or(99);
    let second: u32 = value[17..19].parse().unwrap_or(99);
    (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second <= 60
}

fn expired(classification: &Classification, now: &str) -> bool {
    let Some(expires_at) = classification.expires_at.as_deref() else {
        return false;
    };
    if !valid_iso_utc(expires_at) {
        return true;
    }
    if !valid_iso_utc(now) {
        return false;
    }
    expires_at <= now
}

fn metadata_for(artifact: &str, classification: &Classification, downgraded: bool) -> Metadata {
    let level = classification.level.unwrap_or(Level::Public);
    let label = classification
        .label
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| label_for(level).to_string());
    Metadata {
        artifact: artifact.to_string(),
        classification: level.as_str().to_string(),
        label,
        watermark: classification.watermark.clone(),
        source_revision: classification.source_revision.clone(),
        audience: classification.audience.clone(),
        expires_at: classification.expires_at.clone(),
        storage_owner: classification.storage_owner.clone(),
        cleanup_rule: classification.cleanup_rule.clone(),
        durable: DURABLE.contains(&artifact),
        downgraded,
    }
}

pub fn evaluate(
    artifact: &str,
    classification: Option<&Classification>,
    grant: Grant,
    now: &str,
) -> Decision {
    let Some(classification) = classification else {
        return deny("classification_missing");
    };
    if classification.missing {
        return deny("classification_missing");
    }
    if classification.code() == Some("classification_unknown") {
        return deny("classification_unknown");
    }
    if !grant.view {
        return deny("artifact_view_denied");
    }
    let level = classification.level.unwrap_or(Level::Public);
    if HOSTED.contains(&artifact) && expired(classification, now) {
        return deny("artifact_preview_expired");
    }
    if artifact == "temporary_export" && classification.expires_at.is_none() {
        return deny("artifact_expiry_missing");
    }
    let loose_label = classification
        .label
        .as_deref()
        .map(str::trim)
        .map(|value| !value.is_empty())
        .unwrap_or(false);
    if LABELLED.contains(&artifact) && level.rank() >= Level::Confidential.rank() && !loose_label {
        return deny("classification_label_missing");
    }
    if artifact == "search_excerpt" && level.rank() >= Level::Confidential.rank() {
        return deny("artifact_search_excerpt_denied");
    }
    if artifact == "reshare" && (!grant.reshare || !classification.shareable) {
        return deny("artifact_reshare_denied");
    }
    if artifact == "reshare" && classification.audience.is_empty() {
        return deny("artifact_reshare_denied");
    }
    if artifact == "pdf" && !grant.print {
        return deny("artifact_print_denied");
    }
    if (artifact == "attachment" || artifact == "version") && !grant.download {
        return deny("artifact_download_denied");
    }
    if artifact == "export" || artifact == "temporary_export" {
        if !grant.export {
            return deny("artifact_export_denied");
        }
        if !classification.export_authorized {
            return deny("artifact_export_policy_denied");
        }
    }
    if artifact == "thumbnail"
        && level.rank() >= Level::Confidential.rank()
        && classification
            .watermark
            .as_deref()
            .map(str::trim)
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    {
        return Decision {
            outcome: "downgrade",
            code: None,
            metadata: Some(metadata_for(artifact, classification, true)),
            alternative: None,
        };
    }
    Decision {
        outcome: "allow",
        code: None,
        metadata: Some(metadata_for(artifact, classification, false)),
        alternative: None,
    }
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn banner_html(metadata: &Metadata) -> String {
    let watermark = match metadata.watermark.as_deref() {
        Some(value) if !value.trim().is_empty() => format!(
            "<span class=\"gb-artifact-classification-watermark\">{}</span>",
            escape_html(value)
        ),
        _ => String::new(),
    };
    let downgrade_text = "Label shown; the full watermark applies to the preview and export.";
    let downgrade = if metadata.downgraded {
        format!(
            "<span class=\"gb-artifact-classification-downgrade\">{}</span>",
            escape_html(downgrade_text)
        )
    } else {
        String::new()
    };
    format!(
        "<div class=\"gb-artifact-classification\" role=\"status\" aria-live=\"polite\" data-artifact-classified=\"1\" data-classification=\"{}\" data-artifact=\"{}\"><span class=\"gb-artifact-classification-badge\">{}</span>{}{}</div>",
        escape_html(&metadata.classification),
        escape_html(&metadata.artifact),
        escape_html(&metadata.label),
        downgrade,
        watermark
    )
}

fn json_string_field(value: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return Some(text.trim().to_string());
            }
        }
    }
    None
}

fn json_bool_field(value: &Value, keys: &[&str]) -> bool {
    keys.iter()
        .any(|key| value.get(*key).and_then(Value::as_bool) == Some(true))
}

fn normalize_json(value: &Value) -> Classification {
    if let Some(nested) = value.get("classification") {
        if nested.is_object() {
            return normalize_json(nested);
        }
    }
    if value.is_string() {
        let mut input = Input::default();
        input.level = value.as_str().map(|entry| entry.to_string());
        return normalize(&input);
    }
    if !value.is_object() {
        return Classification {
            missing: true,
            code: Some("classification_missing".to_string()),
            ..Classification::default()
        };
    }
    let mut audience = Vec::new();
    if let Some(items) = value.get("audience").and_then(Value::as_array) {
        for item in items {
            if let Some(entry) = item.as_str() {
                if let Some(cleaned) = text_string(entry) {
                    audience.push(cleaned);
                }
            }
        }
    } else if let Some(raw) = value.get("audience").and_then(Value::as_str) {
        for entry in raw.split(|ch| ch == ';' || ch == ',') {
            if let Some(cleaned) = text_string(entry) {
                audience.push(cleaned);
            }
        }
    }
    let input = Input {
        level: json_string_field(
            value,
            &[
                "level",
                "classificationLevel",
                "sensitivity",
                "sensitivityLevel",
                "classification",
                "label",
            ],
        ),
        label: json_string_field(
            value,
            &["label", "displayName", "classificationLabel", "sensitivityLabel"],
        ),
        watermark: json_string_field(value, &["watermark", "watermarkText"]),
        export_authorized: json_bool_field(value, &["exportAuthorized", "export_authorized"]),
        shareable: json_bool_field(value, &["shareable", "allowShare"]),
        audience,
        expires_at: json_string_field(value, &["expiresAt", "expires_at"]),
    };
    normalize(&input)
}

pub fn read_response(raw: Option<&str>) -> Option<Classification> {
    let raw = raw?;
    if raw.is_empty() {
        return None;
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(value) => Some(normalize_json(&value)),
        Err(_) => Some(Classification {
            missing: true,
            code: Some("classification_invalid".to_string()),
            ..Classification::default()
        }),
    }
}

#[derive(Debug, Clone)]
pub struct ThumbNode {
    pub classification: Option<String>,
    pub label: Option<String>,
    pub watermark: Option<String>,
    pub already_classified: bool,
    pub inserted_html: Option<String>,
    pub marked: bool,
}

pub fn decorate_thumbnail_node(node: &mut ThumbNode) -> bool {
    if node.already_classified {
        return false;
    }
    let input = Input {
        level: node.classification.clone(),
        label: node.label.clone(),
        watermark: node.watermark.clone(),
        ..Input::default()
    };
    let classification = normalize(&input);
    let decision = evaluate(
        "thumbnail",
        Some(&classification),
        Grant {
            view: true,
            ..Grant::default()
        },
        "2026-12-15T00:00:00Z",
    );
    if decision.outcome == "deny" {
        return false;
    }
    let Some(metadata) = decision.metadata else {
        return false;
    };
    node.inserted_html = Some(banner_html(&metadata));
    node.marked = true;
    true
}

pub fn decorate_thumbnails(nodes: &mut [ThumbNode]) -> usize {
    let mut count = 0;
    for node in nodes {
        if decorate_thumbnail_node(node) {
            count += 1;
        }
    }
    count
}
