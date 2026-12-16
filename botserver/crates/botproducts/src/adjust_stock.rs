use super::*;
use diesel::OptionalExtension;

/// Next stock quantity for an adjustment, shared by the locked transaction and
/// the offline regression checks. Unlimited stock (`-1`) stays a sentinel value.
pub(crate) fn next_stock_quantity(current: i32, movement_type: &str, quantity: i32) -> i32 {
    match movement_type {
        "in" | "purchase" | "return" | "adjustment_add" => current + quantity,
        "out" | "sale" | "adjustment_remove" | "damage" => current - quantity,
        "set" => quantity,
        _ => current + quantity,
    }
}

pub async fn adjust_stock(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<AdjustStockRequest>,
) -> Result<Json<Product>, ApiError> {
    let locale = locale_from_headers(&headers);
    // No default-branch fallback: stock is only adjusted by a caller whose
    // verified identity resolves to the branch that owns the product, and the
    // transaction filters on that branch, so a caller from branch A can never
    // move branch B's stock (issue #2128).
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let now = Utc::now();
    let AdjustStockRequest {
        quantity,
        movement_type,
        notes,
        reference_type,
        reference_id,
    } = req;
    let org_id = org_for_branch(&state.pool, branch_id);
    let bot_id = bot_for_branch(&state.pool, branch_id);

    // Lock the row, compute the new quantity and append the movement history in
    // one transaction. Concurrent adjustments serialize on the `FOR UPDATE`
    // lock instead of reading the same stock and overwriting each other, and a
    // failed movement insert rolls the stock change back too.
    let outcome = conn
        .transaction::<Option<Product>, diesel::result::Error, _>(|tx| {
            let existing: Option<Product> = products::table
                .filter(products::id.eq(id))
                .filter(products::branch_id.eq(branch_id))
                .for_update()
                .first(tx)
                .optional()?;
            let Some(product) = existing else {
                return Ok(None);
            };

            let new_quantity =
                next_stock_quantity(product.stock_quantity, &movement_type, quantity);
            let updated: Product = diesel::update(
                products::table.filter(products::id.eq(id).and(products::branch_id.eq(branch_id))),
            )
            .set((
                products::stock_quantity.eq(new_quantity),
                products::updated_at.eq(now),
            ))
            .get_result(tx)?;

            let movement = InventoryMovement {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                product_id: id,
                movement_type,
                quantity,
                reference_type,
                reference_id,
                notes,
                created_by: None,
                created_at: now,
                branch_id,
            };
            diesel::insert_into(inventory_movements::table)
                .values(&movement)
                .execute(tx)?;

            Ok(Some(updated))
        })
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    match outcome {
        Some(product) => Ok(Json(product)),
        None => Err(api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-product-not-found",
        )),
    }
}

pub async fn create_service(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(req): Json<CreateServiceRequest>,
) -> Result<Json<Service>, ApiError> {
    let locale = locale_from_headers(&headers);
    // Service writes follow the same rule as product writes: the branch comes
    // from the verified caller, never from the default-branch fallback
    // (issue #2128).
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let id = Uuid::new_v4();
    let now = Utc::now();
    let is_active = status_is_active(req.is_active, req.status.as_deref(), true);
    let currency = normalize_currency(req.currency.as_deref(), "USD")
        .map_err(|_| api_error(&locale, StatusCode::BAD_REQUEST, "error-invalid-value"))?;
    let service_type = req.service_type.unwrap_or_else(|| "hourly".to_string());
    let hourly_rate = req
        .hourly_rate
        .or_else(|| if service_type == "hourly" { req.price } else { None })
        .map(bd);
    let fixed_price = req
        .fixed_price
        .or_else(|| if service_type == "hourly" { None } else { req.price })
        .map(bd);
    let mut attributes = serde_json::Map::new();
    if let Some(unit) = req.unit.filter(|value| !value.trim().is_empty()) {
        attributes.insert("unit".to_string(), serde_json::json!(unit));
    }

    let service = Service {
        id,
        // `services.org_id`/`bot_id` are NOT NULL since `6.0.10-01-products`;
        // the branch they belong to owns both.
        org_id: org_for_branch(&state.pool, branch_id),
        bot_id: bot_for_branch(&state.pool, branch_id),
        branch_id,
        name: req.name,
        description: req.description,
        category: req.category,
        service_type,
        hourly_rate,
        fixed_price,
        currency,
        duration_minutes: req.duration_minutes,
        is_active,
        attributes: serde_json::Value::Object(attributes),
        created_at: now,
        updated_at: now,
        tax_rate: bd(0.0),
    };

    diesel::insert_into(services::table)
        .values(&service)
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(service))
}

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
        if !service_type.is_empty() && service_type != "all" {
            q = q.filter(services::service_type.eq(service_type));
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
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let service: Service = services::table
        .filter(services::id.eq(id))
        .first(&mut conn)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-service-not-found"))?;

    Ok(Json(service))
}

pub async fn update_service(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateServiceRequest>,
) -> Result<Json<Service>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let mut service: Service = services::table
        .filter(services::id.eq(id))
        .filter(services::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-service-not-found"))?;

    let UpdateServiceRequest {
        name,
        description,
        category,
        service_type,
        hourly_rate,
        fixed_price,
        price,
        currency,
        duration_minutes,
        unit,
        is_active,
        status,
    } = req;

    if let Some(name) = name {
        service.name = name;
    }
    if let Some(description) = description {
        service.description = Some(description);
    }
    if let Some(category) = category {
        service.category = Some(category);
    }

    let target_type = service_type.clone().unwrap_or_else(|| service.service_type.clone());
    let hourly_given = hourly_rate.is_some() || (price.is_some() && target_type == "hourly");
    let fixed_given = fixed_price.is_some() || (price.is_some() && target_type != "hourly");
    if let Some(rate) = hourly_rate {
        service.hourly_rate = Some(bd(rate));
    }
    if let Some(rate) = fixed_price {
        service.fixed_price = Some(bd(rate));
    }
    if let Some(rate) = price {
        if target_type == "hourly" {
            service.hourly_rate = Some(bd(rate));
        } else {
            service.fixed_price = Some(bd(rate));
        }
    }
    if let Some(kind) = service_type {
        if kind == "hourly" {
            if hourly_given {
                service.fixed_price = None;
            } else if service.hourly_rate.is_none() && service.fixed_price.is_some() {
                service.hourly_rate = service.fixed_price.take();
            }
        } else if fixed_given {
            service.hourly_rate = None;
        } else if service.fixed_price.is_none() && service.hourly_rate.is_some() {
            service.fixed_price = service.hourly_rate.take();
        }
        service.service_type = kind;
    }

    if let Some(raw) = currency {
        let normalized = normalize_currency(Some(&raw), "USD")
            .map_err(|_| api_error(&locale, StatusCode::BAD_REQUEST, "error-invalid-value"))?;
        service.currency = normalized;
    }
    if let Some(minutes) = duration_minutes {
        service.duration_minutes = Some(minutes);
    }
    if let Some(unit) = unit {
        let mut attributes = service.attributes.clone();
        if !attributes.is_object() {
            attributes = serde_json::json!({});
        }
        if let Some(map) = attributes.as_object_mut() {
            if unit.trim().is_empty() {
                map.remove("unit");
            } else {
                map.insert("unit".to_string(), serde_json::json!(unit));
            }
        }
        service.attributes = attributes;
    }
    if is_active.is_some() || status.is_some() {
        service.is_active = status_is_active(is_active, status.as_deref(), service.is_active);
    }
    service.updated_at = Utc::now();

    diesel::update(
        services::table
            .filter(services::id.eq(id))
            .filter(services::branch_id.eq(branch_id)),
    )
    .set(&service)
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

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

pub async fn list_categories(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<ProductCategory>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = crate::scope::branch_from_jwt_pool(&headers, &state.pool)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let cats: Vec<ProductCategory> = product_categories::table
        .filter(product_categories::branch_id.eq(branch_id))
        .filter(product_categories::is_active.eq(true))
        .order(product_categories::sort_order.asc())
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(cats))
}

pub async fn create_category(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(req): Json<CreateCategoryRequest>,
) -> Result<Json<ProductCategory>, ApiError> {
    let locale = locale_from_headers(&headers);
    // Category writes are tenant-scoped by the verified caller (issue #2128).
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let id = Uuid::new_v4();
    let now = Utc::now();

    let max_order: Option<i32> = product_categories::table
        .filter(product_categories::branch_id.eq(branch_id))
        .select(diesel::dsl::max(product_categories::sort_order))
        .first(&mut conn)
        .unwrap_or(None);

    let category = ProductCategory {
        id,
        // Nullable by design: `6.5.15.1`/`6.5.98` drop NOT NULL on both so the
        // catalog seed can insert categories without a resolved bot context.
        org_id: None,
        bot_id: None,
        branch_id,
        name: req.name,
        description: req.description,
        parent_id: req.parent_id,
        image_url: req.image_url,
        sort_order: max_order.unwrap_or(0) + 1,
        is_active: true,
        created_at: now,
        display_order: None,
        updated_at: now,
    };

    diesel::insert_into(product_categories::table)
        .values(&category)
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(category))
}
