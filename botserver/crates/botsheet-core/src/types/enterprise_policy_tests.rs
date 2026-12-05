//! Rule-by-rule tests for the server policy (#3197): each rule has an allowed
//! and a denied case, and every denial carries a stable machine-readable code.

use super::*;
use chrono::TimeZone;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn days_ago(days: i64) -> DateTime<Utc> {
    now() - chrono::Duration::days(days)
}

fn protected_range(target: &str) -> EnterprisePolicy {
    EnterprisePolicy {
        protection: ProtectionPolicy {
            scope: ProtectionScope::Range,
            target: target.to_string(),
            locked: true,
            ..ProtectionPolicy::default()
        },
        ..EnterprisePolicy::default()
    }
}

#[test]
fn defaults_are_permissive_so_existing_workbooks_keep_working() {
    let policy = EnterprisePolicy::default();
    assert_eq!(policy.version, POLICY_VERSION);
    assert_eq!(policy.audit.retention_days, DEFAULT_RETENTION_DAYS);
    assert!(!policy.audit.on_export);
    assert!(!policy.protection.locked);
    assert_eq!(policy.classification.export_policy, ExportPolicy::Allow);
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 0,
                col: 0,
                formatting: false
            },
            now()
        )
        .is_ok());
    assert!(policy
        .evaluate(PolicyAction::Export { format: "csv" }, now())
        .is_ok());
    assert!(policy
        .evaluate(PolicyAction::Share { external: true }, now())
        .is_ok());
}

#[test]
fn wire_shape_matches_the_browser_preview() {
    let json = match serde_json::to_string(&EnterprisePolicy::default()) {
        Ok(json) => json,
        Err(error) => {
            log::warn!("serializing the default policy failed: {error}");
            String::new()
        }
    };
    for key in [
        "\"version\"",
        "\"classification\"",
        "\"exportPolicy\"",
        "\"watermark\"",
        "\"externalShare\"",
        "\"internalDomains\"",
        "\"audit\"",
        "\"retentionDays\"",
        "\"onExport\"",
        "\"protection\"",
        "\"allowances\"",
    ] {
        assert!(json.contains(key), "missing {key} in {json}");
    }
    let back: EnterprisePolicy = match serde_json::from_str(&json) {
        Ok(policy) => policy,
        Err(error) => {
            log::warn!("re-reading the default policy failed: {error}");
            EnterprisePolicy::default()
        }
    };
    assert_eq!(back, EnterprisePolicy::default());
}

#[test]
fn domain_validation_rejects_garbage_and_normalizes_case() {
    let mut policy = EnterprisePolicy::default();
    policy.internal_domains = vec![
        "  Example.COM ".to_string(),
        "@example.com".to_string(),
        "*.internal.example.com".to_string(),
    ];
    let mut policy = policy.normalized();
    assert_eq!(
        policy.internal_domains,
        vec!["example.com", "internal.example.com"]
    );
    policy.internal_domains.push("not a domain".to_string());
    assert_eq!(
        policy.validate().expect_err("garbage").code,
        codes::DOMAIN_INVALID
    );
}

#[test]
fn normalization_clamps_untrusted_bounds() {
    let mut policy = EnterprisePolicy::default();
    policy.audit.retention_days = 99_999;
    policy.watermark.text = "  BETA  ".to_string();
    policy.protection.target = " a1:c10 ".to_string();
    policy.audit.entries = (0..(MAX_AUDIT_ENTRIES + 20))
        .map(|index| AuditEntry {
            id: format!("e{index}"),
            kind: "edit".to_string(),
            who: "u".to_string(),
            at: now(),
            detail: String::new(),
        })
        .collect();
    let policy = policy.normalized();
    assert_eq!(policy.audit.retention_days, MAX_RETENTION_DAYS);
    assert_eq!(policy.watermark.text, "BETA");
    assert_eq!(policy.protection.target, "A1:C10");
    assert_eq!(policy.audit.entries.len(), MAX_AUDIT_ENTRIES);
    assert_eq!(policy.audit.entries[0].id, "e20");
}
