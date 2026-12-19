use super::*;
use regex::Regex;

impl Policy {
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
