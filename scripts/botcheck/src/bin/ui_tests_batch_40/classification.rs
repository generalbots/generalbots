use regex::Regex;
use serde_json::{json, Value};

pub const LEVELS: [&str; 4] = ["public", "internal", "confidential", "restricted"];
const LABELLED: [&str; 7] = [
    "thumbnail",
    "preview",
    "pdf",
    "presentation_preview",
    "attachment",
    "version",
    "export",
];

pub struct Policy {
    pub localized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Normalized {
    pub missing: bool,
    pub code: Option<String>,
    pub level: Option<String>,
    pub label: Option<String>,
    pub watermark: Option<String>,
    pub export_authorized: bool,
    pub shareable: bool,
    pub audience: Vec<String>,
    pub expires_at: Option<String>,
}

impl Default for Normalized {
    fn default() -> Self {
        Self {
            missing: false,
            code: None,
            level: None,
            label: None,
            watermark: None,
            export_authorized: false,
            shareable: false,
            audience: Vec::new(),
            expires_at: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub artifact: String,
    pub classification: String,
    pub label: Option<String>,
    pub watermark: Option<String>,
    pub downgraded: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Grant {
    pub view: bool,
    pub reshare: bool,
    pub print: bool,
    pub download: bool,
    pub export: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Decision {
    pub outcome: String,
    pub code: Option<String>,
    pub explanation: Option<String>,
    pub alternative: Option<String>,
    pub metadata: Option<Metadata>,
}

fn rank(level: &str) -> Option<i32> {
    LEVELS
        .iter()
        .position(|name| *name == level)
        .map(|value| value as i32)
}

pub fn parse_level(value: &str) -> Option<String> {
    let normalised = value
        .trim()
        .to_lowercase()
        .replace('_', " ")
        .replace('-', " ");
    let mapped = match normalised.as_str() {
        "unclassified" | "open" | "shareable" => "public",
        "general" | "company" | "company internal" => "internal",
        "private" | "secret" | "company confidential" => "confidential",
        "highly confidential" | "top secret" | "top secret restricted" => "restricted",
        other => {
            if LEVELS.contains(&other) {
                other
            } else {
                return None;
            }
        }
    };
    Some(mapped.to_string())
}

fn text_from(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    }
}

fn bool_from(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true)))
}

fn list_from(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        Some(Value::String(text)) => text
            .split(|ch| ch == ',' || ch == ';')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

impl Policy {
    pub fn new(localized: bool) -> Self {
        Self { localized }
    }

    fn t(&self, key: &str, fallback: &str) -> String {
        if self.localized {
            format!("T:{key}")
        } else {
            fallback.to_string()
        }
    }

    fn level_label_fallback(&self, level: &str) -> String {
        match level {
            "public" => "Public".to_string(),
            "internal" => "Internal".to_string(),
            "confidential" => "Confidential".to_string(),
            "restricted" => "Restricted".to_string(),
            other => other.to_string(),
        }
    }

    pub fn label_for(&self, level: &str) -> String {
        let key = format!("artifact-classification-level-{level}");
        let fallback = self.level_label_fallback(level);
        self.t(&key, &fallback)
    }

    pub fn message_for_code(&self, code: &str) -> Option<String> {
        let (key, fallback) = match code {
            "classification_missing" => (
                "artifact-classification-missing",
                "The source document has no classification; the artifact was not produced.",
            ),
            "classification_unknown" => (
                "artifact-classification-unknown",
                "The source classification is not recognised; the artifact was not produced.",
            ),
            "artifact_view_denied" => (
                "artifact-classification-view-denied",
                "You do not have permission to view this document.",
            ),
            "artifact_preview_expired" => (
                "artifact-classification-expired",
                "This hosted preview has expired. Reopen the source document for a fresh preview.",
            ),
            "artifact_expiry_missing" => (
                "artifact-classification-expiry-missing",
                "A temporary export needs an expiry policy before it can be produced.",
            ),
            "classification_label_missing" => (
                "artifact-classification-label-missing",
                "The source classification label is missing; the artifact was not produced.",
            ),
            "artifact_search_excerpt_denied" => (
                "artifact-classification-search-excerpt",
                "A search excerpt would strip the required label and watermark.",
            ),
            "artifact_reshare_denied" => (
                "artifact-classification-reshare-policy",
                "The source policy does not allow resharing this derivative.",
            ),
            "artifact_print_denied" => (
                "artifact-classification-print-denied",
                "Printing is a separate permission from viewing or exporting.",
            ),
            "artifact_download_denied" => (
                "artifact-classification-download-denied",
                "A durable copy requires explicit download permission.",
            ),
            "artifact_export_denied" => (
                "artifact-classification-export-denied",
                "Export is a separate permission from viewing, printing or resharing.",
            ),
            "artifact_export_policy_denied" => (
                "artifact-classification-export-policy",
                "The source classification policy does not authorize export.",
            ),
            _ => return None,
        };
        Some(self.t(key, fallback))
    }

    pub fn alternative_for_code(&self, code: &str) -> Option<String> {
        let (key, fallback) = match code {
            "classification_label_missing" => (
                "artifact-classification-label-missing-alt",
                "Ask the document owner to set the classification label, then retry.",
            ),
            "artifact_search_excerpt_denied" => (
                "artifact-classification-search-excerpt-alt",
                "Open the labeled preview instead of indexing an excerpt.",
            ),
            "artifact_export_policy_denied" => (
                "artifact-classification-export-policy-alt",
                "Ask the document owner for an export-approved copy.",
            ),
            _ => return None,
        };
        Some(self.t(key, fallback))
    }

    pub fn normalize(&self, input: &Value) -> Normalized {
        if input.is_null() || matches!(input, Value::String(text) if text.is_empty()) {
            return Normalized {
                missing: true,
                code: Some("classification_missing".to_string()),
                ..Normalized::default()
            };
        }
        if let Value::String(text) = input {
            return match parse_level(text) {
                Some(level) => {
                    let label = self.label_for(&level);
                    Normalized {
                        level: Some(level),
                        label: Some(label),
                        ..Normalized::default()
                    }
                }
                None => Normalized {
                    code: Some("classification_unknown".to_string()),
                    ..Normalized::default()
                },
            };
        }
        let Some(object) = input.as_object() else {
            return Normalized {
                missing: true,
                code: Some("classification_missing".to_string()),
                ..Normalized::default()
            };
        };
        let source = if let Some(Value::Object(inner)) = object.get("classification") {
            inner.clone()
        } else {
            object.clone()
        };
        let raw_level = text_from(source.get("level"))
            .or_else(|| text_from(source.get("classificationLevel")))
            .or_else(|| text_from(source.get("sensitivity")))
            .or_else(|| text_from(source.get("sensitivityLevel")))
            .or_else(|| text_from(source.get("classification")))
            .or_else(|| text_from(source.get("label")));
        let level = match raw_level.as_deref().and_then(parse_level) {
            Some(level) => level,
            None => {
                return Normalized {
                    missing: raw_level.is_none(),
                    code: Some(if raw_level.is_none() {
                        "classification_missing"
                    } else {
                        "classification_unknown"
                    }
                    .to_string()),
                    ..Normalized::default()
                }
            }
        };
        let mut authored_label = text_from(source.get("label"))
            .or_else(|| text_from(source.get("displayName")))
            .or_else(|| text_from(source.get("classificationLabel")))
            .or_else(|| text_from(source.get("sensitivityLabel")));
        if authored_label.is_none() && rank(&level).unwrap_or(0) < rank("confidential").unwrap_or(2) {
            authored_label = Some(self.label_for(&level));
        }
        let mut export_authorized = bool_from(source.get("exportAuthorized"))
            || bool_from(source.get("export_authorized"));
        if !export_authorized {
            if let Some(policy) = source.get("exportPolicy").and_then(|v| v.as_str()) {
                export_authorized = policy.eq_ignore_ascii_case("allow");
            }
        }
        let mut shareable =
            bool_from(source.get("shareable")) || bool_from(source.get("allowShare"));
        if !shareable {
            if let Some(policy) = source.get("externalShare").and_then(|v| v.as_str()) {
                shareable = policy.eq_ignore_ascii_case("allow");
            }
        }
        Normalized {
            missing: false,
            code: None,
            level: Some(level),
            label: authored_label,
            watermark: text_from(source.get("watermark"))
                .or_else(|| text_from(source.get("watermarkText"))),
            export_authorized,
            shareable,
            audience: list_from(source.get("audience")),
            expires_at: text_from(source.get("expiresAt"))
                .or_else(|| text_from(source.get("expires_at"))),
        }
    }

    fn deny(&self, code: &str) -> Decision {
        Decision {
            outcome: "deny".to_string(),
            code: Some(code.to_string()),
            explanation: self.message_for_code(code),
            alternative: self.alternative_for_code(code),
            metadata: None,
        }
    }

    fn metadata_for(
        &self,
        artifact: &str,
        classification: &Normalized,
        downgraded: bool,
    ) -> Metadata {
        let level = classification.level.clone().unwrap_or_default();
        let label = classification
            .label
            .clone()
            .or_else(|| Some(self.label_for(&level)));
        Metadata {
            artifact: artifact.to_string(),
            classification: level,
            label,
            watermark: classification.watermark.clone(),
            downgraded,
        }
    }

    pub fn evaluate(
        &self,
        artifact: &str,
        classification: &Normalized,
        grant: &Grant,
    ) -> Decision {
        if classification.missing || classification.level.is_none() && classification.code.is_none() {
            return self.deny("classification_missing");
        }
        if classification.code.as_deref() == Some("classification_unknown") {
            return self.deny("classification_unknown");
        }
        if classification.code.as_deref() == Some("classification_missing") {
            return self.deny("classification_missing");
        }
        if !grant.view {
            return self.deny("artifact_view_denied");
        }
        let Some(level) = classification.level.as_deref() else {
            return self.deny("classification_missing");
        };
        let level_rank = rank(level).unwrap_or(0);
        if artifact == "temporary_export" && classification.expires_at.is_none() {
            return self.deny("artifact_expiry_missing");
        }
        if LABELLED.contains(&artifact)
            && level_rank >= rank("confidential").unwrap_or(2)
            && classification
                .label
                .as_deref()
                .map(|label| label.trim().is_empty())
                .unwrap_or(true)
        {
            return self.deny("classification_label_missing");
        }
        if artifact == "search_excerpt" && level_rank >= rank("confidential").unwrap_or(2) {
            return self.deny("artifact_search_excerpt_denied");
        }
        if artifact == "reshare" && (!grant.reshare || !classification.shareable) {
            return self.deny("artifact_reshare_denied");
        }
        if artifact == "reshare" && classification.audience.is_empty() {
            return Decision {
                outcome: "deny".to_string(),
                code: Some("artifact_reshare_denied".to_string()),
                explanation: Some(self.t(
                    "artifact-classification-reshare-audience",
                    "The source policy records no approved audience for this derivative.",
                )),
                alternative: None,
                metadata: None,
            };
        }
        if artifact == "pdf" && !grant.print {
            return self.deny("artifact_print_denied");
        }
        if (artifact == "attachment" || artifact == "version") && !grant.download {
            return self.deny("artifact_download_denied");
        }
        if artifact == "export" || artifact == "temporary_export" {
            if !grant.export {
                return self.deny("artifact_export_denied");
            }
            if !classification.export_authorized {
                return self.deny("artifact_export_policy_denied");
            }
        }
        if artifact == "thumbnail"
            && level_rank >= rank("confidential").unwrap_or(2)
            && classification
                .watermark
                .as_deref()
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false)
        {
            return Decision {
                outcome: "downgrade".to_string(),
                metadata: Some(self.metadata_for(artifact, classification, true)),
                ..Decision::default()
            };
        }
        Decision {
            outcome: "allow".to_string(),
            metadata: Some(self.metadata_for(artifact, classification, false)),
            ..Decision::default()
        }
    }

    pub fn banner_html(&self, metadata: &Metadata) -> String {
        let watermark = metadata
            .watermark
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "<span class=\"gb-artifact-classification-watermark\">{}</span>",
                    escape_html(value)
                )
            })
            .unwrap_or_default();
        let downgrade = if metadata.downgraded {
            let fallback = "Label shown; the full watermark applies to the preview and export.";
            let text = if self.localized {
                "T:artifact-classification-downgrade".to_string()
            } else {
                fallback.to_string()
            };
            format!(
                "<span class=\"gb-artifact-classification-downgrade\">{}</span>",
                escape_html(&text)
            )
        } else {
            String::new()
        };
        format!(
            "<div class=\"gb-artifact-classification\" role=\"status\" aria-live=\"polite\" data-artifact-classified=\"1\" data-classification=\"{}\" data-artifact=\"{}\"><span class=\"gb-artifact-classification-badge\">{}</span>{downgrade}{watermark}</div>",
            escape_html(&metadata.classification),
            escape_html(&metadata.artifact),
            escape_html(metadata.label.as_deref().unwrap_or(""))
        )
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

pub fn decode_attribute(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn classification_from_html(policy: &Policy, html: &str) -> Option<Normalized> {
    let level_re = Regex::new(r#"data-classification="([^"]*)""#).ok()?;
    let label_re = Regex::new(r#"data-classification-label="([^"]*)""#).ok()?;
    let watermark_re = Regex::new(r#"data-watermark="([^"]*)""#).ok()?;
    let level = level_re.captures(html)?.get(1)?.as_str().to_string();
    let label = label_re
        .captures(html)
        .and_then(|caps| caps.get(1))
        .map(|m| decode_attribute(m.as_str()));
    let watermark = watermark_re
        .captures(html)
        .and_then(|caps| caps.get(1))
        .map(|m| decode_attribute(m.as_str()));
    let mut object = serde_json::Map::new();
    object.insert("level".to_string(), json!(decode_attribute(&level)));
    if let Some(label) = label {
        object.insert("label".to_string(), json!(label));
    }
    if let Some(watermark) = watermark {
        object.insert("watermark".to_string(), json!(watermark));
    }
    let normalized = policy.normalize(&Value::Object(object));
    if normalized.level.is_some() {
        Some(normalized)
    } else {
        None
    }
}

pub fn metadata_from_header(
    _policy: &Policy,
    response_headers: &[(String, String)],
) -> Option<Value> {
    let header = response_headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-gb-artifact-metadata"))
        .map(|(_, value)| value.clone())?;
    if header.is_empty() {
        return None;
    }
    let parsed: Value = serde_json::from_str(&header).ok()?;
    if parsed.is_object() {
        Some(parsed)
    } else {
        None
    }
}

pub fn read_response(policy: &Policy, response_headers: &[(String, String)]) -> Option<Normalized> {
    let header = response_headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-gb-artifact-metadata"))
        .map(|(_, value)| value.clone())?;
    if header.is_empty() {
        return None;
    }
    match serde_json::from_str::<Value>(&header) {
        Ok(parsed) => Some(policy.normalize(&parsed)),
        Err(_) => Some(Normalized {
            missing: true,
            code: Some("classification_invalid".to_string()),
            ..Normalized::default()
        }),
    }
}
