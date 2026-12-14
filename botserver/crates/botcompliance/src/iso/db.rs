//! Database mapping for the ISO records.
//!
//! No new table is introduced. Internal audits and management reviews are
//! `compliance_checks` rows with a reserved `check_type`; corrective actions are
//! the existing `compliance_issues`; competence is read from
//! `compliance_training_records`; roles come from the `rbac_*` tables. The
//! records therefore stay visible to the existing report, dashboard and audit
//! trail instead of becoming a second, disconnected store.

use chrono::Utc;
use diesel::prelude::*;
use diesel::result::QueryResult;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use super::audit::{AuditStatus, InternalAudit, ManagementReview, ReviewStatus};
use super::corrective::{
    ClosureEvidence, CorrectionSource, CorrectionStatus, CorrectiveAction,
};
use super::roles::RoleRegistry;
use super::{AUDIT_CHECK_TYPE, REVIEW_CHECK_TYPE};
use crate::schema::{compliance_checks, compliance_issues, compliance_training_records};
use crate::storage::{DbComplianceCheck, DbComplianceIssue, DbTrainingRecord};
use crate::types::{TrainingRecord, TrainingType};

#[derive(QueryableByName)]
struct NameRow {
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    name: String,
}

/// Active roles directly assigned to the user plus the roles inherited from
/// their groups. A role with `is_active = FALSE` is not returned.
pub fn load_user_roles(conn: &mut PgConnection, user_id: Uuid) -> QueryResult<Vec<String>> {
    let rows: Vec<NameRow> = diesel::sql_query(
        "SELECT DISTINCT r.name \
         FROM rbac_roles r \
         JOIN rbac_user_roles ur ON ur.role_id = r.id \
         WHERE ur.user_id = $1 AND r.is_active = TRUE \
         UNION \
         SELECT DISTINCT r.name \
         FROM rbac_roles r \
         JOIN rbac_group_roles gr ON gr.role_id = r.id \
         JOIN rbac_user_groups ug ON ug.group_id = gr.group_id \
         WHERE ug.user_id = $1 AND r.is_active = TRUE \
         ORDER BY 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load::<NameRow>(conn)?;

    Ok(rows.into_iter().map(|row| row.name).collect())
}

/// Every active role on this server, including custom roles.
pub fn load_role_registry(conn: &mut PgConnection) -> QueryResult<RoleRegistry> {
    let rows: Vec<NameRow> =
        diesel::sql_query("SELECT name FROM rbac_roles WHERE is_active = TRUE ORDER BY name")
            .load::<NameRow>(conn)?;
    Ok(RoleRegistry::from_names(
        rows.into_iter().map(|row| row.name),
    ))
}

/// Training records are branch-scoped, exactly like the existing
/// `/api/compliance/training` reader.
pub fn load_training_records(
    conn: &mut PgConnection,
    branch_id: Uuid,
    user_id: Uuid,
) -> QueryResult<Vec<TrainingRecord>> {
    let rows: Vec<DbTrainingRecord> = compliance_training_records::table
        .filter(compliance_training_records::branch_id.eq(branch_id))
        .filter(compliance_training_records::user_id.eq(user_id))
        .order(compliance_training_records::completion_date.desc())
        .load(conn)?;

    Ok(rows.into_iter().map(training_record).collect())
}

fn training_record(row: DbTrainingRecord) -> TrainingRecord {
    TrainingRecord {
        id: row.id,
        user_id: row.user_id,
        training_type: row
            .training_type
            .parse()
            .unwrap_or(TrainingType::SecurityAwareness),
        training_name: row.training_name,
        provider: row.provider,
        score: row.score,
        passed: row.passed,
        completion_date: row.completion_date,
        valid_until: row.valid_until,
        certificate_url: row.certificate_url,
    }
}

fn parse_result<T: DeserializeOwned>(
    value: Option<&serde_json::Value>,
    label: &str,
    id: Uuid,
) -> Option<T> {
    let value = value?;
    match serde_json::from_value(value.clone()) {
        Ok(parsed) => Some(parsed),
        Err(error) => {
            log::warn!("compliance iso: ignoring malformed {label} record {id}: {error}");
            None
        }
    }
}

fn status_label(status: AuditStatus) -> &'static str {
    match status {
        AuditStatus::Planned => "planned",
        AuditStatus::InProgress => "in_progress",
        AuditStatus::Completed => "completed",
        AuditStatus::Cancelled => "cancelled",
    }
}

fn review_label(status: ReviewStatus) -> &'static str {
    match status {
        ReviewStatus::Planned => "planned",
        ReviewStatus::Completed => "completed",
        ReviewStatus::Cancelled => "cancelled",
    }
}

pub fn load_audits(conn: &mut PgConnection, branch_id: Uuid) -> QueryResult<Vec<InternalAudit>> {
    let rows: Vec<DbComplianceCheck> = compliance_checks::table
        .filter(compliance_checks::branch_id.eq(branch_id))
        .filter(compliance_checks::check_type.eq(AUDIT_CHECK_TYPE.to_string()))
        .order(compliance_checks::created_at.desc())
        .load(conn)?;

    Ok(rows
        .into_iter()
        .filter_map(|row| parse_result(row.result.as_ref(), "internal audit", row.id))
        .collect())
}

pub fn load_reviews(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> QueryResult<Vec<ManagementReview>> {
    let rows: Vec<DbComplianceCheck> = compliance_checks::table
        .filter(compliance_checks::branch_id.eq(branch_id))
        .filter(compliance_checks::check_type.eq(REVIEW_CHECK_TYPE.to_string()))
        .order(compliance_checks::created_at.desc())
        .load(conn)?;

    Ok(rows
        .into_iter()
        .filter_map(|row| parse_result(row.result.as_ref(), "management review", row.id))
        .collect())
}

/// Corrective actions are the issue rows; the source check links a finding to
/// the internal audit or management review that raised it.
pub fn load_actions(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> QueryResult<Vec<CorrectiveAction>> {
    let rows: Vec<DbComplianceIssue> = compliance_issues::table
        .filter(compliance_issues::branch_id.eq(branch_id))
        .order(compliance_issues::updated_at.desc())
        .load(conn)?;

    Ok(rows.iter().map(action_from_issue).collect())
}

/// Build the corrective-action view of an issue.
///
/// The issue table stores the finding and the remediation plan but has no
/// dedicated root-cause or effectiveness column, so `root_cause` stays empty
/// for rows created before the ISO flow. Those rows are reported as not
/// closable rather than being silently treated as verified.
pub fn action_from_issue(issue: &DbComplianceIssue) -> CorrectiveAction {
    let closure = match issue.resolved_by {
        Some(verified_by) => Some(ClosureEvidence {
            verified_by,
            verified_at: issue.resolved_at.unwrap_or(issue.updated_at),
            evidence_reference: issue.resolution_notes.clone().unwrap_or_default(),
            effectiveness_checked: false,
        }),
        None => None,
    };

    CorrectiveAction {
        id: issue.id,
        source: if issue.check_id.is_some() {
            CorrectionSource::InternalAudit
        } else {
            CorrectionSource::Other
        },
        source_check_id: issue.check_id,
        description: issue.title.clone(),
        root_cause: String::new(),
        planned_action: issue.remediation.clone().unwrap_or_default(),
        owner_id: issue.assigned_to,
        due_date: issue.due_date.map(|due| due.date_naive()),
        status: CorrectionStatus::from_stored(&issue.status),
        closure,
    }
}

fn result_json<T: serde::Serialize>(value: &T) -> Result<serde_json::Value, crate::ComplianceError> {
    serde_json::to_value(value).map_err(|error| crate::ComplianceError::Internal(error.to_string()))
}

pub fn store_audit(
    conn: &mut PgConnection,
    branch_id: Uuid,
    audit: &InternalAudit,
) -> Result<(), crate::ComplianceError> {
    let now = Utc::now();
    let row = DbComplianceCheck {
        id: audit.id,
        branch_id,
        status: Some(status_label(audit.status).to_string()),
        checked_at: audit.performed_at,
        checked_by: Some(audit.auditor_id),
        created_at: now,
        updated_at: now,
        org_id: None,
        bot_id: None,
        check_type: AUDIT_CHECK_TYPE.to_string(),
        target_type: Some("internal_audit".to_string()),
        target_id: None,
        result: Some(result_json(audit)?),
    };

    diesel::insert_into(compliance_checks::table)
        .values(&row)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| crate::ComplianceError::Database(error.to_string()))
}

pub fn update_audit(
    conn: &mut PgConnection,
    branch_id: Uuid,
    audit: &InternalAudit,
) -> Result<(), crate::ComplianceError> {
    let mut row: DbComplianceCheck = compliance_checks::table
        .filter(compliance_checks::id.eq(audit.id))
        .filter(compliance_checks::branch_id.eq(branch_id))
        .filter(compliance_checks::check_type.eq(AUDIT_CHECK_TYPE.to_string()))
        .first(conn)
        .map_err(|error| crate::ComplianceError::Database(error.to_string()))?;

    row.status = Some(status_label(audit.status).to_string());
    row.checked_at = audit.performed_at;
    row.checked_by = Some(audit.auditor_id);
    row.updated_at = Utc::now();
    row.result = Some(result_json(audit)?);

    diesel::update(compliance_checks::table.find(audit.id))
        .set(&row)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| crate::ComplianceError::Database(error.to_string()))
}

pub fn store_review(
    conn: &mut PgConnection,
    branch_id: Uuid,
    review: &ManagementReview,
) -> Result<(), crate::ComplianceError> {
    let now = Utc::now();
    let row = DbComplianceCheck {
        id: review.id,
        branch_id,
        status: Some(review_label(review.status).to_string()),
        checked_at: review.held_at,
        checked_by: review.chair_id,
        created_at: now,
        updated_at: now,
        org_id: None,
        bot_id: None,
        check_type: REVIEW_CHECK_TYPE.to_string(),
        target_type: Some("management_review".to_string()),
        target_id: None,
        result: Some(result_json(review)?),
    };

    diesel::insert_into(compliance_checks::table)
        .values(&row)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| crate::ComplianceError::Database(error.to_string()))
}

pub fn update_review(
    conn: &mut PgConnection,
    branch_id: Uuid,
    review: &ManagementReview,
) -> Result<(), crate::ComplianceError> {
    let mut row: DbComplianceCheck = compliance_checks::table
        .filter(compliance_checks::id.eq(review.id))
        .filter(compliance_checks::branch_id.eq(branch_id))
        .filter(compliance_checks::check_type.eq(REVIEW_CHECK_TYPE.to_string()))
        .first(conn)
        .map_err(|error| crate::ComplianceError::Database(error.to_string()))?;

    row.status = Some(review_label(review.status).to_string());
    row.checked_at = review.held_at;
    row.checked_by = review.chair_id;
    row.updated_at = Utc::now();
    row.result = Some(result_json(review)?);

    diesel::update(compliance_checks::table.find(review.id))
        .set(&row)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| crate::ComplianceError::Database(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(status: &str, resolved_by: Option<Uuid>, notes: Option<&str>) -> DbComplianceIssue {
        let now = Utc::now();
        DbComplianceIssue {
            id: Uuid::new_v4(),
            org_id: Uuid::nil(),
            bot_id: Uuid::nil(),
            check_id: Some(Uuid::new_v4()),
            severity: "high".to_string(),
            title: "leaver retained access".to_string(),
            description: "observed during the access review".to_string(),
            remediation: Some("gate the offboarding checklist".to_string()),
            due_date: Some(now),
            assigned_to: Some(Uuid::new_v4()),
            status: status.to_string(),
            resolved_at: resolved_by.map(|_| now),
            resolved_by,
            resolution_notes: notes.map(str::to_string),
            created_at: now,
            updated_at: now,
            branch_id: Uuid::new_v4(),
        }
    }

    #[test]
    fn a_resolved_issue_stays_pending_verification_until_verified() {
        let verifier = Uuid::new_v4();
        let action = action_from_issue(&issue("resolved", Some(verifier), Some("rechecked")));
        assert_eq!(action.status, CorrectionStatus::PendingVerification);
        assert!(!action.can_close());
        let closure = action.closure.clone().expect("closure evidence");
        assert_eq!(closure.verified_by, verifier);
        assert_eq!(closure.evidence_reference, "rechecked");
        assert!(!closure.effectiveness_checked);
    }

    #[test]
    fn a_closed_issue_without_a_verifier_has_no_closure_evidence() {
        let action = action_from_issue(&issue("closed", None, Some("done")));
        assert_eq!(action.status, CorrectionStatus::Closed);
        assert!(action.closure.is_none());
    }

    #[test]
    fn an_issue_maps_onto_a_corrective_action() {
        let action = action_from_issue(&issue("open", None, None));
        assert_eq!(action.status, CorrectionStatus::Open);
        assert_eq!(action.source, CorrectionSource::InternalAudit);
        assert!(action.source_check_id.is_some());
        assert_eq!(action.planned_action, "gate the offboarding checklist");
        assert!(action.owner_id.is_some());
        assert!(action.due_date.is_some());
    }
}
