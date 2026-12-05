//! Rule-by-rule tests for the server policy (#3197): each rule has an allowed
//! and a denied case, and every denial carries a stable machine-readable code.

use super::*;
use crate::types::enterprise_policy::*;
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
fn parse_range_accepts_anchors_sheet_prefix_and_reversed_bounds() {
    assert_eq!(parse_range("A1:C10"), Some(((0, 0), (9, 2))));
    assert_eq!(parse_range("$B$2:$B$4"), Some(((1, 1), (3, 1))));
    assert_eq!(parse_range("Sheet2!C10:A1"), Some(((0, 0), (9, 2))));
    assert_eq!(parse_range("D5"), Some(((4, 3), (4, 3))));
    assert_eq!(parse_range("not-a-range"), None);
    assert_eq!(parse_range(""), None);
}

#[test]
fn range_protection_denies_writes_inside_and_allows_outside() {
    let policy = protected_range("A1:C10");
    let inside = policy.evaluate(
        PolicyAction::WriteCell {
            row: 4,
            col: 1,
            formatting: false,
        },
        now(),
    );
    assert_eq!(
        inside.expect_err("inside must be refused").code,
        codes::RANGE_PROTECTED
    );
    assert_eq!(
        policy
            .evaluate(
                PolicyAction::WriteCell {
                    row: 4,
                    col: 1,
                    formatting: false
                },
                now()
            )
            .expect_err("denied")
            .status,
        PolicyStatus::Forbidden
    );
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 20,
                col: 9,
                formatting: false
            },
            now()
        )
        .is_ok());
}

#[test]
fn a_single_cell_target_is_a_one_by_one_range() {
    let policy = protected_range("B2");
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 1,
                col: 1,
                formatting: false
            },
            now()
        )
        .is_err());
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 1,
                col: 2,
                formatting: false
            },
            now()
        )
        .is_ok());
}

#[test]
fn formatting_is_allowed_only_when_the_allowance_is_on() {
    let mut policy = protected_range("A1:C10");
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 1,
                col: 1,
                formatting: true
            },
            now()
        )
        .is_err());
    policy
        .protection
        .allowances
        .insert("format".to_string(), true);
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 1,
                col: 1,
                formatting: true
            },
            now()
        )
        .is_ok());
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 1,
                col: 1,
                formatting: false
            },
            now()
        )
        .is_err());
}

#[test]
fn workbook_scope_protection_covers_every_cell() {
    let policy = EnterprisePolicy {
        protection: ProtectionPolicy {
            scope: ProtectionScope::Workbook,
            locked: true,
            ..ProtectionPolicy::default()
        },
        ..EnterprisePolicy::default()
    };
    assert!(policy.protection.locked);
    assert!(policy
        .evaluate(
            PolicyAction::WriteCell {
                row: 900,
                col: 40,
                formatting: false
            },
            now()
        )
        .is_err());
}

#[test]
fn export_policy_denies_and_requires_approval_with_stable_codes() {
    let mut policy = EnterprisePolicy::default();
    policy.classification.export_policy = ExportPolicy::Deny;
    assert_eq!(
        policy
            .evaluate(PolicyAction::Export { format: "csv" }, now())
            .expect_err("denied")
            .code,
        codes::EXPORT_DENIED
    );
    policy.classification.export_policy = ExportPolicy::Approve;
    assert_eq!(
        policy
            .evaluate(PolicyAction::Export { format: "pdf" }, now())
            .expect_err("approval")
            .code,
        codes::EXPORT_APPROVAL_REQUIRED
    );
    policy.classification.export_policy = ExportPolicy::Allow;
    assert!(policy
        .evaluate(PolicyAction::Export { format: "pdf" }, now())
        .is_ok());
}

#[test]
fn a_required_watermark_needs_text_before_it_is_stored_or_used() {
    let mut policy = EnterprisePolicy::default();
    policy.watermark.required = true;
    assert_eq!(
        policy.validate().expect_err("empty watermark").code,
        codes::WATERMARK_TEXT_REQUIRED
    );
    assert_eq!(
        policy
            .evaluate(PolicyAction::Export { format: "csv" }, now())
            .expect_err("export without text")
            .code,
        codes::WATERMARK_TEXT_REQUIRED
    );
    policy.watermark.text = "  CONFIDENTIAL  ".to_string();
    let policy = policy.normalized();
    assert_eq!(policy.watermark.text, "CONFIDENTIAL");
    assert!(policy.validate().is_ok());
    assert!(policy
        .evaluate(PolicyAction::Export { format: "csv" }, now())
        .is_ok());
}

#[test]
fn external_share_restriction_denies_only_external_grantees() {
    let mut policy = EnterprisePolicy::default();
    policy.external_share = ExternalShare::Deny;
    assert_eq!(
        policy
            .evaluate(PolicyAction::Share { external: true }, now())
            .expect_err("external denied")
            .code,
        codes::EXTERNAL_SHARE_DENIED
    );
    assert!(policy
        .evaluate(PolicyAction::Share { external: false }, now())
        .is_ok());
}

#[test]
fn retention_window_is_validated_and_entries_older_than_it_are_refused() {
    let mut policy = EnterprisePolicy::default();
    policy.audit.retention_days = 0;
    assert_eq!(
        policy.validate().expect_err("zero").code,
        codes::RETENTION_OUT_OF_RANGE
    );
    policy.audit.retention_days = MAX_RETENTION_DAYS + 1;
    assert_eq!(
        policy.validate().expect_err("too large").code,
        codes::RETENTION_OUT_OF_RANGE
    );
    policy.audit.retention_days = 30;
    assert!(policy.validate().is_ok());
    assert_eq!(
        policy
            .evaluate(PolicyAction::AppendAudit { at: days_ago(31) }, now())
            .expect_err("expired")
            .code,
        codes::AUDIT_ENTRY_EXPIRED
    );
    assert!(policy
        .evaluate(PolicyAction::AppendAudit { at: days_ago(2) }, now())
        .is_ok());
}

#[test]
fn expired_entries_are_pruned_from_the_effective_policy() {
    let mut policy = EnterprisePolicy::default();
    policy.audit.retention_days = 10;
    policy.audit.entries = vec![
        AuditEntry {
            id: "old".to_string(),
            kind: "edit".to_string(),
            who: "u-alice".to_string(),
            at: days_ago(30),
            detail: String::new(),
        },
        AuditEntry {
            id: "new".to_string(),
            kind: "edit".to_string(),
            who: "u-alice".to_string(),
            at: days_ago(1),
            detail: String::new(),
        },
    ];
    let effective = policy.effective(now());
    assert_eq!(effective.audit.entries.len(), 1);
    assert_eq!(effective.audit.entries[0].id, "new");
    assert_eq!(policy.live_entries(now()).len(), 1);
}

#[test]
fn audit_on_export_blocks_an_export_that_cannot_be_recorded() {
    let mut policy = EnterprisePolicy::default();
    policy.audit.on_export = true;
    policy.audit.entries = (0..MAX_AUDIT_ENTRIES)
        .map(|index| AuditEntry {
            id: format!("e{index}"),
            kind: "edit".to_string(),
            who: "u-alice".to_string(),
            at: days_ago(0),
            detail: String::new(),
        })
        .collect();
    assert_eq!(
        policy
            .evaluate(PolicyAction::Export { format: "csv" }, now())
            .expect_err("full trail")
            .code,
        codes::AUDIT_FULL
    );
    policy.audit.entries.truncate(MAX_AUDIT_ENTRIES - 1);
    assert!(policy
        .evaluate(PolicyAction::Export { format: "csv" }, now())
        .is_ok());
}

#[test]
fn audit_append_stamps_the_server_identity_and_prunes_first() {
    let mut policy = EnterprisePolicy::default();
    policy.audit.retention_days = 10;
    policy.audit.entries = vec![AuditEntry {
        id: "stale".to_string(),
        kind: "edit".to_string(),
        who: "u-alice".to_string(),
        at: days_ago(40),
        detail: String::new(),
    }];
    let entry = policy
        .append_audit("Export", "u-bob", "format=csv", now(), now())
        .expect("append allowed");
    assert_eq!(entry.kind, "export");
    assert_eq!(entry.who, "u-bob");
    assert_eq!(policy.audit.entries.len(), 1);
    assert_eq!(policy.audit.entries[0].id, entry.id);
}

#[test]
fn history_records_who_changed_what_and_is_bounded() {
    let policy = EnterprisePolicy::default();
    let mut next = policy.clone();
    next.classification.export_policy = ExportPolicy::Deny;
    next.external_share = ExternalShare::Deny;
    let summary = policy.change_summary(&next);
    assert!(summary.contains("export=Deny"), "summary was {summary}");
    assert!(
        summary.contains("external_share=Deny"),
        "summary was {summary}"
    );

    let mut stored = EnterprisePolicy::default();
    for index in 0..(MAX_HISTORY_ENTRIES + 5) {
        stored.record_change("u-alice", &format!("change {index}"), now());
    }
    assert_eq!(stored.history.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(stored.updated_by.as_deref(), Some("u-alice"));
    assert!(stored.updated_at.is_some());
}
