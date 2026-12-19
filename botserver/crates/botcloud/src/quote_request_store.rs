//! Persistence for trackable Private Cloud quote requests (#4236).
//!
//! Submitting only writes the quote-request row; no processor session, charge,
//! invoice, subscription or server order is created here.

use diesel::prelude::*;
use uuid::Uuid;

use crate::quote_request::{
    apply_status_transition, build_quote_request, QuoteRequest, QuoteRequestAction,
    QuoteRequestError, SubmitQuoteRequest,
};
use crate::schema_ext::private_cloud_quote_requests::dsl as q;
use botbilling::private_cloud::PrivateCloudCatalog;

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
    let row = build_quote_request(Uuid::new_v4(), org_id, branch_id, input, catalog, now)?;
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
    diesel::update(
        q::private_cloud_quote_requests
            .filter(q::org_id.eq(org_id))
            .filter(q::id.eq(id)),
    )
    .set((
        q::status.eq(request.status.clone()),
        q::billing_quote_id.eq(request.billing_quote_id),
        q::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| QuoteRequestError::Db(format!("Update error: {e}")))?;
    Ok(request)
}
