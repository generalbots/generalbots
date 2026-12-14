//! #2624 — one process-wide DLP gate shared by chat, streams and exports.
//!
//! The scanner used to exist only in tests, so live traffic was never checked.
//! This module owns a single lazily built `DlpManager` and exposes an async
//! redaction helper. Detection logic lives in `botsecurity-core` only — channels
//! and export handlers must not reimplement the regexes.

use super::*;
use crate::audit::{
    record_security_decision, AuditActor, AuditEventType, AuditOutcome, SecurityDecision,
};
use std::sync::OnceLock;

static DLP: OnceLock<Option<Arc<DlpManager>>> = OnceLock::new();

fn manager() -> Option<&'static Arc<DlpManager>> {
    DLP.get_or_init(|| match DlpManager::with_defaults() {
        Ok(manager) => Some(Arc::new(manager)),
        Err(error) => {
            tracing::error!("DLP manager could not be initialized: {error}");
            None
        }
    })
    .as_ref()
}

/// Scan `content`, record the enforcement decision (hash only — the secret is
/// never stored) and return the scan result. `None` when the scanner cannot be
/// built: DLP fails open here, with a log.
async fn scan_and_record(
    content: &str,
    direction: ScanDirection,
    user_id: Option<Uuid>,
) -> Option<DlpScanResult> {
    let manager = manager()?;
    let result = match user_id {
        Some(user_id) => manager.scan_with_user(content, user_id, direction).await,
        None => manager.scan_direction(content, direction).await,
    };
    if result.has_sensitive_data() || result.blocked {
        manager
            .record_violation(Uuid::nil(), "shared-dlp-gate", user_id, &result, content)
            .await;
        // #2765 — the violation record stores a content hash only, but it is
        // not part of the tamper-evident chain. Emit the enforcement decision
        // with a server-minted actor; `content` is reduced to a fingerprint.
        let actor = match user_id {
            Some(user_id) => AuditActor::user(user_id),
            None => AuditActor::service("dlp"),
        };
        let decision = SecurityDecision {
            event_type: if result.blocked {
                AuditEventType::ThreatDetected
            } else {
                AuditEventType::PolicyViolation
            },
            actor,
            outcome: AuditOutcome::Failure,
            action: "dlp.redact",
            reason_code: if result.blocked {
                "dlp.blocked"
            } else {
                "dlp.redacted"
            },
            payload: content,
        };
        if let Err(error) = record_security_decision(&decision).await {
            tracing::warn!("DLP security decision audit write failed: {error}");
        }
    }
    Some(result)
}

/// The blocked text sent wherever a policy stops the content.
const BLOCKED: &str = "[blocked by DLP policy]";

/// Scan `content`, record a violation (hash only — never the secret) and return
/// the redacted text. A scanner that cannot be built fails open with a log, the
/// same posture as the rest of the library: DLP is defence in depth, not the
/// only gate in front of the model.
pub async fn redact_text(content: &str, direction: ScanDirection, user_id: Option<Uuid>) -> String {
    let Some(result) = scan_and_record(content, direction, user_id).await else {
        return content.to_string();
    };
    if result.blocked {
        return BLOCKED.to_string();
    }
    result
        .redacted_content
        .unwrap_or_else(|| content.to_string())
}

/// #3182 — the inbound gate for a chat turn: e-mail addresses become stable
/// tokens (`⟦email:1⟧`) the model may pass verbatim to a tool, every other
/// secret keeps its redaction label. Returns the text and the token→address
/// map; the caller keeps the map in memory for the turn only.
pub async fn redact_text_with_email_tokens(
    content: &str,
    direction: ScanDirection,
    user_id: Option<Uuid>,
) -> (String, EmailTokenMap) {
    let Some(result) = scan_and_record(content, direction, user_id).await else {
        return (content.to_string(), EmailTokenMap::default());
    };
    if result.blocked {
        return (BLOCKED.to_string(), EmailTokenMap::default());
    }
    let Some(manager) = manager() else {
        return (content.to_string(), EmailTokenMap::default());
    };
    manager.tokenize_emails(content, &result.matches)
}

/// Count of recorded violations, for the admin view. Content is never stored.
pub async fn violation_count() -> usize {
    match manager() {
        Some(manager) => manager.get_violations(usize::MAX, None).await.len(),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn all_sensitive_data_types_are_detected_by_the_shared_gate() {
        let cases: [(SensitiveDataType, &str); 16] = [
            (SensitiveDataType::Email, "alice@example.com"),
            (SensitiveDataType::PhoneNumber, "415-555-0132"),
            (SensitiveDataType::CreditCard, "4111111111111111"),
            (SensitiveDataType::Ssn, "123-45-6789"),
            (SensitiveDataType::IpAddress, "192.168.1.44"),
            (
                SensitiveDataType::ApiKey,
                "api_key=abcdefghijklmnopqrstuvwxyz012345",
            ),
            (SensitiveDataType::Password, "password=hunter2secret"),
            (SensitiveDataType::AwsAccessKey, "AKIAIOSFODNN7EXAMPLE"),
            (
                SensitiveDataType::AwsSecretKey,
                "aws_secret_access_key=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            ),
            (
                SensitiveDataType::PrivateKey,
                "-----BEGIN RSA PRIVATE KEY-----",
            ),
            (
                SensitiveDataType::JwtToken,
                "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc123signature",
            ),
            (SensitiveDataType::BankAccount, "account 123456789012"),
            (SensitiveDataType::PassportNumber, "passport X1234567"),
            (
                SensitiveDataType::DriversLicense,
                "driver's license D1234567",
            ),
            (SensitiveDataType::HealthId, "medicaid id AB123456789"),
            (SensitiveDataType::Custom, "custom-placeholder-not-matched"),
        ];
        let Ok(manager) = DlpManager::with_defaults() else {
            return;
        };
        for (kind, sample) in cases {
            // Custom has no built-in pattern; the other variants must all fire.
            if kind == SensitiveDataType::Custom {
                continue;
            }
            let result = manager.scan(sample).await;
            assert!(
                result.matches.iter().any(|m| m.data_type == kind),
                "{kind:?} was not detected in {sample:?}"
            );
        }
        // Custom is caller-configured: verify a registered pattern is honoured.
        manager
            .add_custom_pattern("uat-custom", r"CUSTOM-[0-9]{6}", SensitiveDataType::Custom)
            .await
            .expect("valid custom pattern");
        let custom = manager.scan("token CUSTOM-123456").await;
        assert!(custom
            .matches
            .iter()
            .any(|m| m.data_type == SensitiveDataType::Custom));
    }

    #[tokio::test]
    async fn redacted_text_never_contains_the_raw_secret() {
        let original = "my card is 4111111111111111 and my key is AKIAIOSFODNN7EXAMPLE";
        let redacted = redact_text(original, ScanDirection::Inbound, None).await;
        assert!(!redacted.contains("4111111111111111"));
        assert!(!redacted.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(redacted.contains("my card is"));
    }

    /// #3182 — the inbound gate hands the model tokens, never an address, and
    /// returns the map the tool path needs to resolve them again.
    #[tokio::test]
    async fn the_inbound_gate_turns_addresses_into_resolvable_tokens() {
        let original = "send it to alice@example.com and cc bob@example.org";
        let (safe, tokens) =
            redact_text_with_email_tokens(original, ScanDirection::Inbound, None).await;
        // No address, no `@` left for the provider request.
        assert!(!safe.contains('@'), "tokenised text kept an address");
        assert!(safe.contains("⟦email:1⟧"));
        assert!(safe.contains("⟦email:2⟧"));
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens.resolve(&safe), original);
    }
}
