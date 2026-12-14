//! Deterministic field mapping, with an optional feature-flagged LLM assist.
//!
//! The deterministic layer follows the Python FIELD_PATTERNS order (specific
//! fields before generic ones). Learned `xrm_form_tricks` are hints only; a
//! selector change falls back to the label/name map and then to a human.
//! Values are never included in the returned map — only whether a fact exists.

use std::collections::HashMap;

use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::gates;
use super::scan::Field;

pub struct FieldPattern {
    pub key: &'static str,
    pub patterns: &'static [&'static str],
}

/// Label/name patterns -> canonical profile key. Order matters.
pub const FIELD_PATTERNS: &[FieldPattern] = &[
    FieldPattern {
        key: "email",
        patterns: &[r"e-?mail"],
    },
    FieldPattern {
        key: "phone",
        patterns: &[r"phone", r"telephone", r"whatsapp", r"telefone", r"celular"],
    },
    FieldPattern {
        key: "linkedin",
        patterns: &[r"linkedin"],
    },
    FieldPattern {
        key: "deck_path",
        patterns: &[r"pitch\s*deck", r"\bdeck\b", r"attachment"],
    },
    FieldPattern {
        key: "website",
        patterns: &[r"website", r"web\s*site", r"^url$", r"\bsite\b"],
    },
    FieldPattern {
        key: "country",
        patterns: &[r"country", r"pa[ií]s"],
    },
    FieldPattern {
        key: "consent",
        patterns: &[
            r"privacy",
            r"privacidade",
            r"\bterms\b",
            r"\btermos\b",
            r"consent",
            r"aceito",
        ],
    },
    FieldPattern {
        key: "city",
        patterns: &[r"\bcity\b", r"\bcidade\b"],
    },
    FieldPattern {
        key: "company_description",
        patterns: &[r"description", r"^about", r"descri[cç][aã]o", r"\bpitch\b"],
    },
    FieldPattern {
        key: "company_name",
        patterns: &[
            r"company",
            r"organisation|organization",
            r"empresa",
            r"startup\s*name",
        ],
    },
    FieldPattern {
        key: "legal_name",
        patterns: &[
            r"full\s*name",
            r"^name$",
            r"\bname\b",
            r"legal\s*name",
            r"nome",
        ],
    },
    FieldPattern {
        key: "role",
        patterns: &[r"job\s*title", r"^role$", r"position", r"cargo"],
    },
];

fn matches(patterns: &[&str], values: &[&str]) -> bool {
    for pattern in patterns {
        let Ok(regex) = RegexBuilder::new(pattern).case_insensitive(true).build() else {
            continue;
        };
        if values
            .iter()
            .any(|value| !value.is_empty() && regex.is_match(value))
        {
            return true;
        }
    }
    false
}

/// Canonical profile key for a field, or `None` when no pattern matches.
pub fn canonical_for_field(field: &Field) -> Option<&'static str> {
    let values = [
        field.label.as_str(),
        field.name.as_str(),
        field.id.as_str(),
        field.placeholder.as_str(),
    ];
    for pattern in FIELD_PATTERNS {
        if matches(pattern.patterns, &values) {
            return Some(pattern.key);
        }
    }
    match field.field_type.to_ascii_lowercase().as_str() {
        "email" => Some("email"),
        "tel" => Some("phone"),
        "url" => Some("website"),
        _ => None,
    }
}

/// Suggested browser action for a control.
pub fn action_for(field: &Field) -> String {
    match field.tag.as_str() {
        "select" => "select".to_string(),
        _ => match field.field_type.to_ascii_lowercase().as_str() {
            "checkbox" | "radio" => "check".to_string(),
            "file" => "upload".to_string(),
            "submit" | "button" => "click".to_string(),
            _ => "fill".to_string(),
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrickHint {
    pub field_selector: String,
    pub canonical_key: Option<String>,
    pub action: String,
    pub confidence: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MappedField {
    pub selector: String,
    pub label: String,
    pub canonical_key: Option<String>,
    pub action: String,
    pub value_present: bool,
    pub source: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct FieldMap {
    pub fields: Vec<MappedField>,
    pub missing_facts: Vec<String>,
    pub requires_human: bool,
    /// Selector of the form's explicit submit control, when the scan found one.
    /// The executor returns it; the autopilot never clicks it.
    #[serde(default)]
    pub submit_selector: Option<String>,
}

fn hint_for<'a>(hints: &'a [TrickHint], selector: &str) -> Option<&'a TrickHint> {
    hints.iter().find(|hint| hint.field_selector == selector)
}

/// Build the map. No value leaves this function, so the JSON response can
/// never contain a profile secret.
pub fn build(fields: &[Field], profile: &HashMap<String, Value>, hints: &[TrickHint]) -> FieldMap {
    let mut mapped = Vec::with_capacity(fields.len());
    for field in fields {
        let hint = hint_for(hints, &field.selector);
        let canonical = field
            .gate
            .clone()
            .or_else(|| field.canonical.clone())
            .or_else(|| hint.and_then(|hint| hint.canonical_key.clone()));
        let present = canonical
            .as_ref()
            .and_then(|key| profile.get(key))
            .is_some_and(gates::value_is_present);
        let action = match hint {
            Some(hint) if !hint.action.trim().is_empty() => hint.action.clone(),
            _ => action_for(field),
        };
        mapped.push(MappedField {
            selector: field.selector.clone(),
            label: field.label.clone(),
            canonical_key: canonical,
            action,
            value_present: present,
            source: if hint.is_some() {
                "trick".to_string()
            } else {
                "deterministic".to_string()
            },
            confidence: hint.map(|hint| hint.confidence).unwrap_or(1.0),
        });
    }
    let missing_facts = gates::missing_facts_for(fields, profile);
    let unmapped_required = fields
        .iter()
        .zip(mapped.iter())
        .any(|(field, mapped)| field.required && mapped.canonical_key.is_none());
    let consent_required = mapped
        .iter()
        .any(|field| field.canonical_key.as_deref() == Some("consent") && field.action == "check");
    FieldMap {
        fields: mapped,
        requires_human: !missing_facts.is_empty() || unmapped_required || consent_required,
        missing_facts,
        submit_selector: None,
    }
}

/// The LLM assist is opt-in; the deterministic path is always available.
pub fn llm_assist_enabled() -> bool {
    std::env::var("XRM_FORM_LLM_MAP")
        .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

/// Apply an LLM-proposed JSON map. Only selectors already in the scan are
/// updated; the model can never introduce a value or an arbitrary selector.
pub fn apply_llm_response(map: &mut FieldMap, response: &Value) {
    let proposals = match response.get("fields").and_then(Value::as_array) {
        Some(items) => items,
        None => return,
    };
    for proposal in proposals {
        let selector = proposal
            .get("selector")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if selector.is_empty() {
            continue;
        }
        let Some(target) = map
            .fields
            .iter_mut()
            .find(|field| field.selector == selector)
        else {
            continue;
        };
        if let Some(key) = proposal.get("canonical_key").and_then(Value::as_str) {
            let key = key.trim();
            if !key.is_empty() {
                target.canonical_key = Some(key.to_string());
            }
        }
        if let Some(action) = proposal.get("action").and_then(Value::as_str) {
            let action = action.trim();
            if matches!(action, "fill" | "select" | "check" | "upload" | "click") {
                target.action = action.to_string();
            }
        }
        if let Some(confidence) = proposal.get("confidence").and_then(Value::as_f64) {
            target.confidence = confidence.clamp(0.0, 1.0);
        }
        target.source = "llm".to_string();
    }
}
