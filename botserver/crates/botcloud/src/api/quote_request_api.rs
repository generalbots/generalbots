use super::*;

#[derive(Debug, Deserialize)]
pub(crate) struct ListQuoteRequestsQuery {
    pub provider: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct QuoteTransitionBody {
    pub action: String,
    #[serde(default)]
    pub billing_quote_id: Option<Uuid>,
}

#[derive(diesel::QueryableByName)]
struct OrgBranchRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn org_branch_id(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
) -> Result<Uuid, (StatusCode, String)> {
    diesel::sql_query("SELECT id FROM branches WHERE org_id = $1 ORDER BY created_at ASC LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .get_result::<OrgBranchRow>(conn)
        .map(|row| row.id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Branch lookup: {e}")))
}

fn map_quote_error(err: crate::quote_request::QuoteRequestError) -> (StatusCode, String) {
    use crate::quote_request::QuoteRequestError;
    let status = match &err {
        QuoteRequestError::Validation(_)
        | QuoteRequestError::ConsentRequired
        | QuoteRequestError::Offer(_) => StatusCode::BAD_REQUEST,
        QuoteRequestError::InvalidTransition { .. } => StatusCode::CONFLICT,
        QuoteRequestError::NotFound => StatusCode::NOT_FOUND,
        QuoteRequestError::UnknownStatus(_) | QuoteRequestError::Db(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (status, err.to_string())
}

/// `POST /api/cloud/organizations/{org_id}/private-cloud/quote-requests`
pub(crate) async fn submit_quote_request(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(org_id): Path<Uuid>,
    Json(input): Json<crate::quote_request::SubmitQuoteRequest>,
) -> Result<(StatusCode, Json<crate::quote_request::QuoteRequest>), (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    let branch_id = org_branch_id(&mut conn, org_id)?;
    drop(conn);

    let catalog = botbilling::private_cloud::default_private_cloud_catalog();
    let row = crate::quote_request::submit_quote_request(
        service.pool(),
        org_id,
        branch_id,
        &input,
        &catalog,
    )
    .map_err(map_quote_error)?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// `GET /api/cloud/organizations/{org_id}/private-cloud/quote-requests`
pub(crate) async fn list_quote_requests(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(org_id): Path<Uuid>,
    Query(query): Query<ListQuoteRequestsQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    drop(conn);
    let rows = crate::quote_request::list_quote_requests(
        service.pool(),
        org_id,
        query.provider.as_deref(),
    )
    .map_err(map_quote_error)?;
    Ok(Json(serde_json::json!({ "quote_requests": rows })))
}

/// `GET /api/cloud/organizations/{org_id}/private-cloud/quote-requests/{request_id}`
pub(crate) async fn get_quote_request(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, request_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<crate::quote_request::QuoteRequest>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    drop(conn);
    crate::quote_request::get_quote_request(service.pool(), org_id, request_id)
        .map_err(map_quote_error)?
        .map(Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Quote request not found".to_string()))
}

/// `POST /api/cloud/organizations/{org_id}/private-cloud/quote-requests/{request_id}/transition`
pub(crate) async fn transition_quote_request(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((org_id, request_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<QuoteTransitionBody>,
) -> Result<Json<crate::quote_request::QuoteRequest>, (StatusCode, String)> {
    let action = crate::quote_request::QuoteRequestAction::parse(&body.action).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Unknown quote request action `{}`", body.action),
        )
    })?;
    if body.billing_quote_id.is_some()
        && action != crate::quote_request::QuoteRequestAction::MarkQuoted
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "billing_quote_id can only be attached when marking a quote request quoted"
                .to_string(),
        ));
    }
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    if let Some(quote_id) = body.billing_quote_id {
        let branch_id = org_branch_id(&mut conn, org_id)?;
        let owned: i64 = botbilling::schema::billing_quotes::table
            .filter(botbilling::schema::billing_quotes::id.eq(quote_id))
            .filter(botbilling::schema::billing_quotes::branch_id.eq(branch_id))
            .count()
            .get_result(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Quote lookup: {e}")))?;
        if owned == 0 {
            return Err((
                StatusCode::BAD_REQUEST,
                "Billing quote does not belong to this organization".to_string(),
            ));
        }
    }
    drop(conn);
    let row = crate::quote_request::transition_quote_request(
        service.pool(),
        org_id,
        request_id,
        action,
        body.billing_quote_id,
    )
    .map_err(map_quote_error)?;
    Ok(Json(row))
}

#[derive(diesel::QueryableByName)]
struct JsonTextRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    payload: String,
}

/// `GET /api/cloud/organizations/{org_id}/private-cloud/billing-quotes`
pub(crate) async fn list_delivery_billing_quotes(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    let branch_id = org_branch_id(&mut conn, org_id)?;
    let row = diesel::sql_query(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object( \
             'id', q.id, 'quote_number', q.quote_number, 'status', q.status, \
             'customer_name', q.customer_name, 'customer_email', q.customer_email, \
             'total', q.total, 'currency', q.currency, 'valid_until', q.valid_until, \
             'created_at', q.created_at) ORDER BY q.created_at DESC), '[]'::jsonb)::text AS payload \
         FROM (SELECT * FROM billing_quotes WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 50) q",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<JsonTextRow>(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Billing quotes: {e}")))?;
    let quotes = serde_json::from_str::<serde_json::Value>(&row.payload)
        .unwrap_or_else(|_| serde_json::json!([]));
    Ok(Json(serde_json::json!({ "billing_quotes": quotes })))
}

/// `GET /api/cloud/organizations/{org_id}/private-cloud/context`
///
/// Returns the explicit private-cloud catalog (which purchase/deployment modes
/// each offer enables) and the branch billing quotes that can be attached when
/// a request is marked quoted.
pub(crate) async fn delivery_context(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service
        .pool()
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    authorize_org_scope(&headers, &mut conn, org_id)?;
    let branch_id = org_branch_id(&mut conn, org_id)?;
    drop(conn);
    let catalog = botbilling::private_cloud::default_private_cloud_catalog();
    let quotes = crate::quote_request::list_quote_requests(service.pool(), org_id, None)
        .map_err(map_quote_error)?;
    let deployments = crate::private_cloud_deployment_store::list_deployments(service.pool(), org_id)
        .map_err(super::private_cloud_deployment_api::map_deployment_error)?;
    Ok(Json(serde_json::json!({
        "branch_id": branch_id,
        "offers": catalog.offers,
        "quote_requests": quotes,
        "deployments": deployments,
    })))
}
