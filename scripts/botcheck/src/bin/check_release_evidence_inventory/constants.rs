//! Shared constants and predicate helpers for the #4172 release evidence gate.

pub const SCHEMA: &str = "generalbots.release-evidence-inventory/1.0";
pub const DEFAULT_INVENTORY: &str =
    "security/assurance/release-evidence-inventory.example.json";
pub const WORKSPACE_MANIFEST: &str = "Cargo.toml";
pub const APP_REGISTRY: &str = "botserver/src/apps/registry/ownership.rs";
pub const APP_ENTRY_DIR: &str = "botserver/src/apps/registry";

pub const SUBJECT_KINDS: [&str; 3] = ["package", "app", "component"];
pub const CATEGORIES: [&str; 5] = ["availability", "recovery", "package", "app", "deployment"];
pub const GLOBAL_CATEGORIES: [&str; 3] = ["availability", "recovery", "deployment"];
pub const SUPPORTED_STATUSES: [&str; 4] = ["supported", "preview", "hidden", "deprecated"];
pub const EVIDENCE_CLASSES: [&str; 6] = [
    "measured_behavior",
    "measured_hardware",
    "ci_test",
    "source_check",
    "manual_exercise",
    "written_procedure",
];
pub const CHECK_KINDS: [&str; 3] = ["ci_job", "manual_check", "local_fixture"];
pub const RESULTS: [&str; 4] = ["pass", "fail", "incomplete", "skipped"];
pub const STATES: [&str; 3] = ["collected", "missing", "stale"];
pub const CONCLUSIONS: [&str; 6] = [
    "success",
    "failure",
    "cancelled",
    "skipped",
    "in_progress",
    "unknown",
];
pub const ENTRY_FIELDS: [&str; 15] = [
    "subject_kind",
    "subject_id",
    "category",
    "owner",
    "supported_status",
    "required_evidence_class",
    "evidence_class",
    "selected_check",
    "check_kind",
    "revision",
    "result",
    "date",
    "state",
    "reference",
    "reason",
];
pub const REFERENCE_PREFIXES: [&str; 5] = [
    "restricted://",
    "ci://",
    "https://",
    "synthetic://",
    "local://",
];

fn is_lower_hex(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn is_hex40(text: &str) -> bool {
    is_lower_hex(text, 40)
}

pub fn is_hex64(text: &str) -> bool {
    is_lower_hex(text, 64)
}

pub fn validate_revision(text: &str) -> Option<String> {
    let lower = text.trim().to_lowercase();
    if is_hex40(&lower) {
        Some(lower)
    } else {
        None
    }
}

pub fn is_release_tag(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('v') else {
        return false;
    };
    let (base, suffix) = match rest.split_once('-') {
        Some((base, suffix)) => (base, Some(suffix)),
        None => (rest, None),
    };
    let parts: Vec<&str> = base.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    match suffix {
        None => true,
        Some(value) => {
            !value.is_empty()
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        }
    }
}

pub fn valid_reference(text: &str) -> bool {
    REFERENCE_PREFIXES.iter().any(|prefix| {
        text.strip_prefix(prefix).is_some_and(|rest| {
            !rest.is_empty()
                && !rest
                    .chars()
                    .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '@')
        })
    })
}
