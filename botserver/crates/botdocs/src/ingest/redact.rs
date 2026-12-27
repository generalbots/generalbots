//! Deterministic redaction of secrets and personal data before content can
//! enter a shared KB/LLM index. Audit findings never carry the matched value.

use botlib::cached_re;

use super::types::{RedactionAudit, RedactionFinding};

struct Rule {
    category: &'static str,
    name: &'static str,
    replacement: &'static str,
}

fn scrub_one(text: &str, location: &str, findings: &mut Vec<RedactionFinding>) -> String {
    let mut output = text.to_string();
    // Secrets first so an email inside a private key block is reported once as a secret.
    if let Some(re) = cached_re!(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----") {
        output = replace_count(&output, re, "[REDACTED_PRIVATE_KEY]", "secret", "private_key", location, findings);
    }
    if let Some(re) = cached_re!(r"\b(?:SYNTHETIC_SECRET|SECRET|TOKEN|API_KEY|APIKEY)_[A-Za-z0-9_-]{3,}\b") {
        output = replace_count(&output, re, "[REDACTED_SECRET]", "secret", "secret_marker", location, findings);
    }
    if let Some(re) = cached_re!(r"\b(?:sk|pk|rk)-[A-Za-z0-9_-]{12,}\b") {
        output = replace_count(&output, re, "[REDACTED_SECRET]", "secret", "api_key", location, findings);
    }
    if let Some(re) = cached_re!(r"\b(?:AKIA|ASIA)[A-Z0-9]{12,}\b") {
        output = replace_count(&output, re, "[REDACTED_SECRET]", "secret", "aws_key", location, findings);
    }
    if let Some(re) = cached_re!(r"\bgh[pousr]_[A-Za-z0-9]{16,}\b") {
        output = replace_count(&output, re, "[REDACTED_SECRET]", "secret", "github_token", location, findings);
    }
    if let Some(re) = cached_re!(r"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key)\s*[:=]\s*[^\s,;]{4,}") {
        output = replace_count(&output, re, "[REDACTED_SECRET]", "secret", "credential_assignment", location, findings);
    }
    if let Some(re) = cached_re!(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b") {
        output = replace_count(&output, re, "[REDACTED_EMAIL]", "pii", "email", location, findings);
    }
    if let Some(re) = cached_re!(r"\b\d{3}\.\d{3}\.\d{3}-\d{2}\b") {
        output = replace_count(&output, re, "[REDACTED_CPF]", "pii", "cpf", location, findings);
    }
    if let Some(re) = cached_re!(r"\b(?:\d[ -]?){13,19}\b") {
        output = replace_count(&output, re, "[REDACTED_CARD]", "pii", "payment_card", location, findings);
    }
    if let Some(re) = cached_re!(r"(?:\+\d{1,3}[\s.-]?)?(?:\(\d{2,4}\)|\d{2,4})[\s.-]\d{3,5}[\s.-]?\d{4}") {
        output = replace_count(&output, re, "[REDACTED_PHONE]", "pii", "phone", location, findings);
    }
    output
}

fn replace_count(
    text: &str,
    re: &regex::Regex,
    replacement: &str,
    category: &'static str,
    rule: &'static str,
    location: &str,
    findings: &mut Vec<RedactionFinding>,
) -> String {
    let count = re.find_iter(text).count();
    if count == 0 {
        return text.to_string();
    }
    findings.push(RedactionFinding {
        category: category.to_string(),
        rule: rule.to_string(),
        count,
        location: location.to_string(),
    });
    re.replace_all(text, replacement).into_owned()
}

/// Redact one text blob and return its audit. Empty findings mean unchanged.
pub fn redact_text(text: &str, location: &str) -> (String, RedactionAudit) {
    let mut findings = Vec::new();
    let clean = scrub_one(text, location, &mut findings);
    (clean, audit_from(findings))
}

/// Redact a set of labels (field name -> value), e.g. a table row. The audit
/// records the row/column location, never the value.
pub fn redact_fields(fields: &[(String, String)], location: &str) -> (Vec<(String, String)>, RedactionAudit) {
    let mut findings = Vec::new();
    let mut clean = Vec::with_capacity(fields.len());
    for (index, (key, value)) in fields.iter().enumerate() {
        let cell_location = format!("{location}[{}]", index + 1);
        let value = scrub_one(value, &cell_location, &mut findings);
        clean.push((key.clone(), value));
    }
    (clean, audit_from(findings))
}

fn audit_from(findings: Vec<RedactionFinding>) -> RedactionAudit {
    let has_secret = findings.iter().any(|finding| finding.category == "secret");
    let has_pii = findings.iter().any(|finding| finding.category == "pii");
    RedactionAudit {
        redacted: !findings.is_empty(),
        blocked_from_shared: has_secret || has_pii,
        findings,
        has_secret,
        has_pii,
    }
}

/// True when the filename looks like a credential/secret vault item.
pub fn secret_filename(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    ["secret", "password", "credential", "private-key", "apikey", "api-key", "token"]
        .iter()
        .any(|needle| name.contains(needle))
}

/// True when the filename looks like a personal/contract/archive item that
/// must stay in restricted Drive storage instead of public/shared retrieval.
pub fn restricted_filename(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    [
        "personal", "contacts", "contact-list", "salary", "payroll", "medical", "health",
        "passport", "ssn", "cpf", "contract", "archive", "confidential", "restricted",
    ]
    .iter()
    .any(|needle| name.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_pii_are_redacted_and_audited_without_original_value() {
        let input = "Contact uat.synthetic@example.invalid and key SYNTHETIC_SECRET_4543_ALPHA";
        let (clean, audit) = redact_text(input, "handbook.docx:body");
        assert!(!clean.contains("SYNTHETIC_SECRET_4543_ALPHA"));
        assert!(!clean.contains("uat.synthetic@example.invalid"));
        assert!(clean.contains("[REDACTED_SECRET]"));
        assert!(clean.contains("[REDACTED_EMAIL]"));
        assert!(audit.has_secret && audit.has_pii && audit.blocked_from_shared);
        let serialized = serde_json::to_string(&audit).unwrap_or_default();
        assert!(!serialized.contains("SYNTHETIC_SECRET_4543_ALPHA"));
        assert!(!serialized.contains("uat.synthetic@example.invalid"));
    }

    #[test]
    fn clean_text_is_unchanged_and_not_flagged() {
        let (clean, audit) = redact_text("Annual leave is thirty days.", "policy.md:1");
        assert_eq!(clean, "Annual leave is thirty days.");
        assert!(!audit.redacted);
        assert!(!audit.blocked_from_shared);
    }

    #[test]
    fn credential_filename_is_detected() {
        assert!(secret_filename("Drive/credentials.txt"));
        assert!(!secret_filename("Drive/Handbook.md"));
    }
}
