use super::*;

pub async fn create_product(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(req): Json<CreateProductRequest>,
) -> Result<Json<Product>, ApiError> {
    let locale = locale_from_headers(&headers);
    // Resolve the tenant branch before the pool: an anonymous or unverifiable
    // caller is rejected with `401` and never reaches the insert. There is no
    // default-branch fallback — a write may only land in the caller's own
    // catalogue (issue #2128).
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let id = Uuid::new_v4();
    let now = Utc::now();
    if let Some(status) = req.status.as_deref() {
        if parse_active_status(status).is_none() {
            return Err(api_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-product-invalid-status",
                "status",
            ));
        }
    }
    let is_active = status_is_active(req.is_active, req.status.as_deref(), true);
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-product-name-required",
            "name",
        ));
    }
    if !req.price.is_finite() || req.price < 0.0 {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-product-invalid-price",
            "price",
        ));
    }
    if let Some(cost) = req.cost {
        if !cost.is_finite() || cost < 0.0 {
            return Err(api_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-product-invalid-cost",
                "cost",
            ));
        }
    }
    let tax_rate = req.tax_rate.unwrap_or(0.0);
    if !tax_rate.is_finite() || tax_rate < 0.0 {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-product-invalid-tax-rate",
            "tax_rate",
        ));
    }
    let unit = req
        .unit
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("unit")
        .to_string();
    let stock_quantity = req.stock_quantity.unwrap_or(0);
    if stock_quantity < -1 {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-product-invalid-stock",
            "stock_quantity",
        ));
    }
    let low_stock_threshold = req.low_stock_threshold.unwrap_or(10);
    if low_stock_threshold < 0 {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-product-invalid-threshold",
            "low_stock_threshold",
        ));
    }
    let currency = normalize_currency(req.currency.as_deref(), "USD").map_err(|_| {
        api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-invalid-value",
            "currency",
        )
    })?;

    let product = Product {
        id,
        org_id: None,
        bot_id: None,
        sku: req.sku,
        name,
        description: req.description,
        category: req.category,
        product_type: req.product_type.unwrap_or_else(|| "physical".to_string()),
        price: bd(req.price),
        cost: req.cost.map(bd),
        currency,
        tax_rate: bd(tax_rate),
        unit,
        stock_quantity,
        low_stock_threshold,
        is_active,
        images: serde_json::json!(req.images.unwrap_or_else(Vec::new)),
        attributes: serde_json::json!({}),
        created_at: now,
        updated_at: now,
        branch_id,
        category_id: None,
        is_public: false,
    };

    diesel::insert_into(products::table)
        .values(&product)
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(product))
}
pub async fn list_products(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let has_token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("Bearer ") && v.len() > 7)
        .unwrap_or(false);

    // Anonymous storefront callers (no token) may only see the public global
    // catalog (branch nil, `is_public` rows); authenticated callers get their
    // own tenant branch. A token that resolves to no branch reads the same
    // global catalog: a suite session (opaque token, no SaaS `branch_id`
    // claim, no XRM contact row) used to get `401` here while
    // `/api/products/stats` answered `200` for the very same token, so the
    // Products app grid rendered "No products yet" against a seeded catalogue
    // (#2204). Reads stay scoped — never another tenant's branch — and writes
    // still fail closed in `create_product` (issue #2128).
    let explicit_commercial = query.provider_id.is_some()
        || query.customer_account_id.is_some()
        || query.customer_branch_id.is_some()
        || query.service_scope.is_some();
    let branch_id = if explicit_commercial {
        if !has_token {
            return Err(unauthorized(&locale));
        }
        let request = crate::commercial_scope::ProductScopeRequest {
            installation_id: query
                .installation_id
                .unwrap_or_else(botbilling::commercial::local_installation_id),
            provider_id: query.provider_id,
            customer_account_id: query.customer_account_id,
            customer_branch_id: query.customer_branch_id,
            service_scope: query.service_scope.as_deref(),
            operation: botbilling::commercial::CommercialOperation::List,
        };
        let ctx = crate::commercial_scope::resolve_product_context(&mut conn, &headers, &request)
            .map_err(|_| unauthorized(&locale))?;
        crate::commercial_scope::scoped_product_branch(&ctx)
            .map_err(|_| unauthorized(&locale))?
    } else if query.seller_catalog == Some(true) {
        verified_branch(&headers, &state.pool)
            .filter(|id| !id.is_nil())
            .ok_or_else(|| unauthorized(&locale))?
    } else if has_token {
        verified_branch(&headers, &state.pool).unwrap_or_else(Uuid::nil)
    } else {
        Uuid::nil()
    };
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = products::table
        .filter(products::branch_id.eq(branch_id))
        .into_boxed();

    if branch_id.is_nil() {
        q = q.filter(products::is_public.eq(true))
            .filter(products::is_active.eq(true));
    }

    if let Some(is_active) = query.is_active {
        q = q.filter(products::is_active.eq(is_active));
    }

    if let Some(category) = query.category {
        q = q.filter(products::category.eq(category));
    }

    if let Some(true) = query.low_stock {
        q = q.filter(low_stock());
    }

    if let Some(search) = query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            products::name
                .ilike(pattern.clone())
                .or(products::sku.ilike(pattern.clone()))
                .or(products::description.ilike(pattern)),
        );
    }

    let prods: Vec<Product> = q
        .order(products::name.asc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    // The seller picker uses a verified branch even for cookie sessions.
    // Supply its option values without exposing stock, costs or tenant IDs.
    if query.seller_catalog == Some(true) && !explicit_commercial {
        return Ok(Json(
            prods
                .iter()
                .map(|p| serde_json::json!({"id": p.id, "name": p.name, "sku": p.sku}))
                .collect(),
        ));
    }

    // Anonymous storefront callers get display fields only (issue #2128):
    // cost, stock and the internal scope ids never leave the server. The
    // authenticated products app keeps the full row.
    if !has_token {
        return Ok(Json(prods.iter().map(public_product).collect()));
    }

    Ok(Json(prods.iter().map(|product| serde_json::json!(product)).collect()))
}

/// Display-only projection of a catalogue row served to anonymous callers.
pub(crate) fn public_product(product: &Product) -> serde_json::Value {
    serde_json::json!({
        "sku": product.sku,
        "name": product.name,
        "description": product.description,
        "category": product.category,
        "product_type": product.product_type,
        "price": product.price,
        "currency": product.currency,
        "unit": product.unit,
        "images": product.images,
        "attributes": product.attributes,
        "is_active": product.is_active,
    })
}
pub async fn get_product(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<ProductWithVariants>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    // Object-level authorization (issue #734): a product may only be read by
    // a caller whose workspace branch owns it.
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;

    let product: Product = products::table
        .filter(products::id.eq(id))
        .filter(products::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-product-not-found"))?;

    let variants: Vec<ProductVariant> = product_variants::table
        .filter(product_variants::product_id.eq(id))
        .order(product_variants::name.asc())
        .load(&mut conn)
        .unwrap_or_else(|err| {
            log::warn!("failed to load product variants: {err}");
            Vec::new()
        });

    Ok(Json(ProductWithVariants { product, variants }))
}
pub async fn delete_product(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    // Object-level authorization: only the owning branch may delete a product.
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;

    let deleted = diesel::delete(
        products::table.filter(products::id.eq(id).and(products::branch_id.eq(branch_id))),
    )
    .execute(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if deleted == 0 {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-product-not-found"));
    }

    Ok(StatusCode::NO_CONTENT)
}
