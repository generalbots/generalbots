//! Persistence for trackable Private Cloud quote requests (#4236).
//!
//! Submitting only writes the quote-request row and links it to a workspace
//! XRM contact for provider follow-up; no processor session, charge, invoice,
//! subscription or server order is created here.

use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::json;
use uuid::Uuid;

use crate::quote_request::{
    apply_status_transition, build_quote_request, QuoteRequest, QuoteRequestAction,
    QuoteRequestError, SubmitQuoteRequest,
};
use crate::schema_ext::private_cloud_quote_requests::dsl as q;
use botbilling::private_cloud::PrivateCloudCatalog;

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

/// Creates or reuses the branch-scoped XRM contact that owns provider follow-up
/// for a quote request. The contact is linked to the inquiry reference without
/// storing any credential or exposing the customer's email to the catalog.
fn link_xrm_contact(
    conn: &mut diesel::PgConnection,
    row: &QuoteRequest,
) -> Result<Option<Uuid>, QuoteRequestError> {
    let bot_id = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND org_id = $2 \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(row.org_id)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| QuoteRequestError::Db(format!("Bot lookup for XRM link: {e}")))?
    .map(|row| row.id);
    let Some(bot_id) = bot_id else {
        return Ok(None);
    };
    if let Some(existing) = diesel::sql_query(
        "SELECT id FROM xrm_contacts WHERE org_id = $1 AND branch_id = $2 \
         AND lower(email) = lower($3) ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(row.org_id)
    .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
    .bind::<diesel::sql_types::Text, _>(&row.contact_email)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| QuoteRequestError::Db(format!("XRM contact lookup: {e}")))?
    {
        return Ok(Some(existing.id));
    }
    let contact_id = Uuid::new_v4();
    let parts: Vec<&str> = row.contact_name.splitn(2, ' ').collect();
    let first_name = parts.first().copied().unwrap_or("").trim().to_string();
    let last_name = parts
        .get(1)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let custom_fields = json!({
        "private_cloud_quote_reference": row.reference,
        "private_cloud_offer_id": row.offer_id,
        "private_cloud_deployment_mode": row.deployment_mode,
    });
    diesel::sql_query(
        "INSERT INTO xrm_contacts \
         (id, org_id, bot_id, branch_id, first_name, last_name, email, company, \
          tags, source, status, custom_fields, notes, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'{}','private_cloud_quote','active',$9,$10,NOW(),NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(contact_id)
    .bind::<diesel::sql_types::Uuid, _>(row.org_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(row.branch_id)
    .bind::<diesel::sql_types::Text, _>(&first_name)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(last_name)
    .bind::<diesel::sql_types::Text, _>(&row.contact_email)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(row.company.clone())
    .bind::<diesel::sql_types::Jsonb, _>(&custom_fields)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(format!(
        "Private Cloud quote request {}",
        row.reference
    )))
    .execute(conn)
    .map_err(|e| QuoteRequestError::Db(format!("Insert XRM contact for quote: {e}")))?;
    Ok(Some(contact_id))
}

/// Persists one scoped inquiry. Submitting with the same branch idempotency key
/// returns the existing request instead of creating a second one.
pub fn submit_quote_request(
    pool: &crate::DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    input: &SubmitQuoteRequest,
    catalog: &PrivateCloudCatalog,
) -> Result<QuoteRequest, QuoteRequestError> {
    let now = chrono::Utc::now();
    let mut row = build_quote_request(Uuid::new_v4(), org_id, branch_id, input, catalog, now)?;
    let mut conn = pool
        .get()
        .map_err(|e| QuoteRequestError::Db(format!("DB: {e}")))?;

    if let Some(key) = &row.idempotency_key {
        if let Some(existing) = q::private_cloud_quote_requests
            .filter(q::org_id.eq(org_id))
            .filter(q::branch_id.eq(branch_id))
            .filter(q::idempotency_key.eq(Some(key.clone())))
            .first::<QuoteRequest>(&mut conn)
            .optional()
            .map_err(|e| QuoteRequestError::Db(format!("Query error: {e}")))?
        {
            return Ok(existing);
        }
    }

    if let Err(err) = diesel::insert_into(q::private_cloud_quote_requests)
        .values(&row)
        .execute(&mut conn)
    {
        if let Some(key) = &row.idempotency_key {
            if let Ok(existing) = q::private_cloud_quote_requests
                .filter(q::org_id.eq(org_id))
                .filter(q::branch_id.eq(branch_id))
                .filter(q::idempotency_key.eq(Some(key.clone())))
                .first::<QuoteRequest>(&mut conn)
            {
                return Ok(existing);
            }
        }
        return Err(QuoteRequestError::Db(format!("Insert error: {err}")));
    }
    if let Some(contact_id) = link_xrm_contact(&mut conn, &row)? {
        diesel::update(
            q::private_cloud_quote_requests
                .filter(q::org_id.eq(org_id))
                .filter(q::id.eq(row.id)),
        )
        .set(q::xrm_contact_id.eq(Some(contact_id)))
        .execute(&mut conn)
        .map_err(|e| QuoteRequestError::Db(format!("Link quote XRM contact: {e}")))?;
        row.xrm_contact_id = Some(contact_id);
    }
    Ok(row)
}

pub fn list_quote_requests(
    pool: &crate::DbPool,
    org_id: Uuid,
    provider: Option<&str>,
) -> Result<Vec<QuoteRequest>, QuoteRequestError> {
    let mut conn = pool
        .get()
        .map_err(|e| QuoteRequestError::Db(format!("DB: {e}")))?;
    let mut query = q::private_cloud_quote_requests
        .filter(q::org_id.eq(org_id))
        .into_boxed();
    if let Some(provider) = provider.map(str::trim).filter(|value| !value.is_empty()) {
        query = query.filter(q::provider.eq(provider));
    }
    query
        .order(q::created_at.desc())
        .load::<QuoteRequest>(&mut conn)
        .map_err(|e| QuoteRequestError::Db(format!("Query error: {e}")))
}

pub fn get_quote_request(
    pool: &crate::DbPool,
    org_id: Uuid,
    id: Uuid,
) -> Result<Option<QuoteRequest>, QuoteRequestError> {
    let mut conn = pool
        .get()
        .map_err(|e| QuoteRequestError::Db(format!("DB: {e}")))?;
    q::private_cloud_quote_requests
        .filter(q::org_id.eq(org_id))
        .filter(q::id.eq(id))
        .first::<QuoteRequest>(&mut conn)
        .optional()
        .map_err(|e| QuoteRequestError::Db(format!("Query error: {e}")))
}

pub fn transition_quote_request(
    pool: &crate::DbPool,
    org_id: Uuid,
    id: Uuid,
    action: QuoteRequestAction,
    billing_quote_id: Option<Uuid>,
) -> Result<QuoteRequest, QuoteRequestError> {
    if billing_quote_id.is_some() && action != QuoteRequestAction::MarkQuoted {
        return Err(QuoteRequestError::Validation(
            "billing_quote_id can only be attached when marking a quote request quoted".to_string(),
        ));
    }
    let mut conn = pool
        .get()
        .map_err(|e| QuoteRequestError::Db(format!("DB: {e}")))?;
    let mut request = q::private_cloud_quote_requests
        .filter(q::org_id.eq(org_id))
        .filter(q::id.eq(id))
        .first::<QuoteRequest>(&mut conn)
        .optional()
        .map_err(|e| QuoteRequestError::Db(format!("Query error: {e}")))?
        .ok_or(QuoteRequestError::NotFound)?;
    let now = chrono::Utc::now();
    apply_status_transition(&mut request, action, now)?;
    if let Some(billing_quote_id) = billing_quote_id {
        request.billing_quote_id = Some(billing_quote_id);
    }
    if billing_quote_id.is_some() && request.xrm_contact_id.is_none() {
        if let Some(contact_id) = link_xrm_contact(&mut conn, &request)? {
            request.xrm_contact_id = Some(contact_id);
        }
    }
    diesel::update(
        q::private_cloud_quote_requests
            .filter(q::org_id.eq(org_id))
            .filter(q::id.eq(id)),
    )
    .set((
        q::status.eq(request.status.clone()),
        q::billing_quote_id.eq(request.billing_quote_id),
        q::xrm_contact_id.eq(request.xrm_contact_id),
        q::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| QuoteRequestError::Db(format!("Update error: {e}")))?;
    Ok(request)
}
