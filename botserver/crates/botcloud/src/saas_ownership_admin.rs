//! Feature switch, ownership summary and quarantine review store for #4225.

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::saas_reconciliation::{
    LegacyOwnerMapping, MappingConfidence, QuarantineReason, ReconciliationReport,
};
use crate::saas_reconciliation_store::{db_refusal, ensure_multi_seller_gate};


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureSwitchDecision {
    pub enabled: bool,
    pub revision: i64,
    pub stopped_new_seller_writes: bool,
}

/// Pure transition used before the DB update. Enabling requires a clear review
/// queue; disabling always works and keeps every mapping/link intact.
pub fn feature_switch_transition(
    current_enabled: bool,
    target_enabled: bool,
    expected_revision: i64,
    actual_revision: i64,
    gate_ok: bool,
    reason: &str,
) -> Result<FeatureSwitchDecision, CommercialRefusal> {
    if reason.trim().chars().count() < 4 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "A feature switch reason is required.",
        ));
    }
    if expected_revision != actual_revision {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::StaleRevision,
            "The installation changed; reload before switching multi-seller sales.",
        ));
    }
    if target_enabled && !gate_ok {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::AmbiguousOwnership,
            "Resolve every quarantined legacy row before enabling multi-seller sales.",
        ));
    }
    Ok(FeatureSwitchDecision {
        enabled: target_enabled,
        revision: actual_revision + 1,
        stopped_new_seller_writes: current_enabled && !target_enabled,
    })
}

/// Validates account/provider consistency and the quarantine gate before
/// enabling multi-seller writes. Existing rows are never rewritten on failure.
pub fn validate_multi_seller_constraints(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<(), CommercialRefusal> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let mismatched = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM saas_commercial_record_links l \
           JOIN saas_customer_accounts a \
             ON a.installation_id = l.installation_id AND a.id = l.customer_account_id \
          WHERE l.installation_id = $1 AND a.provider_id <> l.provider_id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<CountRow>(conn)
    .map(|row| row.count)
    .map_err(|e| db_refusal("ownership constraint validation", e))?;
    if mismatched > 0 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::AccountProviderMismatch,
            "Commercial record links do not match their customer account provider.",
        ));
    }
    ensure_multi_seller_gate(conn, installation_id)
}

pub fn set_feature_switch(
    conn: &mut PgConnection,
    installation_id: Uuid,
    target_enabled: bool,
    expected_revision: i64,
    reason: &str,
) -> Result<FeatureSwitchDecision, CommercialRefusal> {
    #[derive(QueryableByName)]
    struct StateRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        multi_seller_enabled: bool,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        revision: i64,
    }
    let state = diesel::sql_query(
        "SELECT multi_seller_enabled, revision FROM saas_installations WHERE id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<StateRow>(conn)
    .optional()
    .map_err(|e| db_refusal("feature switch read", e))?
    .ok_or_else(|| {
        CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "The installation does not exist.",
        )
    })?;
    let gate_ok = validate_multi_seller_constraints(conn, installation_id).is_ok();
    let decision = feature_switch_transition(
        state.multi_seller_enabled,
        target_enabled,
        expected_revision,
        state.revision,
        gate_ok,
        reason,
    )?;
    diesel::sql_query(
        "UPDATE saas_installations SET multi_seller_enabled = $2, revision = $3, updated_at = NOW() \
          WHERE id = $1 AND revision = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Bool, _>(decision.enabled)
    .bind::<diesel::sql_types::BigInt, _>(decision.revision)
    .bind::<diesel::sql_types::BigInt, _>(expected_revision)
    .execute(conn)
    .map_err(|e| db_refusal("feature switch update", e))?;
    Ok(decision)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnershipSummary {
    pub installation_id: Uuid,
    pub revision: i64,
    pub multi_seller_enabled: bool,
    pub providers: i64,
    pub active_providers: i64,
    pub customer_accounts: i64,
    pub active_accounts: i64,
    pub active_bindings: i64,
    pub active_links: i64,
    pub approved_mappings: i64,
    pub open_quarantine: i64,
    pub total_quarantine: i64,
}

/// Read-only redacted counts; contains no customer names, e-mails or IDs.
pub fn load_ownership_summary(
    conn: &mut PgConnection,
    installation_id: Uuid,
) -> Result<OwnershipSummary, CommercialRefusal> {
    #[derive(QueryableByName)]
    struct SummaryRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        revision: i64,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        multi_seller_enabled: bool,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        providers: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        active_providers: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        customer_accounts: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        active_accounts: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        active_bindings: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        active_links: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        approved_mappings: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        open_quarantine: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total_quarantine: i64,
    }
    let row = diesel::sql_query(
        "SELECT i.revision, i.multi_seller_enabled, \
           (SELECT COUNT(*) FROM saas_providers WHERE installation_id = $1) AS providers, \
           (SELECT COUNT(*) FROM saas_providers WHERE installation_id = $1 AND status = 'active') AS active_providers, \
           (SELECT COUNT(*) FROM saas_customer_accounts WHERE installation_id = $1) AS customer_accounts, \
           (SELECT COUNT(*) FROM saas_customer_accounts WHERE installation_id = $1 AND status = 'active') AS active_accounts, \
           (SELECT COUNT(*) FROM saas_customer_service_bindings WHERE installation_id = $1 AND status = 'active') AS active_bindings, \
           (SELECT COUNT(*) FROM saas_commercial_record_links WHERE installation_id = $1 AND status = 'active') AS active_links, \
           (SELECT COUNT(*) FROM saas_legacy_owner_mappings WHERE installation_id = $1 AND status IN ('approved', 'applied')) AS approved_mappings, \
           (SELECT COUNT(*) FROM saas_reconciliation_quarantine WHERE installation_id = $1 AND status = 'open') AS open_quarantine, \
           (SELECT COUNT(*) FROM saas_reconciliation_quarantine WHERE installation_id = $1) AS total_quarantine \
          FROM saas_installations i WHERE i.id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .get_result::<SummaryRow>(conn)
    .optional()
    .map_err(|e| db_refusal("ownership summary", e))?
    .ok_or_else(|| {
        CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "The installation does not exist.",
        )
    })?;
    Ok(OwnershipSummary {
        installation_id,
        revision: row.revision,
        multi_seller_enabled: row.multi_seller_enabled,
        providers: row.providers,
        active_providers: row.active_providers,
        customer_accounts: row.customer_accounts,
        active_accounts: row.active_accounts,
        active_bindings: row.active_bindings,
        active_links: row.active_links,
        approved_mappings: row.approved_mappings,
        open_quarantine: row.open_quarantine,
        total_quarantine: row.total_quarantine,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewQueueItem {
    pub id: Uuid,
    pub source_table: String,
    pub source_id: Uuid,
    pub reason: String,
    pub status: String,
}

/// Permission-checked review queue; the API requires platform administration
/// before calling this loader.
pub fn load_review_queue(
    conn: &mut PgConnection,
    installation_id: Uuid,
    limit: i64,
) -> Result<Vec<ReviewQueueItem>, CommercialRefusal> {
    #[derive(QueryableByName)]
    struct QueueRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        source_table: String,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        source_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        reason: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let rows = diesel::sql_query(
        "SELECT id, source_table, source_id, reason, status \
           FROM saas_reconciliation_quarantine \
          WHERE installation_id = $1 ORDER BY (status = 'open') DESC, created_at ASC LIMIT $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::BigInt, _>(limit.clamp(1, 200))
    .load::<QueueRow>(conn)
    .map_err(|e| db_refusal("review queue", e))?;
    Ok(rows
        .into_iter()
        .map(|r| ReviewQueueItem {
            id: r.id,
            source_table: r.source_table,
            source_id: r.source_id,
            reason: r.reason,
            status: r.status,
        })
        .collect())
}

pub fn resolve_review_item(
    conn: &mut PgConnection,
    installation_id: Uuid,
    quarantine_id: Uuid,
    status: &str,
    reason: &str,
) -> Result<(), CommercialRefusal> {
    if !matches!(status, "resolved" | "ignored") {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Review status must be resolved or ignored.",
        ));
    }
    if reason.trim().chars().count() < 4 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "A review reason is required.",
        ));
    }
    let details = serde_json::json!({
        "review_reason": reason.trim(),
        "reviewed_by": "platform_admin",
    });
    let changed = diesel::sql_query(
        "UPDATE saas_reconciliation_quarantine SET status = $3, details = details || $4::jsonb \
          WHERE id = $1 AND installation_id = $2 AND status = 'open'",
    )
    .bind::<diesel::sql_types::Uuid, _>(quarantine_id)
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Jsonb, _>(&details)
    .execute(conn)
    .map_err(|e| db_refusal("review update", e))?;
    if changed == 0 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No open quarantine item matched.",
        ));
    }
    Ok(())
}

/// Explicit superadmin-approved legacy owner mapping.
pub fn upsert_legacy_owner_mapping(
    conn: &mut PgConnection,
    mapping: &LegacyOwnerMapping,
) -> Result<(), CommercialRefusal> {
    if mapping.approved_by.is_nil() || mapping.reason.trim().chars().count() < 4 {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::LegacyOwnerUnapproved,
            "Legacy owner mappings require an explicit superadmin approval and reason.",
        ));
    }
    diesel::sql_query(
        "INSERT INTO saas_legacy_owner_mappings \
         (id, installation_id, source_table, source_id, approved_provider_id, \
          approved_customer_account_id, approved_by, reason, confidence, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'approved', NOW(), NOW()) \
         ON CONFLICT (installation_id, source_table, source_id) DO UPDATE SET \
           approved_provider_id = EXCLUDED.approved_provider_id, \
           approved_customer_account_id = EXCLUDED.approved_customer_account_id, \
           approved_by = EXCLUDED.approved_by, reason = EXCLUDED.reason, \
           confidence = EXCLUDED.confidence, status = 'approved', updated_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(mapping.installation_id)
    .bind::<diesel::sql_types::Text, _>(&mapping.source_table)
    .bind::<diesel::sql_types::Uuid, _>(mapping.source_id)
    .bind::<diesel::sql_types::Uuid, _>(mapping.approved_provider_id)
    .bind::<diesel::sql_types::Uuid, _>(mapping.approved_customer_account_id)
    .bind::<diesel::sql_types::Uuid, _>(mapping.approved_by)
    .bind::<diesel::sql_types::Text, _>(&mapping.reason)
    .bind::<diesel::sql_types::Text, _>(mapping.confidence.as_str())
    .execute(conn)
    .map_err(|e| db_refusal("legacy owner mapping upsert", e))?;
    Ok(())
}

/// Redacts report details for read-only display: counts and currency totals
/// only, never raw source IDs or names.
#[must_use]
pub fn redacted_report(report: &ReconciliationReport) -> serde_json::Value {
    serde_json::json!({
        "installation_id": report.installation_id,
        "dry_run": report.dry_run,
        "counts": report.counts,
        "assigned_totals_by_currency": report.assigned_totals_by_currency,
        "quarantined_totals_by_currency": report.quarantined_totals_by_currency,
        "quarantined_reasons": report.quarantine.iter().map(|q| q.reason.as_str()).collect::<Vec<_>>(),
        "done": report.done,
        "has_more": report.next_cursor.is_some(),
    })
}

// Kept for API validation of a mapping confidence string.
#[must_use]
pub fn parse_confidence(raw: &str) -> Option<MappingConfidence> {
    MappingConfidence::parse(raw)
}

// Keep the quarantine reason type in the public module contract for callers.
#[must_use]
pub fn parse_quarantine_reason(raw: &str) -> Option<QuarantineReason> {
    match raw.trim() {
        "missing_branch" => Some(QuarantineReason::MissingBranch),
        "ambiguous_contact" => Some(QuarantineReason::AmbiguousContact),
        "ambiguous_seller" => Some(QuarantineReason::AmbiguousSeller),
        "orphan_branch" => Some(QuarantineReason::OrphanBranch),
        "conflicting_mapping" => Some(QuarantineReason::ConflictingMapping),
        "unapproved_mapping" => Some(QuarantineReason::UnapprovedMapping),
        "inactive_account" => Some(QuarantineReason::InactiveAccount),
        "ambiguous_mapping_confidence" => Some(QuarantineReason::AmbiguousMappingConfidence),
        _ => None,
    }
}

#[cfg(test)]
#[path = "saas_ownership_admin_tests.rs"]
mod saas_ownership_admin_tests;
