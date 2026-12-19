use super::*;

pub async fn list_services(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<Service>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = crate::scope::branch_from_jwt_pool(&headers, &state.pool)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = services::table
        .filter(services::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(is_active) = query.is_active {
        q = q.filter(services::is_active.eq(is_active));
    }

    if let Some(category) = query.category {
        q = q.filter(services::category.eq(category));
    }

    if let Some(service_type) = query.service_type {
        let normalized = service_type.trim().to_ascii_lowercase();
        if !normalized.is_empty() && normalized != "all" {
            q = q.filter(services::service_type.eq(normalized));
        }
    }

    if let Some(search) = query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            services::name
                .ilike(pattern.clone())
                .or(services::description.ilike(pattern)),
        );
    }

    let svcs: Vec<Service> = q
        .order(services::name.asc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(svcs))
}

pub async fn get_service(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Service>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let service: Service = services::table
        .filter(services::id.eq(id))
        .filter(services::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-service-not-found"))?;

    Ok(Json(service))
}

pub async fn delete_service(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let deleted = diesel::delete(
        services::table
            .filter(services::id.eq(id))
            .filter(services::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if deleted == 0 {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-service-not-found"));
    }

    Ok(StatusCode::NO_CONTENT)
}
