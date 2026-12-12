//! Required-fact gates.
//!
//! A field whose label/name matches a gate needs the corresponding canonical
//! fact before a form may be filled. The policy ported from the Python
//! reference is strict: an absent fact blocks the task and is never guessed.

use std::collections::HashMap;

use regex::RegexBuilder;
use serde_json::Value;

use super::scan::Field;

pub struct GateSpec {
    pub key: &'static str,
    pub labels: &'static [&'static str],
    pub question: &'static str,
}

/// Exactly the gate keys from the reference implementation.
pub const REQUIRED_FACT_GATES: &[GateSpec] = &[
    GateSpec {
        key: "date_of_birth",
        labels: &[
            r"date\s*of\s*birth",
            r"\bdob\b",
            r"birth\s*date",
            r"nascimento",
        ],
        question: "date of birth of the authorised representative",
    },
    GateSpec {
        key: "tax_id",
        labels: &[
            r"tax\s*id",
            r"\bcnpj\b",
            r"\bcpf\b",
            r"\bein\b",
            r"\bvat\b",
            r"company\s*(registration|number)",
            r"taxpayer",
        ],
        question: "tax identifier (CPF/CNPJ/EIN/VAT) of the entity or founder",
    },
    GateSpec {
        key: "revenue",
        labels: &[
            r"\brevenue\b",
            r"annual\s*revenue",
            r"\barr\b",
            r"\bmrr\b",
            r"turnover",
            r"faturamento",
            r"receita",
        ],
        question: "annual revenue / ARR",
    },
    GateSpec {
        key: "funding_amount",
        labels: &[
            r"amount\s*(raised|funding)",
            r"total\s*funding",
            r"capital\s*(raised|levantado)",
            r"prior\s*funding",
            r"investment\s*raised",
        ],
        question: "total outside funding raised to date",
    },
    GateSpec {
        key: "alumni_year",
        labels: &[
            r"cohort",
            r"class\s*of",
            r"alumni\s*(year|class)",
            r"turma",
            r"graduation",
        ],
        question: "accelerator/programme alumni year",
    },
    GateSpec {
        key: "eu_entity",
        labels: &[
            r"\beu\b.*entit",
            r"registered\s*in\s*the\s*eu",
            r"european\s*union.*(entity|company)",
        ],
        question: "whether the applicant is an EU legal entity",
    },
    GateSpec {
        key: "video_url",
        labels: &[
            r"video\s*(url|link)",
            r"pitch\s*video",
            r"link\s*to\s*(a\s*)?video",
        ],
        question: "public URL of the required pitch/intro video",
    },
];

pub const REQUIRED_FACT_KEYS: &[&str] = &[
    "date_of_birth",
    "tax_id",
    "revenue",
    "funding_amount",
    "alumni_year",
    "eu_entity",
    "video_url",
];

fn pattern_matches(pattern: &str, value: &str) -> bool {
    match RegexBuilder::new(pattern).case_insensitive(true).build() {
        Ok(regex) => regex.is_match(value),
        Err(error) => {
            log::warn!("XRM form gate pattern '{pattern}' is invalid: {error}");
            false
        }
    }
}

/// Return the gate key a field belongs to, if any.
pub fn gate_for_field(field: &Field) -> Option<&'static str> {
    let haystack = format!(
        "{} {} {} {}",
        field.label, field.name, field.id, field.placeholder
    );
    if haystack.trim().is_empty() {
        return None;
    }
    for gate in REQUIRED_FACT_GATES {
        if gate.labels.iter().any(|p| pattern_matches(p, &haystack)) {
            return Some(gate.key);
        }
    }
    None
}

/// A value counts as present only when it is non-null and non-blank. `false`
/// and `0` are legitimate answers, so they are present.
pub fn value_is_present(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        Value::Bool(_) | Value::Number(_) => true,
    }
}

fn field_label(field: &Field) -> String {
    if !field.label.trim().is_empty() {
        field.label.clone()
    } else if !field.name.trim().is_empty() {
        field.name.clone()
    } else {
        field.selector.clone()
    }
}

/// Precise blocker strings for one field. Empty when the gate fact exists.
pub fn missing_facts(field: &Field, profile: &HashMap<String, Value>) -> Vec<String> {
    let Some(gate) = gate_for_field(field) else {
        return Vec::new();
    };
    if !field.required {
        return Vec::new();
    }
    if profile.get(gate).is_some_and(value_is_present) {
        return Vec::new();
    }
    vec![format!(
        "missing required fact: {gate} (form field \"{}\")",
        field_label(field)
    )]
}

/// Deduplicated blockers for every required gated field in a scan.
pub fn missing_facts_for(fields: &[Field], profile: &HashMap<String, Value>) -> Vec<String> {
    let mut blockers = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for field in fields {
        for blocker in missing_facts(field, profile) {
            if seen.insert(blocker.clone()) {
                blockers.push(blocker);
            }
        }
    }
    blockers
}

/// Human-readable question for a gate key.
pub fn question_for(gate: &str) -> Option<&'static str> {
    REQUIRED_FACT_GATES
        .iter()
        .find(|spec| spec.key == gate)
        .map(|spec| spec.question)
}
