use super::*;
use diesel::OptionalExtension;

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
        .order(product_categories::name.asc())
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
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-category-name-required",
            "name",
        ));
    }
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
        name,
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

fn normalize_category_text(value: Option<Option<String>>) -> Option<Option<String>> {
    value.map(|inner| {
        inner.and_then(|text| {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
    })
}

pub async fn update_category(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCategoryRequest>,
) -> Result<Json<ProductCategory>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let current: ProductCategory = product_categories::table
        .filter(product_categories::id.eq(id))
        .filter(product_categories::branch_id.eq(branch_id))
        .first(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-category-not-found"))?;

    let name = match req.name {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(api_error_field(
                    &locale,
                    StatusCode::BAD_REQUEST,
                    "error-category-name-required",
                    "name",
                ));
            }
            trimmed.to_string()
        }
        None => current.name,
    };
    let description = match normalize_category_text(req.description) {
        Some(value) => value,
        None => current.description,
    };
    let image_url = match normalize_category_text(req.image_url) {
        Some(value) => value,
        None => current.image_url,
    };
    let sort_order = req.sort_order.unwrap_or(current.sort_order);
    let is_active = req.is_active.unwrap_or(current.is_active);
    let now = Utc::now();

    let updated: ProductCategory = diesel::update(
        product_categories::table
            .filter(product_categories::id.eq(id))
            .filter(product_categories::branch_id.eq(branch_id)),
    )
    .set((
        product_categories::name.eq(name),
        product_categories::description.eq(description),
        product_categories::image_url.eq(image_url),
        product_categories::sort_order.eq(sort_order),
        product_categories::is_active.eq(is_active),
        product_categories::updated_at.eq(now),
    ))
    .get_result(&mut conn)
    .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(updated))
}

pub async fn delete_category(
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

    let deleted = conn
        .transaction::<usize, diesel::result::Error, _>(|tx| {
            let category_text = id.to_string();
            diesel::update(
                products::table
                    .filter(products::branch_id.eq(branch_id))
                    .filter(products::category_id.eq(Some(id))),
            )
            .set((
                products::category_id.eq(None::<Uuid>),
                products::updated_at.eq(Utc::now()),
            ))
            .execute(tx)?;
            diesel::update(
                products::table
                    .filter(products::branch_id.eq(branch_id))
                    .filter(products::category.eq(&category_text)),
            )
            .set((
                products::category.eq(None::<String>),
                products::updated_at.eq(Utc::now()),
            ))
            .execute(tx)?;
            diesel::update(
                services::table
                    .filter(services::branch_id.eq(branch_id))
                    .filter(services::category.eq(&category_text)),
            )
            .set((
                services::category.eq(None::<String>),
                services::updated_at.eq(Utc::now()),
            ))
            .execute(tx)?;
            diesel::delete(
                product_categories::table
                    .filter(product_categories::id.eq(id))
                    .filter(product_categories::branch_id.eq(branch_id)),
            )
            .execute(tx)
        })
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if deleted == 0 {
        return Err(api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-category-not-found",
        ));
    }

    Ok(StatusCode::NO_CONTENT)
}
