//! Parse the shared classifier object (#3718).

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::{Classification, ClassificationError, ClassificationLevel};

impl Classification {
    /// Parse a classification from an Office/sidecar metadata object.
    ///
    /// Accepted shapes:
    ///
    /// ```json
    /// "restricted"
    /// {"classification": "restricted"}
    /// {"classification": {"level": "restricted", "label": "Project X"}}
    /// {"level": "restricted", "exportAuthorized": true, "shareable": true}
    /// ```
    pub fn from_metadata(value: &Value) -> Result<Self, ClassificationError> {
        let source = match value {
            Value::Null => return Err(ClassificationError::Missing),
            Value::String(_) => value,
            Value::Object(map) => map
                .get("classification")
                .filter(|nested| !nested.is_null())
                .unwrap_or(value),
            _ => return Err(ClassificationError::Invalid("metadata must be an object")),
        };

        if let Value::String(raw) = source {
            let level = ClassificationLevel::parse(raw)
                .ok_or_else(|| ClassificationError::UnknownLevel(raw.trim().to_string()))?;
            let mut classification = Self::new(level);
            // The written value is the authored label when the sidecar has no
            // separate label field.
            classification.label = Some(level.label().to_string());
            return Ok(classification);
        }
        let Value::Object(map) = source else {
            return Err(ClassificationError::Invalid(
                "classification must be a string or an object",
            ));
        };

        let label = first_string(
            map,
            &[
                "label",
                "displayName",
                "display_name",
                "classificationLabel",
                "classification_label",
                "sensitivityLabel",
                "sensitivity_label",
                "name",
            ],
        );
        let level = first_string(
            map,
            &[
                "level",
                "classificationLevel",
                "classification_level",
                "sensitivity",
                "sensitivityLevel",
                "sensitivity_level",
            ],
        )
        .or_else(|| label.clone())
        .ok_or(ClassificationError::Missing)?;

        let parsed = ClassificationLevel::parse(&level)
            .or_else(|| label.as_deref().and_then(ClassificationLevel::parse))
            .ok_or_else(|| ClassificationError::UnknownLevel(level.trim().to_string()))?;

        let watermark = first_string(
            map,
            &["watermark", "watermarkText", "watermark_text", "classificationWatermark"],
        );
        let export_authorized = first_bool(map, &["exportAuthorized", "export_authorized"])
            .or_else(|| {
                map.get("exportPolicy")
                    .or_else(|| map.get("export_policy"))
                    .and_then(Value::as_str)
                    .map(|policy| policy.eq_ignore_ascii_case("allow"))
            })
            .unwrap_or(false);
        let shareable = first_bool(map, &["shareable", "allowShare", "allow_share"])
            .or_else(|| {
                map.get("externalShare")
                    .or_else(|| map.get("external_share"))
                    .and_then(Value::as_str)
                    .map(|policy| policy.eq_ignore_ascii_case("allow"))
            })
            .unwrap_or(false);
        let audience = first_string_list(map, &["audience", "audiences", "recipients"]);
        let expires_at = first_string(map, &["expiresAt", "expires_at", "expiry"])
            .and_then(|raw| DateTime::parse_from_rfc3339(raw.trim()).ok())
            .map(|value| value.with_timezone(&Utc));
        let source_revision = first_string(
            map,
            &["sourceRevision", "source_revision", "revision", "sourceVersion"],
        );
        let storage_owner = first_string(
            map,
            &["storageOwner", "storage_owner", "owner", "artifactOwner"],
        );
        let cleanup_rule = first_string(map, &["cleanupRule", "cleanup_rule", "retentionRule"]);

        Ok(Self {
            level: parsed,
            label: label.map(|value| value.trim().to_string()).filter(|v| !v.is_empty()),
            watermark: watermark
                .map(|value| value.trim().to_string())
                .filter(|v| !v.is_empty()),
            export_authorized,
            shareable,
            audience,
            expires_at,
            source_revision,
            storage_owner,
            cleanup_rule,
        })
    }
}

fn first_string(map: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        map.get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn first_bool(map: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|key| map.get(*key).and_then(Value::as_bool))
}

fn first_string_list(map: &serde_json::Map<String, Value>, keys: &[&str]) -> Vec<String> {
    for key in keys {
        let Some(value) = map.get(*key) else {
            continue;
        };
        if let Some(text) = value.as_str() {
            let items: Vec<String> = text
                .split([',', ';'])
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_string)
                .collect();
            if !items.is_empty() {
                return items;
            }
        }
        if let Some(items) = value.as_array() {
            let items: Vec<String> = items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_string)
                .collect();
            if !items.is_empty() {
                return items;
            }
        }
    }
    Vec::new()
}

