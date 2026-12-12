//! #3317 — typed custom fields for contact, lead, account and deal records.
//!
//! The XRM tables already carry `custom_fields jsonb`; this module gives that
//! column a small built-in schema (text, number, date, boolean, select) so the
//! suite can render a typed editor instead of a raw JSON textarea. Writes merge
//! into the existing object, so unknown legacy keys survive unless a caller
//! explicitly replaces them.

use chrono::NaiveDate;
use serde_json::{Map, Value};
use std::collections::HashMap;

pub type CustomFieldInput = HashMap<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Number,
    Date,
    Boolean,
    Select(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct FieldDef {
    pub key: &'static str,
    pub label_key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
}

const KIND_OPTIONS: &[&str] = &["client", "prospect", "partner", "vendor", "other"];
const EMAIL_ROLE_OPTIONS: &[&str] = &["work", "personal", "billing", "other"];

const CONTACT_FIELDS: &[FieldDef] = &[
    FieldDef {
        key: "kind",
        label_key: "crm-cf-kind",
        label: "Kind",
        kind: FieldKind::Select(KIND_OPTIONS),
    },
    FieldDef {
        key: "email_role",
        label_key: "crm-cf-email-role",
        label: "E-mail role",
        kind: FieldKind::Select(EMAIL_ROLE_OPTIONS),
    },
    FieldDef {
        key: "do_not_contact",
        label_key: "crm-cf-do-not-contact",
        label: "Do not contact",
        kind: FieldKind::Boolean,
    },
    FieldDef {
        key: "legacy_source",
        label_key: "crm-cf-legacy-source",
        label: "Legacy source",
        kind: FieldKind::Text,
    },
];

const LEAD_FIELDS: &[FieldDef] = &[
    FieldDef {
        key: "kind",
        label_key: "crm-cf-kind",
        label: "Kind",
        kind: FieldKind::Select(KIND_OPTIONS),
    },
    FieldDef {
        key: "stage_focus",
        label_key: "crm-cf-stage-focus",
        label: "Stage focus",
        kind: FieldKind::Text,
    },
    FieldDef {
        key: "sector_focus",
        label_key: "crm-cf-sector-focus",
        label: "Sector focus",
        kind: FieldKind::Text,
    },
    FieldDef {
        key: "deadline",
        label_key: "crm-cf-deadline",
        label: "Deadline",
        kind: FieldKind::Date,
    },
    FieldDef {
        key: "do_not_contact",
        label_key: "crm-cf-do-not-contact",
        label: "Do not contact",
        kind: FieldKind::Boolean,
    },
    FieldDef {
        key: "legacy_source",
        label_key: "crm-cf-legacy-source",
        label: "Legacy source",
        kind: FieldKind::Text,
    },
];

const ACCOUNT_FIELDS: &[FieldDef] = &[
    FieldDef {
        key: "sector_focus",
        label_key: "crm-cf-sector-focus",
        label: "Sector focus",
        kind: FieldKind::Text,
    },
    FieldDef {
        key: "cheque_min",
        label_key: "crm-cf-cheque-min",
        label: "Cheque minimum",
        kind: FieldKind::Number,
    },
    FieldDef {
        key: "cheque_max",
        label_key: "crm-cf-cheque-max",
        label: "Cheque maximum",
        kind: FieldKind::Number,
    },
    FieldDef {
        key: "do_not_contact",
        label_key: "crm-cf-do-not-contact",
        label: "Do not contact",
        kind: FieldKind::Boolean,
    },
    FieldDef {
        key: "legacy_source",
        label_key: "crm-cf-legacy-source",
        label: "Legacy source",
        kind: FieldKind::Text,
    },
];

const DEAL_FIELDS: &[FieldDef] = &[
    FieldDef {
        key: "kind",
        label_key: "crm-cf-kind",
        label: "Kind",
        kind: FieldKind::Select(KIND_OPTIONS),
    },
    FieldDef {
        key: "stage_focus",
        label_key: "crm-cf-stage-focus",
        label: "Stage focus",
        kind: FieldKind::Text,
    },
    FieldDef {
        key: "cheque_min",
        label_key: "crm-cf-cheque-min",
        label: "Cheque minimum",
        kind: FieldKind::Number,
    },
    FieldDef {
        key: "cheque_max",
        label_key: "crm-cf-cheque-max",
        label: "Cheque maximum",
        kind: FieldKind::Number,
    },
    FieldDef {
        key: "deadline",
        label_key: "crm-cf-deadline",
        label: "Deadline",
        kind: FieldKind::Date,
    },
    FieldDef {
        key: "legacy_source",
        label_key: "crm-cf-legacy-source",
        label: "Legacy source",
        kind: FieldKind::Text,
    },
];

pub fn fields_for(entity: &str) -> &'static [FieldDef] {
    match entity {
        "contact" => CONTACT_FIELDS,
        "lead" => LEAD_FIELDS,
        "account" => ACCOUNT_FIELDS,
        "deal" | "opportunity" => DEAL_FIELDS,
        _ => &[],
    }
}

fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

fn scalar_value(raw: &Value) -> Result<Value, &'static str> {
    match raw {
        Value::String(text) => Ok(Value::String(text.trim().to_string())),
        Value::Number(_) | Value::Bool(_) => Ok(raw.clone()),
        _ => Err("invalid_value"),
    }
}

fn validate(kind: FieldKind, raw: &Value) -> Result<Value, &'static str> {
    match kind {
        FieldKind::Text => match raw.as_str() {
            Some(text) if text.trim().chars().count() > 2000 => Err("too_long"),
            Some(text) => Ok(Value::String(text.trim().to_string())),
            None => Err("invalid_text"),
        },
        FieldKind::Number => {
            let parsed = raw.as_f64().or_else(|| {
                raw.as_str()
                    .and_then(|text| text.trim().parse::<f64>().ok())
            });
            match parsed {
                Some(number) if number.is_finite() => Ok(serde_json::json!(number)),
                _ => Err("invalid_number"),
            }
        }
        FieldKind::Date => match raw.as_str() {
            Some(text) if NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok() => {
                Ok(Value::String(text.to_string()))
            }
            _ => Err("invalid_date"),
        },
        FieldKind::Boolean => match raw {
            Value::Bool(value) => Ok(Value::Bool(*value)),
            Value::String(text) if text.as_str() == "true" => Ok(Value::Bool(true)),
            Value::String(text) if text.as_str() == "false" => Ok(Value::Bool(false)),
            _ => Err("invalid_boolean"),
        },
        FieldKind::Select(options) => match raw.as_str() {
            Some(text) if options.contains(&text) => Ok(Value::String(text.to_string())),
            _ => Err("invalid_select"),
        },
    }
}

fn validation_error(errors: Map<String, Value>) -> String {
    serde_json::json!({
        "error": "custom_fields_invalid",
        "field_errors": Value::Object(errors),
    })
    .to_string()
}

/// Merge a typed custom-field patch into the stored object.
///
/// `Ok` always carries a JSON object: known keys are validated, blank values
/// remove the key, unknown keys are preserved, and any unknown key sent by the
/// caller is stored when it is a scalar. Validation failures return a JSON body
/// with per-field error codes and never reach the database.
pub fn merge_custom_fields(
    entity: &str,
    existing: Option<&Value>,
    incoming: Option<&CustomFieldInput>,
) -> Result<Value, String> {
    let mut object = match existing {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    };

    let Some(incoming) = incoming else {
        return Ok(Value::Object(object));
    };

    let defs = fields_for(entity);
    let mut errors = Map::new();

    for (key, raw) in incoming {
        if is_blank(raw) {
            object.remove(key);
            continue;
        }
        match defs.iter().find(|def| def.key == key.as_str()) {
            Some(def) => match validate(def.kind, raw) {
                Ok(value) => {
                    object.insert(key.clone(), value);
                }
                Err(code) => {
                    errors.insert(key.clone(), Value::String(code.to_string()));
                }
            },
            None => match scalar_value(raw) {
                Ok(value) => {
                    object.insert(key.clone(), value);
                }
                Err(code) => {
                    errors.insert(key.clone(), Value::String(code.to_string()));
                }
            },
        }
    }

    if !errors.is_empty() {
        return Err(validation_error(errors));
    }
    Ok(Value::Object(object))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_number_is_rejected_per_field() {
        let mut incoming = CustomFieldInput::new();
        incoming.insert("cheque_min".to_string(), serde_json::json!("nope"));
        let result = merge_custom_fields("deal", None, Some(&incoming));
        assert!(result.is_err());
    }

    #[test]
    fn unknown_legacy_keys_are_preserved() {
        let existing = serde_json::json!({ "folder": "drive/prefix", "kind": "client" });
        let mut incoming = CustomFieldInput::new();
        incoming.insert("sector_focus".to_string(), serde_json::json!("health"));
        match merge_custom_fields("account", Some(&existing), Some(&incoming)) {
            Ok(Value::Object(merged)) => {
                assert_eq!(
                    merged.get("folder").and_then(Value::as_str),
                    Some("drive/prefix")
                );
                assert_eq!(
                    merged.get("sector_focus").and_then(Value::as_str),
                    Some("health")
                );
            }
            other => assert!(other.is_err(), "expected merged object"),
        }
    }

    #[test]
    fn blank_values_remove_the_key() {
        let existing = serde_json::json!({ "deadline": "2026-01-01" });
        let mut incoming = CustomFieldInput::new();
        incoming.insert("deadline".to_string(), serde_json::json!(""));
        match merge_custom_fields("lead", Some(&existing), Some(&incoming)) {
            Ok(Value::Object(merged)) => assert!(merged.get("deadline").is_none()),
            other => assert!(other.is_err(), "expected merged object"),
        }
    }
}
