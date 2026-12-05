//! Persistence and registry tests for the enterprise policy (#3197).

use super::*;
use crate::types::enterprise_policy::{
    AuditEntry, ClassificationLevel, ClassificationPolicy, EnterprisePolicy, ProtectionPolicy,
    ProtectionScope,
};
use chrono::Utc;

fn policy_for(level: ClassificationLevel) -> EnterprisePolicy {
    EnterprisePolicy {
        classification: ClassificationPolicy {
            level,
            ..ClassificationPolicy::default()
        },
        audit: crate::types::enterprise_policy::AuditPolicy {
            retention_days: 90,
            on_export: true,
            entries: vec![AuditEntry {
                id: "a1".to_string(),
                kind: "export".to_string(),
                who: "u-alice".to_string(),
                at: Utc::now(),
                detail: "format=csv".to_string(),
            }],
        },
        protection: ProtectionPolicy {
            scope: ProtectionScope::Range,
            target: "A1:B2".to_string(),
            locked: true,
            ..ProtectionPolicy::default()
        },
        ..EnterprisePolicy::default()
    }
}

#[test]
fn the_registry_is_per_workbook_and_defaults_are_permissive() {
    let id = "policy-store-test";
    forget_enterprise_policy(id);
    assert_eq!(enterprise_policy(id), EnterprisePolicy::default());
    set_enterprise_policy(id, policy_for(ClassificationLevel::Restricted));
    assert_eq!(
        enterprise_policy(id).classification.level,
        ClassificationLevel::Restricted
    );
    assert_eq!(
        enterprise_policy("another-sheet"),
        EnterprisePolicy::default()
    );
    forget_enterprise_policy(id);
    assert_eq!(enterprise_policy(id), EnterprisePolicy::default());
}

#[test]
fn the_registry_normalizes_an_incoming_policy() {
    let id = "policy-store-normalize";
    forget_enterprise_policy(id);
    let mut policy = policy_for(ClassificationLevel::Public);
    policy.audit.retention_days = 0;
    policy.protection.target = " a1:b2 ".to_string();
    set_enterprise_policy(id, policy);
    let stored = enterprise_policy(id);
    assert_eq!(stored.audit.retention_days, 1);
    assert_eq!(stored.protection.target, "A1:B2");
    forget_enterprise_policy(id);
}

#[test]
fn update_helper_persists_the_closure_result() {
    let id = "policy-store-update";
    forget_enterprise_policy(id);
    let code = update_enterprise_policy(id, |policy| {
        policy.audit.on_export = true;
        "policy_audit_full"
    });
    assert_eq!(code, "policy_audit_full");
    assert!(enterprise_policy(id).audit.on_export);
    forget_enterprise_policy(id);
}

#[test]
fn the_policy_survives_a_workbook_json_round_trip() {
    let policy = policy_for(ClassificationLevel::Confidential);
    let document = r#"{"id":"s1","name":"Payroll","worksheets":[]}"#;
    let embedded = match embed_policy_in_workbook_json(document, &policy) {
        Ok(json) => json,
        Err(error) => {
            log::warn!("embedding the policy failed: {error}");
            String::new()
        }
    };
    let restored = policy_from_workbook_json(&embedded);
    assert_eq!(restored, policy.normalized());
    assert_eq!(restored.audit.entries.len(), 1);
    assert!(restored.protection.locked);
    // The rest of the document is untouched.
    assert!(embedded.contains("\"Payroll\""));
    let bytes = policy_from_workbook_bytes(embedded.as_bytes());
    assert_eq!(bytes, restored);
}

#[test]
fn a_document_without_a_policy_gets_the_permissive_default() {
    assert_eq!(
        policy_from_workbook_json(r#"{"id":"old","worksheets":[]}"#),
        EnterprisePolicy::default()
    );
    assert_eq!(
        policy_from_workbook_bytes(b"not json"),
        EnterprisePolicy::default()
    );
    assert_eq!(
        policy_from_workbook_json(r#"{"policy":"not-an-object"}"#),
        EnterprisePolicy::default()
    );
}

#[test]
fn embedding_rejects_a_document_that_is_not_an_object() {
    let error = embed_policy_in_workbook_json("[1,2]", &EnterprisePolicy::default())
        .expect_err("an array is not a workbook");
    assert!(error.contains("must be an object"));
    assert!(embed_policy_in_workbook_json("{oops", &EnterprisePolicy::default()).is_err());
}
