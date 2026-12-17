//! Scoped list/count/search/export/bulk/job/event queries for #4225.
//!
//! Every query authorizes the shared commercial context, enters a
//! transaction-local scope context (`gb.commercial.*`) and filters by the
//! installation, seller and customer account ids from that context.

use botbilling::commercial::{
    authorize_operation, CommercialContext, CommercialOperation, CommercialRefusal,
    CommercialRefusalCode,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::commercial_scope::{
    clear_pooled_scope_state, map_db_error, scoped_transaction,
};

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    record_id: Uuid,
}

fn linked_record_ids(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<Vec<Uuid>, CommercialRefusal> {
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this record query.",
        ));
    };
    let rows = diesel::sql_query(
        "SELECT record_id FROM saas_commercial_record_links \
          WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
            AND record_type = $4 AND status = 'active' \
          ORDER BY created_at ASC, record_id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
    .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
    .bind::<diesel::sql_types::Uuid, _>(account.id)
    .bind::<diesel::sql_types::Text, _>(record_type)
    .load::<IdRow>(conn)
    .map_err(|e| map_db_error("scoped record query failed", e))?;
    Ok(rows.into_iter().map(|r| r.record_id).collect())
}

/// Lists record ids only inside the resolved installation/seller/account scope.
pub fn list_scoped_record_ids(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<Vec<Uuid>, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::List)?;
    let type_owned = record_type.to_string();
    let result = scoped_transaction(conn, ctx, |tx| linked_record_ids(tx, ctx, &type_owned));
    let _ = clear_pooled_scope_state(conn);
    result
}

/// Counts records inside the same resolved scope for list/count badges.
pub fn count_scoped_records(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<i64, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Count)?;
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this count query.",
        ));
    };
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let type_owned = record_type.to_string();
    let result = scoped_transaction(conn, ctx, |tx| {
        diesel::sql_query(
            "SELECT COUNT(*) AS count FROM saas_commercial_record_links \
              WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
                AND record_type = $4 AND status = 'active'",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
        .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
        .bind::<diesel::sql_types::Uuid, _>(account.id)
        .bind::<diesel::sql_types::Text, _>(&type_owned)
        .get_result::<CountRow>(tx)
        .map(|r| r.count)
        .map_err(|e| map_db_error("scoped count query failed", e))
    });
    let _ = clear_pooled_scope_state(conn);
    result
}

/// Searches only inside the resolved scope; the caller cannot widen it with a
/// client-supplied account or branch id.
pub fn search_scoped_record_ids(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
    needle: &str,
) -> Result<Vec<Uuid>, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Search)?;
    let ids = list_scoped_record_ids_for_search(conn, ctx, record_type)?;
    let needle = needle.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Ok(ids);
    }
    Ok(ids
        .into_iter()
        .filter(|id| id.to_string().to_ascii_lowercase().contains(&needle))
        .collect())
}

fn list_scoped_record_ids_for_search(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<Vec<Uuid>, CommercialRefusal> {
    let type_owned = record_type.to_string();
    let result = scoped_transaction(conn, ctx, |tx| linked_record_ids(tx, ctx, &type_owned));
    let _ = clear_pooled_scope_state(conn);
    result
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopedRecordLink {
    pub record_id: Uuid,
    pub provider_id: Uuid,
    pub customer_account_id: Uuid,
    pub legal_issuer_org_id: Option<Uuid>,
    pub historic_owner_org_id: Option<Uuid>,
}

#[derive(QueryableByName)]
struct LinkRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    record_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    provider_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    customer_account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    legal_issuer_org_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    historic_owner_org_id: Option<Uuid>,
}

/// Exports only records linked to the resolved account, preserving the legal
/// issuer and historic owner on every row.
pub fn export_scoped_records(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
) -> Result<Vec<ScopedRecordLink>, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Export)?;
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this export.",
        ));
    };
    let type_owned = record_type.to_string();
    let result = scoped_transaction(conn, ctx, |tx| {
        let rows = diesel::sql_query(
            "SELECT record_id, provider_id, customer_account_id, \
                    legal_issuer_org_id, historic_owner_org_id \
               FROM saas_commercial_record_links \
              WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
                AND record_type = $4 AND status = 'active' \
              ORDER BY created_at ASC, record_id ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
        .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
        .bind::<diesel::sql_types::Uuid, _>(account.id)
        .bind::<diesel::sql_types::Text, _>(&type_owned)
        .load::<LinkRow>(tx)
        .map_err(|e| map_db_error("scoped export query failed", e))?;
        Ok(rows
            .into_iter()
            .map(|row| ScopedRecordLink {
                record_id: row.record_id,
                provider_id: row.provider_id,
                customer_account_id: row.customer_account_id,
                legal_issuer_org_id: row.legal_issuer_org_id,
                historic_owner_org_id: row.historic_owner_org_id,
            })
            .collect())
    });
    let _ = clear_pooled_scope_state(conn);
    result
}

/// Archives selected records only when they belong to the resolved scope.
pub fn bulk_archive_scoped_records(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
    requested_ids: &[Uuid],
) -> Result<usize, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Bulk)?;
    let allowed: Vec<Uuid> = list_scoped_record_ids_for_search(conn, ctx, record_type)?
        .into_iter()
        .filter(|id| requested_ids.contains(id))
        .collect();
    if allowed.is_empty() {
        return Ok(0);
    }
    let type_owned = record_type.to_string();
    let account_id = ctx
        .customer_account
        .as_ref()
        .map(|a| a.id)
        .ok_or_else(|| {
            CommercialRefusal::new(
                CommercialRefusalCode::UnresolvedRelationship,
                "No customer account resolves this bulk update.",
            )
        })?;
    let result = scoped_transaction(conn, ctx, |tx| {
        let mut changed = 0usize;
        for record_id in &allowed {
            changed += diesel::sql_query(
                "UPDATE saas_commercial_record_links SET status = 'archived', updated_at = NOW() \
                  WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
                    AND record_type = $4 AND record_id = $5 AND status = 'active'",
            )
            .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
            .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
            .bind::<diesel::sql_types::Uuid, _>(account_id)
            .bind::<diesel::sql_types::Text, _>(&type_owned)
            .bind::<diesel::sql_types::Uuid, _>(*record_id)
            .execute(tx)
            .map_err(|e| map_db_error("scoped bulk update failed", e))?;
        }
        Ok(changed)
    });
    let _ = clear_pooled_scope_state(conn);
    result
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopedJobEvent {
    pub installation_id: Uuid,
    pub seller_id: Uuid,
    pub customer_account_id: Uuid,
    pub record_type: String,
    pub record_id: Uuid,
    pub cache_key: String,
}

/// Background jobs and outbox events carry the exact resolved partition and
/// cannot process a record outside it.
pub fn authorize_scoped_job_or_event(
    ctx: &CommercialContext,
    operation: CommercialOperation,
    record_type: &str,
    record_id: Uuid,
) -> Result<ScopedJobEvent, CommercialRefusal> {
    if !matches!(
        operation,
        CommercialOperation::BackgroundJob | CommercialOperation::Event
    ) {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Only background job or event operations use this scope.",
        ));
    }
    authorize_operation(ctx, operation)?;
    if record_id.is_nil() {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "A concrete record id is required for a scoped job or event.",
        ));
    }
    let account = ctx.customer_account.as_ref().ok_or_else(|| {
        CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this job or event.",
        )
    })?;
    Ok(ScopedJobEvent {
        installation_id: ctx.installation_id,
        seller_id: ctx.seller.id,
        customer_account_id: account.id,
        record_type: record_type.to_string(),
        record_id,
        cache_key: ctx.cache_key("jobs", &format!("{record_type}:{record_id}")),
    })
}


/// Returns one linked record only when it belongs to the resolved account.
pub fn detail_scoped_record(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
    record_id: Uuid,
) -> Result<ScopedRecordLink, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Detail)?;
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this detail view.",
        ));
    };
    let type_owned = record_type.to_string();
    let result = scoped_transaction(conn, ctx, |tx| {
        let row = diesel::sql_query(
            "SELECT record_id, provider_id, customer_account_id, \
                    legal_issuer_org_id, historic_owner_org_id \
               FROM saas_commercial_record_links \
              WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
                AND record_type = $4 AND record_id = $5 AND status = 'active' LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
        .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
        .bind::<diesel::sql_types::Uuid, _>(account.id)
        .bind::<diesel::sql_types::Text, _>(&type_owned)
        .bind::<diesel::sql_types::Uuid, _>(record_id)
        .get_result::<LinkRow>(tx)
        .optional()
        .map_err(|e| map_db_error("scoped detail query failed", e))?;
        row.map(|r| ScopedRecordLink {
            record_id: r.record_id,
            provider_id: r.provider_id,
            customer_account_id: r.customer_account_id,
            legal_issuer_org_id: r.legal_issuer_org_id,
            historic_owner_org_id: r.historic_owner_org_id,
        })
        .ok_or_else(|| {
            CommercialRefusal::new(
                CommercialRefusalCode::UnresolvedRelationship,
                "The record is outside the resolved commercial scope.",
            )
        })
    });
    let _ = clear_pooled_scope_state(conn);
    result
}

/// Mutates one record link status only inside the resolved scope.
pub fn mutate_scoped_record(
    conn: &mut PgConnection,
    ctx: &CommercialContext,
    record_type: &str,
    record_id: Uuid,
    new_status: &str,
) -> Result<u64, CommercialRefusal> {
    authorize_operation(ctx, CommercialOperation::Mutate)?;
    if !matches!(new_status, "active" | "quarantined" | "archived") {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Unknown commercial record link status.",
        ));
    }
    let Some(account) = &ctx.customer_account else {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UnresolvedRelationship,
            "No customer account resolves this mutation.",
        ));
    };
    let type_owned = record_type.to_string();
    let status_owned = new_status.to_string();
    let result = scoped_transaction(conn, ctx, |tx| {
        diesel::sql_query(
            "UPDATE saas_commercial_record_links SET status = $6, updated_at = NOW() \
              WHERE installation_id = $1 AND provider_id = $2 AND customer_account_id = $3 \
                AND record_type = $4 AND record_id = $5",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.installation_id)
        .bind::<diesel::sql_types::Uuid, _>(ctx.seller.id)
        .bind::<diesel::sql_types::Uuid, _>(account.id)
        .bind::<diesel::sql_types::Text, _>(&type_owned)
        .bind::<diesel::sql_types::Uuid, _>(record_id)
        .bind::<diesel::sql_types::Text, _>(&status_owned)
        .execute(tx)
        .map(|count| count as u64)
        .map_err(|e| map_db_error("scoped mutation failed", e))
    });
    let _ = clear_pooled_scope_state(conn);
    result
}

/// Notification recipients are partitioned exactly like outbox events.
pub fn authorize_scoped_notification(
    ctx: &CommercialContext,
    record_type: &str,
    record_id: Uuid,
) -> Result<ScopedJobEvent, CommercialRefusal> {
    let mut event = authorize_scoped_job_or_event(ctx, CommercialOperation::Event, record_type, record_id)?;
    event.cache_key = ctx.cache_key("notifications", &format!("{record_type}:{record_id}"));
    Ok(event)
}

