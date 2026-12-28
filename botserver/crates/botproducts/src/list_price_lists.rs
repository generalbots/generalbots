use super::*;

pub async fn list_price_lists(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<PriceList>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let branch_id = crate::scope::branch_from_jwt_pool(&headers, &state.pool)
        .unwrap_or_else(|| get_bot_context(&state.pool, &state.get_default_bot));

    let mut q = price_lists::table
        .filter(price_lists::branch_id.eq(branch_id))
        .filter(price_lists::is_active.eq(true))
        .into_boxed();
    if let Some(currency) = query.currency {
        let normalized = currency.trim().to_ascii_uppercase();
        if !normalized.is_empty() && normalized != "ALL" {
            q = q.filter(price_lists::currency.eq(normalized));
        }
    }

    let lists: Vec<PriceList> = q
        .order(price_lists::name.asc())
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(lists))
}

pub async fn list_price_list_items(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(price_list_id): Path<Uuid>,
) -> Result<Json<Vec<PriceListItem>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let owned = price_lists::table
        .filter(price_lists::id.eq(price_list_id))
        .filter(price_lists::branch_id.eq(branch_id))
        .first::<PriceList>(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if owned.is_none() {
        return Err(api_error(&locale, StatusCode::NOT_FOUND, "error-not-found"));
    }
    let items: Vec<PriceListItem> = price_list_items::table
        .filter(price_list_items::price_list_id.eq(price_list_id))
        .order(price_list_items::created_at.asc())
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(items))
}

pub async fn create_price_list_item(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(price_list_id): Path<Uuid>,
    Json(req): Json<CreatePriceListItemRequest>,
) -> Result<Json<PriceListItem>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let item_kind_count = (req.product_id.is_some() as usize) + (req.service_id.is_some() as usize);
    if item_kind_count != 1 || !req.price.is_finite() || req.price < 0.0 || req.min_quantity < 1 {
        return Err(api_error(&locale, StatusCode::BAD_REQUEST, "error-invalid-value"));
    }
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    price_lists::table
        .filter(price_lists::id.eq(price_list_id))
        .filter(price_lists::branch_id.eq(branch_id))
        .select(price_lists::id)
        .first::<Uuid>(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-price-list-not-found"))?;

    if let Some(product_id) = req.product_id {
        products::table
            .filter(products::id.eq(product_id))
            .filter(products::branch_id.eq(branch_id))
            .select(products::id)
            .first::<Uuid>(&mut conn)
            .optional()
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-product-not-found"))?;
    }
    if let Some(service_id) = req.service_id {
        services::table
            .filter(services::id.eq(service_id))
            .filter(services::branch_id.eq(branch_id))
            .select(services::id)
            .first::<Uuid>(&mut conn)
            .optional()
            .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
            .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-service-not-found"))?;
    }
    let item = PriceListItem {
        id: Uuid::new_v4(),
        price_list_id,
        product_id: req.product_id,
        service_id: req.service_id,
        price: bd(req.price),
        min_quantity: req.min_quantity,
        created_at: Utc::now(),
    };
    diesel::insert_into(price_list_items::table)
        .values(&item)
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(item))
}

pub(crate) fn parse_price_list_validity(
    valid_from: Option<&str>,
    valid_until: Option<&str>,
) -> Result<(Option<NaiveDate>, Option<NaiveDate>), ()> {
    fn parse_date(value: Option<&str>) -> Result<Option<NaiveDate>, ()> {
        match value.map(str::trim).filter(|text| !text.is_empty()) {
            None => Ok(None),
            Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .map(Some)
                .map_err(|_| ()),
        }
    }
    let from = parse_date(valid_from)?;
    let until = parse_date(valid_until)?;
    if let (Some(from_date), Some(until_date)) = (from, until) {
        if until_date < from_date {
            return Err(());
        }
    }
    Ok((from, until))
}

pub(crate) fn parse_discount_percent(value: Option<f64>) -> Result<f64, ()> {
    let percent = value.unwrap_or(0.0);
    if percent.is_finite() && (0.0..=100.0).contains(&percent) {
        Ok(percent)
    } else {
        Err(())
    }
}

pub async fn create_price_list(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Json(req): Json<CreatePriceListRequest>,
) -> Result<Json<PriceList>, ApiError> {
    let locale = locale_from_headers(&headers);
    // Price-list writes are tenant-scoped by the verified caller (issue #2128).
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let id = Uuid::new_v4();
    let now = Utc::now();
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-price-list-name-required",
            "name",
        ));
    }
    let currency = normalize_currency(req.currency.as_deref(), "USD")
        .map_err(|_| api_error(&locale, StatusCode::BAD_REQUEST, "error-invalid-value"))?;
    let (valid_from, valid_until) =
        parse_price_list_validity(req.valid_from.as_deref(), req.valid_until.as_deref())
            .map_err(|_| api_error(&locale, StatusCode::BAD_REQUEST, "error-invalid-value"))?;
    let discount_percent = parse_discount_percent(req.discount_percent)
        .map_err(|_| api_error(&locale, StatusCode::BAD_REQUEST, "error-invalid-value"))?;
    let is_default = req.is_default.unwrap_or(false);
    let is_active = req.is_active.unwrap_or(true);
    let description = req
        .description
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let customer_group = req
        .customer_group
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    let price_list = PriceList {
    id,
    // `price_lists.org_id`/`bot_id` are NOT NULL since `6.0.10-01-products`;
    // the branch they belong to owns both.
    org_id: org_for_branch(&state.pool, branch_id),
    bot_id: bot_for_branch(&state.pool, branch_id),
    branch_id,
    name,
    currency,
    is_active,
    valid_from,
    valid_until,
    created_at: now,
    updated_at: now,
    description,
    is_default,
    customer_group,
    discount_percent: bd(discount_percent),
};

    if is_default {
        diesel::update(
            price_lists::table
                .filter(price_lists::branch_id.eq(branch_id))
                .filter(price_lists::currency.eq(&price_list.currency)),
        )
        .set(price_lists::is_default.eq(false))
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    }

    diesel::insert_into(price_lists::table)
        .values(&price_list)
        .execute(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(price_list))
}
pub async fn list_inventory_movements(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(product_id): Path<Uuid>,
) -> Result<Json<Vec<InventoryMovement>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let movements: Vec<InventoryMovement> = inventory_movements::table
        .filter(inventory_movements::product_id.eq(product_id))
        .filter(inventory_movements::branch_id.eq(branch_id))
        .order(inventory_movements::created_at.desc())
        .limit(100)
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(movements))
}
pub async fn get_product_stats(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> Result<Json<ProductStats>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let total_products: i64 = products::table
        .filter(products::branch_id.eq(branch_id))
        
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let active_products: i64 = products::table
        .filter(products::branch_id.eq(branch_id))
        
        .filter(products::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let total_services: i64 = services::table
        .filter(services::branch_id.eq(branch_id))
        
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let active_services: i64 = services::table
        .filter(services::branch_id.eq(branch_id))
        
        .filter(services::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let low_stock_count: i64 = products::table
        .filter(products::branch_id.eq(branch_id))
        .filter(products::is_active.eq(true))
        .filter(low_stock())
        .count()
        .get_result(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let categories_count: i64 = product_categories::table
        .filter(product_categories::branch_id.eq(branch_id))
        
        .filter(product_categories::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let price_lists_count: i64 = price_lists::table
        .filter(price_lists::branch_id.eq(branch_id))
        
        .filter(price_lists::is_active.eq(true))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let finite_lines: Vec<(BigDecimal, i32)> = products::table
        .filter(products::branch_id.eq(branch_id))
        .filter(products::is_active.eq(true))
        .filter(finite_stock())
        .select((products::price, products::stock_quantity))
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let stock_total = finite_lines
        .into_iter()
        .fold(BigDecimal::from(0), |total, (price, quantity)| {
            total + price * BigDecimal::from(quantity)
        });
    let total_stock_value = bd_to_f64(&stock_total);

    let stats = ProductStats {
        total_products,
        active_products,
        total_services,
        active_services,
        low_stock_count,
        total_stock_value,
        categories_count,
        price_lists_count,
    };

    Ok(Json(stats))
}
pub async fn list_low_stock(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<Product>>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let prods: Vec<Product> = products::table
        .filter(products::branch_id.eq(branch_id))
        .filter(products::is_active.eq(true))
        .filter(low_stock())
        .order(products::stock_quantity.asc())
        .load(&mut conn)
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(prods))
}
/// Authenticated products API (`/api/products/*`).
///
/// Every route here requires a verified caller: the auth allowlist no longer
/// contains an `/api/products/items` entry, because the legacy prefix match also
/// covered `POST/PUT/DELETE` (issue #2128). The public storefront catalogue is
/// served by the exact-path, GET-only `/api/catalog/products` route in
/// `botserver/src/main_module/routes/catalog.rs`.
pub fn configure_products_api_routes() -> Router<Arc<ProductsState>> {
    Router::new()
        .route("/api/products/items", get(list_products).post(create_product))
        .route("/api/products/items/:id", get(get_product).put(update_product).delete(delete_product))
        .route("/api/products/items/:id/stock", put(adjust_stock))
        .route("/api/products/items/:id/movements", get(list_inventory_movements))
        .route("/api/products/services", get(list_services).post(create_service))
        .route("/api/products/services/:id", get(get_service).put(update_service).delete(delete_service))
        .route("/api/products/services/:id/tax", post(service_tax::calculate_service_tax))
        .route("/api/products/categories", get(list_categories).post(create_category))
        .route(
            "/api/products/categories/:id",
            put(update_category).delete(delete_category),
        )
        .route("/api/products/price-lists", get(list_price_lists).post(create_price_list))
        .route(
            "/api/products/price-lists/:price_list_id",
            put(update_price_list).delete(delete_price_list),
        )
        .route(
            "/api/products/price-lists/:price_list_id/items",
            get(list_price_list_items).post(create_price_list_item),
        )
        .route("/api/products/cloud-offers", get(list_cloud_offers).post(save_cloud_offer_draft))
        .route("/api/products/cloud-offers/:offer_id", get(get_cloud_offer_draft))
        .route("/api/products/cloud-offers/preview", post(preview_cloud_offer))
        .route("/api/products/cloud-offers/publish", post(publish_cloud_offer))
        .route("/api/products/cloud-offers/retire", post(retire_cloud_offer))
        .route("/api/products/cloud-offers/:offer_id/revisions/:revision", get(get_cloud_offer_revision))
        .route("/api/products/stats", get(get_product_stats))
        .route("/api/products/low-stock", get(list_low_stock))
}
