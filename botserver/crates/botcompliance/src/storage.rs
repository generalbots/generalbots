use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::schema::{
    compliance_access_reviews, compliance_audit_log, compliance_checks, compliance_control_evidence,
    compliance_controls, compliance_evidence, compliance_frameworks, compliance_issues,
    compliance_risk_assessments, compliance_risks, compliance_training_records,
};

use crate::types::{
    ActionResult, AuditEventType, AuditLogEntry, ComplianceCheckResult, ComplianceFramework,
    ComplianceIssueResult, ComplianceStatus, Severity,
};

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_checks)]
pub struct DbComplianceCheck {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub status: Option<String>,
    pub checked_at: Option<DateTime<Utc>>,
    pub checked_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub org_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub check_type: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub result: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_issues)]
pub struct DbComplianceIssue {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub check_id: Option<Uuid>,
    pub severity: String,
    pub title: String,
    pub description: String,
    pub remediation: Option<String>,
    pub due_date: Option<DateTime<Utc>>,
    pub assigned_to: Option<Uuid>,
    pub status: String,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolved_by: Option<Uuid>,
    pub resolution_notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = compliance_audit_log)]
pub struct DbAuditLog {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub event_type: String,
    pub user_id: Option<Uuid>,
    pub resource_type: String,
    pub resource_id: String,
    pub action: String,
    pub result: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = compliance_evidence)]
pub struct DbEvidence {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub check_id: Option<Uuid>,
    pub issue_id: Option<Uuid>,
    pub evidence_type: String,
    pub title: String,
    pub description: Option<String>,
    pub file_url: Option<String>,
    pub file_name: Option<String>,
    pub file_size: Option<i32>,
    pub mime_type: Option<String>,
    pub metadata: serde_json::Value,
    pub collected_at: DateTime<Utc>,
    pub collected_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_risk_assessments)]
pub struct DbRiskAssessment {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub title: String,
    pub assessor_id: Uuid,
    pub methodology: String,
    pub overall_risk_score: BigDecimal,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub next_review_date: Option<NaiveDate>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = compliance_risks)]
pub struct DbRisk {
    pub id: Uuid,
    pub assessment_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub category: String,
    pub likelihood_score: i32,
    pub impact_score: i32,
    pub risk_score: i32,
    pub risk_level: String,
    pub current_controls: serde_json::Value,
    pub treatment_strategy: String,
    pub status: String,
    pub owner_id: Option<Uuid>,
    pub due_date: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = compliance_training_records)]
pub struct DbTrainingRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
    pub training_type: String,
    pub training_name: String,
    pub provider: Option<String>,
    pub score: Option<i32>,
    pub passed: bool,
    pub completion_date: DateTime<Utc>,
    pub valid_until: Option<DateTime<Utc>>,
    pub certificate_url: Option<String>,
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_access_reviews)]
pub struct DbAccessReview {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub user_id: Uuid,
    pub reviewer_id: Uuid,
    pub review_date: DateTime<Utc>,
    pub permissions_reviewed: serde_json::Value,
    pub anomalies: serde_json::Value,
    pub recommendations: serde_json::Value,
    pub status: String,
    pub approved_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

/// How many checks the Checks tab and the report aggregate. One constant keeps
/// the score the reviewer reads identical to the score the report returns.
pub const SCORE_SAMPLE_LIMIT: i64 = 200;

/// Control identity stored inside a check's `result` JSON.
///
/// `handle_run_check` writes `control_id`/`control_name` there; #3080 found the
/// reader returning empty strings, so the Checks tab (and the framework page)
/// showed blank control names and a reviewer could not see which control failed.
pub fn control_fields(result: Option<&serde_json::Value>) -> (String, String) {
    fn read(result: Option<&serde_json::Value>, key: &str) -> String {
        result
            .and_then(|value| value.get(key))
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string()
    }
    (read(result, "control_id"), read(result, "control_name"))
}

/// Overall compliance score: the mean of the per-check scores.
///
/// The report and the Checks tab both use this definition, so the number the
/// reviewer compares can never disagree with the tab (failure signal of #3080).
pub fn overall_score(checks: &[ComplianceCheckResult]) -> f64 {
    if checks.is_empty() {
        return 0.0;
    }
    let total: f64 = checks.iter().map(|check| check.score).sum();
    total / checks.len() as f64
}

pub fn db_check_to_result(
    db: DbComplianceCheck,
    issues: Vec<ComplianceIssueResult>,
) -> ComplianceCheckResult {
    let framework: ComplianceFramework = db.check_type.parse().unwrap_or(ComplianceFramework::Gdpr);
    // #3199 — one vocabulary: the stored label (canonical or a legacy
    // `pass`/`fail` written by the old scan) maps through `ComplianceStatus`.
    let status: ComplianceStatus = match db.status.as_deref() {
        Some(stored) => stored.parse().unwrap_or_else(|error| {
            log::warn!("compliance: unrecognised stored check status: {error}");
            ComplianceStatus::InProgress
        }),
        None => ComplianceStatus::InProgress,
    };
    let score: f64 = db
        .result
        .as_ref()
        .and_then(|r| r.get("score").and_then(|v| v.as_f64()))
        .unwrap_or(0.0);
    let (control_id, control_name) = control_fields(db.result.as_ref());
    let checked_at = db.checked_at.unwrap_or(db.created_at);

    ComplianceCheckResult {
        id: db.id,
        framework,
        control_id,
        control_name,
        status,
        score,
        checked_at,
        checked_by: db.checked_by,
        issues,
        evidence: Vec::new(),
        notes: None,
    }
}

pub fn db_issue_to_result(db: DbComplianceIssue) -> ComplianceIssueResult {
    let severity: Severity = db.severity.parse().unwrap_or(Severity::Medium);
    let status = db.status;

    ComplianceIssueResult {
        id: db.id,
        severity,
        title: db.title,
        description: db.description,
        remediation: db.remediation,
        due_date: db.due_date,
        assigned_to: db.assigned_to,
        status,
    }
}

pub fn db_audit_to_entry(db: DbAuditLog) -> AuditLogEntry {
    let event_type: AuditEventType = db.event_type.parse().unwrap_or(AuditEventType::Access);
    let result: ActionResult = db.result.parse().unwrap_or(ActionResult::Success);
    let metadata: HashMap<String, String> = serde_json::from_value(db.metadata).unwrap_or_else(|e| {
        log::warn!("Failed to parse audit log metadata: {e}");
        HashMap::new()
    });

    AuditLogEntry {
        id: db.id,
        timestamp: db.created_at,
        event_type,
        user_id: db.user_id,
        resource_type: db.resource_type,
        resource_id: db.resource_id,
        action: db.action,
        result,
        ip_address: db.ip_address,
        user_agent: db.user_agent,
        metadata,
    }
}

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_frameworks)]
pub struct DbComplianceFramework {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub framework_key: String,
    pub status: String,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_controls)]
pub struct DbComplianceControl {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub framework_id: Uuid,
    pub control_id: String,
    pub title: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub is_mandatory: bool,
    pub version: String,
    pub status: String,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Queryable, Insertable, AsChangeset, Serialize, Deserialize)]
#[diesel(table_name = compliance_control_evidence)]
pub struct DbComplianceControlEvidence {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub control_id: Uuid,
    pub file_path: String,
    pub description: Option<String>,
    pub evidence_type: String,
    pub status: String,
    pub owner_id: Option<Uuid>,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub fn db_risk_assessment_to_json(db: DbRiskAssessment) -> serde_json::Value {
    serde_json::json!({
        "id": db.id,
        "title": db.title,
        "assessor_id": db.assessor_id,
        "methodology": db.methodology,
        "overall_risk_score": db.overall_risk_score,
        "status": db.status,
        "started_at": db.started_at,
        "completed_at": db.completed_at,
        "next_review_date": db.next_review_date,
        "notes": db.notes,
    })
}

#[cfg(test)]
mod score_tests {
    use super::*;
    use crate::types::ComplianceStatus;

    fn check(score: f64, status: ComplianceStatus) -> ComplianceCheckResult {
        ComplianceCheckResult {
            id: Uuid::new_v4(),
            framework: ComplianceFramework::Gdpr,
            control_id: "gdpr_7.2".to_string(),
            control_name: "Data Retention Policy".to_string(),
            status,
            score,
            checked_at: Utc::now(),
            checked_by: None,
            issues: Vec::new(),
            evidence: Vec::new(),
            notes: None,
        }
    }

    #[test]
    fn the_overall_score_is_the_mean_of_the_check_scores() {
        let checks = vec![
            check(90.0, ComplianceStatus::Compliant),
            check(80.0, ComplianceStatus::PartialCompliance),
            check(70.0, ComplianceStatus::NonCompliant),
        ];
        assert_eq!(overall_score(&checks), 80.0);
    }

    #[test]
    fn an_empty_check_set_scores_zero() {
        assert_eq!(overall_score(&[]), 0.0);
    }

    #[test]
    fn a_status_ratio_is_not_the_score() {
        // Two of three checks compliant would read as 67% as a ratio; the score
        // is the mean of the per-check scores (80), and the report and the tab
        // must both show that same number.
        let checks = vec![
            check(90.0, ComplianceStatus::Compliant),
            check(80.0, ComplianceStatus::Compliant),
            check(70.0, ComplianceStatus::NonCompliant),
        ];
        let compliant = checks
            .iter()
            .filter(|check| check.status == ComplianceStatus::Compliant)
            .count();
        let ratio = (compliant as f64 / checks.len() as f64) * 100.0;
        assert_ne!(ratio.round() as i64, overall_score(&checks).round() as i64);
        assert_eq!(overall_score(&checks), 80.0);
    }

    #[test]
    fn control_identity_comes_from_the_stored_result() {
        let result = serde_json::json!({
            "control_id": "gdpr_7.2",
            "control_name": "Data Retention Policy",
            "score": 95.0
        });
        let (id, name) = control_fields(Some(&result));
        assert_eq!(id, "gdpr_7.2");
        assert_eq!(name, "Data Retention Policy");
    }

    #[test]
    fn a_check_without_a_stored_control_keeps_empty_fields() {
        let (id, name) = control_fields(None);
        assert!(id.is_empty());
        assert!(name.is_empty());
        let (id, name) = control_fields(Some(&serde_json::json!({ "score": 12.0 })));
        assert!(id.is_empty());
        assert!(name.is_empty());
        // The scanned-row round trip lives in `types/tests.rs`, next to the
        // enum contract it verifies (#3199).
    }
}
