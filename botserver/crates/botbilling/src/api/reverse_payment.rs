use super::*;

pub async fn reverse_payment(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ReversePaymentRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|e| {
        tracing::error!("billing payment reversal pool error: {e}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "The payment could not be processed".to_string(),
        )
    })?;
    let context = crate::payment_posting::resolve_posting_context(
        &headers,
        &mut conn,
        &state.pool,
        &state.get_default_bot,
    )
    .map_err(|error| error.into_http())?;
    let outcome = crate::payment_posting::reverse_payment(&mut conn, &context, id, &req)
        .map_err(|error| error.into_http())?;
    Ok(Json(outcome))
}
