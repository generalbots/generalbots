//! Contact timeline entries for KYC events.
//!
//! The decision must be visible to the customer's owner, and the owner reads
//! the XRM record drawer, which renders `xrm_activities`. A KYC decision
//! therefore writes one activity on the linked contact: a plain row in the same
//! table the XRM composer uses, so both users see it without a second UI.

use botbiometry::kyc::KycState;
use diesel::prelude::*;
use uuid::Uuid;

/// Longest subject the `xrm_activities.subject` column accepts.
const SUBJECT_MAX: usize = 500;

/// Tenant columns a `xrm_activities` row cannot be written without.
#[derive(diesel::QueryableByName)]
struct ActivityScope {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    org_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    bot_id: Option<Uuid>,
}

/// Resolves the org and bot rows that own `branch`. Returns `None` when the
/// branch is unknown, in which case the timeline entry is skipped with a log
/// line instead of failing the decision it documents.
fn activity_scope(conn: &mut diesel::PgConnection, branch: Uuid) -> Option<ActivityScope> {
    let result: QueryResult<ActivityScope> = diesel::sql_query(
        "SELECT b.org_id, ( \
             SELECT id FROM bots \
             WHERE branch_id = b.id AND is_active = true \
             ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1 \
         ) AS bot_id \
         FROM branches b WHERE b.id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(conn);
    match result {
        Ok(scope) => Some(scope),
        Err(error) => {
            log::warn!("kyc: no tenant scope for branch {branch}: {error}");
            None
        }
    }
}

fn truncate(text: &str) -> String {
    if text.chars().count() <= SUBJECT_MAX {
        return text.to_string();
    }
    text.chars().take(SUBJECT_MAX).collect()
}

/// Writes one `xrm_activities` row and propagates a database failure so a
/// caller inside a transaction can roll back the KYC decision atomically.
pub fn record_checked(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    contact_id: Uuid,
    subject: &str,
    description: &str,
) -> QueryResult<()> {
    let Some(scope) = activity_scope(conn, branch) else {
        return Ok(());
    };
    let (Some(org_id), Some(bot_id)) = (scope.org_id, scope.bot_id) else {
        log::warn!("kyc: branch {branch} has no org/bot, timeline entry skipped");
        return Ok(());
    };
    diesel::sql_query(
        "INSERT INTO xrm_activities \
         (id, org_id, bot_id, contact_id, activity_type, subject, description, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, 'kyc', $5, $6, NOW(), $7)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Text, _>(truncate(subject))
    .bind::<diesel::sql_types::Text, _>(description.to_string())
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)?;
    Ok(())
}

/// Writes one `xrm_activities` row for the contact. `activity_type` is `kyc`.
///
/// Failures are logged, never propagated: the decision is already recorded and
/// must not be rolled back because the timeline copy could not be written.
pub fn record(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    contact_id: Uuid,
    subject: &str,
    description: &str,
) {
    if let Err(error) = record_checked(conn, branch, contact_id, subject, description) {
        log::warn!("kyc: timeline entry for contact {contact_id} failed: {error}");
    }
}

/// Timeline subject for a completed decision.
pub fn subject(state: KycState) -> &'static str {
    match state {
        KycState::Approved => "KYC approved",
        KycState::Rejected => "KYC rejected",
        KycState::Expired => "KYC expired",
        _ => "KYC updated",
    }
}

/// Timeline description: the risk the reviewer saw and, for a rejection, why.
pub fn description(
    state: KycState,
    risk_score: Option<i32>,
    reason: Option<&str>,
    actor: &str,
) -> String {
    let score = risk_score
        .map(|score| score.to_string())
        .unwrap_or_else(|| "n/a".to_string());
    match (state, reason) {
        (KycState::Rejected, Some(reason)) => {
            format!("Reason: {reason} (risk score {score}). Reviewer: {actor}.")
        }
        (KycState::Approved, Some(reason)) => {
            format!("Approved with note: {reason} (risk score {score}). Reviewer: {actor}.")
        }
        (_, Some(reason)) => {
            format!(
                "Status '{}': {reason} (risk score {score}). Actor: {actor}.",
                state.as_status()
            )
        }
        (_, None) => format!(
            "Status '{}' (risk score {score}). Actor: {actor}.",
            state.as_status()
        ),
    }
}
