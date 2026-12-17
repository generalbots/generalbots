//! Pure receipt-trace references and sanitized journey rules (#4390).
//!
//! A trace links the consented bank connection and import run that produced a
//! statement entry to the reviewer decision, billing payment, invoice and any
//! explicit ERP projection. Credentials, raw statement text and long account
//! numbers never enter the trace. The rules here depend on the standard
//! library only so the offline `botcheck` harness can exercise them without a
//! database.

const SENSITIVE_MARKERS: &[&str] = &[
    "token",
    "bearer",
    "authorization",
    "password",
    "secret",
    "api_key",
    "apikey",
    "cookie",
    "account_number",
    "routing",
    "cvv",
    "ssn",
    "cpf",
    "cnpj",
];

/// Stages the reference journey from consent through reporting must cover.
pub const REFERENCE_JOURNEY_STAGES: [&str; 8] = [
    "consent",
    "import_failed",
    "reconnect",
    "retry",
    "rollback",
    "receipt",
    "reporting",
    "erp",
];

/// Stable trace references resolved from one imported bank credit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTraceLinks {
    pub consent_connection_id: Option<String>,
    pub import_run_id: Option<String>,
}

/// True when text carries a credential-like marker that must never reach the
/// append-only trace or connection history.
pub fn is_sensitive_trace_text(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    SENSITIVE_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
}

/// Accepts an opaque reference identifier (UUID, run id) only when it is a
/// single bounded token without credentials, whitespace or statement text.
pub fn sanitize_trace_reference(input: Option<&str>, max_len: usize) -> Option<String> {
    let raw = input?.trim();
    if raw.is_empty() || max_len == 0 {
        return None;
    }
    if raw
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return None;
    }
    if is_sensitive_trace_text(raw) {
        return None;
    }
    if raw.len() >= 8 && raw.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    Some(raw.chars().take(max_len).collect())
}

/// Resolves the trace link for one imported credit. The source statement
/// entry's own consented connection and import run are authoritative; only
/// legacy rows that carry no connection fall back to the branch consent.
pub fn resolve_credit_trace_links(
    source_connection_id: Option<&str>,
    source_import_run_id: Option<&str>,
    fallback_consent_connection_id: Option<&str>,
) -> ResolvedTraceLinks {
    let source = sanitize_trace_reference(source_connection_id, 120);
    let fallback = if source.is_none() {
        sanitize_trace_reference(fallback_consent_connection_id, 120)
    } else {
        None
    };
    ResolvedTraceLinks {
        consent_connection_id: source.or(fallback),
        import_run_id: sanitize_trace_reference(source_import_run_id, 120),
    }
}

fn mask_digit_runs(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, output: &mut String| {
        if run.len() >= 8 && run.chars().all(|character| character.is_ascii_digit()) {
            let tail: String = run.chars().skip(run.len().saturating_sub(2)).collect();
            output.push_str("••••");
            output.push_str(&tail);
        } else {
            output.push_str(run);
        }
        run.clear();
    };
    for character in text.chars() {
        if character.is_ascii_digit() {
            run.push(character);
        } else {
            flush(&mut run, &mut output);
            output.push(character);
        }
    }
    flush(&mut run, &mut output);
    output
}

/// Sanitizes a trace reason: credential-like markers become `[redacted]` and
/// long digit runs keep only their final two digits.
pub fn sanitize_trace_reason(input: Option<&str>) -> Option<String> {
    let raw = input?.trim();
    if raw.is_empty() {
        return None;
    }
    if is_sensitive_trace_text(raw) {
        return Some("[redacted]".to_string());
    }
    let flat = raw.replace('\r', " ").replace('\n', " ");
    Some(mask_digit_runs(&flat).chars().take(240).collect())
}

/// Classifies a connection or receipt event into one reference-journey stage.
pub fn classify_journey_stage(event_type: &str) -> Option<&'static str> {
    let normalized = event_type.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "banking.consent_requested"
        | "banking.consent_authorized"
        | "banking.consent_renewed"
        | "banking.consent_revoked"
        | "banking.consent_replay"
        | "banking.consent_failed"
        | "banking.consent_denied"
        | "banking.consent_rejected"
        | "banking.consent_expired"
        | "banking.consent_partial" => Some("consent"),
        "banking.consent_reconnected" => Some("reconnect"),
        "banking.import_failed" => Some("import_failed"),
        "banking.import_retry" | "banking.fetch_retry" => Some("retry"),
        "banking.import_completed"
        | "receipt.recorded"
        | "receipt.confirmed"
        | "receipt.evidence_linked"
        | "receipt.dismissed"
        | "receipt.correction_resolved"
        | "receipt.reversed" => Some("receipt"),
        "reporting.refreshed" | "reporting.snapshot" => Some("reporting"),
        "migration.rollback" | "operational.rollback" => Some("rollback"),
        "erp.receipt_projection" | "erp.projection" => Some("erp"),
        _ => None,
    }
}

/// True when every required stage appears in the traced journey.
pub fn journey_covers_reference_stages(stages: &[&str]) -> bool {
    REFERENCE_JOURNEY_STAGES
        .iter()
        .all(|required| stages.iter().any(|stage| stage == required))
}
