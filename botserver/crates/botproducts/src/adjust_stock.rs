use super::*;
use crate::service_rules::{
    create_attributes, default_unit, resolve_create_rates, resolve_service_type,
    resolve_update_rates, service_error_field, update_attributes, ServiceOptions,
};
use diesel::OptionalExtension;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StockMovementKind {
    Add,
    Subtract,
    Set,
}

fn stock_movement_kind(movement_type: &str) -> Option<StockMovementKind> {
    match movement_type {
        "in" | "purchase" | "return" | "adjustment_add" => Some(StockMovementKind::Add),
        "out" | "sale" | "adjustment_remove" | "damage" => Some(StockMovementKind::Subtract),
        "set" => Some(StockMovementKind::Set),
        _ => None,
    }
}

fn validate_adjustment_quantity(
    kind: StockMovementKind,
    quantity: i32,
) -> Result<(), &'static str> {
    match kind {
        StockMovementKind::Add | StockMovementKind::Subtract if quantity < 0 => {
            Err("error-product-invalid-quantity")
        }
        StockMovementKind::Set if quantity < -1 => Err("error-product-invalid-stock"),
        _ => Ok(()),
    }
}

/// Next stock quantity for an adjustment, shared by the locked transaction and
/// the offline regression checks. Unlimited stock (`-1`, any negative sentinel)
/// stays a sentinel value; finite stock never crosses into a negative count.
pub(crate) fn next_stock_quantity(
    current: i32,
    movement_type: &str,
    quantity: i32,
) -> Result<i32, &'static str> {
    let kind = stock_movement_kind(movement_type).ok_or("error-product-invalid-movement")?;
    validate_adjustment_quantity(kind, quantity)?;
    match kind {
        StockMovementKind::Add => {
            if current < 0 {
                Ok(current)
            } else {
                current
                    .checked_add(quantity)
                    .filter(|next| *next >= 0)
                    .ok_or("error-product-invalid-result")
            }
        }
        StockMovementKind::Subtract => {
            if current < 0 {
                Ok(current)
            } else {
                let next = current
                    .checked_sub(quantity)
                    .ok_or("error-product-invalid-result")?;
                if next < 0 {
                    Err("error-product-invalid-result")
                } else {
                    Ok(next)
                }
            }
        }
        StockMovementKind::Set => Ok(quantity),
    }
}

enum AdjustStockTxError {
    Diesel(diesel::result::Error),
    Invalid(&'static str),
}

impl From<diesel::result::Error> for AdjustStockTxError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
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
    let AdjustStockRequest {
        quantity,
        movement_type,
        notes,
        reference_type,
        reference_id,
    } = req;

    // Validate the operation and quantity before any read or write. Unknown
    // kinds are rejected instead of falling through as additions, and negative
    // deltas are rejected instead of reversing a movement's direction.
    let kind = stock_movement_kind(&movement_type).ok_or_else(|| {
        api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-product-invalid-movement",
            "movement_type",
        )
    })?;
    validate_adjustment_quantity(kind, quantity).map_err(|code| {
        api_error_field(&locale, StatusCode::BAD_REQUEST, code, "quantity")
    })?;

    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let now = Utc::now();

    // Lock the row, compute the new quantity and append the movement history in
    // one transaction. Concurrent adjustments serialize on the `FOR UPDATE`
    // lock instead of reading the same stock and overwriting each other, and a
    // failed movement insert rolls the stock change back too.
    let outcome = conn
        .transaction::<Option<Product>, AdjustStockTxError, _>(|tx| {
            let existing: Option<Product> = products::table
                .filter(products::id.eq(id))
                .filter(products::branch_id.eq(branch_id))
                .for_update()
                .first(tx)
                .optional()?;
            let Some(product) = existing else {
                return Ok(None);
            };

            let new_quantity = next_stock_quantity(product.stock_quantity, &movement_type, quantity)
                .map_err(AdjustStockTxError::Invalid)?;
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
                org_id: org_for_branch_conn(tx, branch_id),
                bot_id: bot_for_branch_conn(tx, branch_id),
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
        .map_err(|error| match error {
            AdjustStockTxError::Diesel(error) => {
                api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error)
            }
            AdjustStockTxError::Invalid(code) => {
                api_error_field(&locale, StatusCode::BAD_REQUEST, code, "quantity")
            }
        })?;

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

    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(service_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-service-name-required",
            "name",
        ));
    }
    let service_type = resolve_service_type(&locale, req.service_type.as_deref())?;
    let (hourly_rate, fixed_price) = resolve_create_rates(
        &locale,
        &service_type,
        req.hourly_rate,
        req.fixed_price,
        req.price,
    )?;
    if let Some(minutes) = req.duration_minutes {
        if minutes < 0 {
            return Err(service_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-service-invalid-value",
                "duration_minutes",
            ));
        }
    }
    let is_active = status_is_active(req.is_active, req.status.as_deref(), true);
    let currency = normalize_currency(req.currency.as_deref(), "USD").map_err(|_| {
        service_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-invalid-value",
            "currency",
        )
    })?;
    let options = ServiceOptions {
        unit: req.unit.as_deref(),
        billing_cycle: req.billing_cycle.as_deref(),
        trial_days: req.trial_days,
        min_hours: req.min_hours,
        max_hours: req.max_hours,
        taxable: req.taxable.as_deref(),
    };
    let attributes = create_attributes(&locale, &service_type, &options)?;

    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let id = Uuid::new_v4();
    let now = Utc::now();
    let service = Service {
        id,
        // `services.org_id`/`bot_id` are NOT NULL since `6.0.10-01-products`;
        // the branch they belong to owns both.
        org_id: org_for_branch(&state.pool, branch_id),
        bot_id: bot_for_branch(&state.pool, branch_id),
        branch_id,
        name,
        description: req.description,
        category: req.category,
        service_type,
        hourly_rate,
        fixed_price,
        currency,
        duration_minutes: req.duration_minutes,
        is_active,
        attributes,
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
        billing_cycle,
        trial_days,
        min_hours,
        max_hours,
        taxable,
    } = req;

    let (target_type, next_hourly, next_fixed) = resolve_update_rates(
        &locale,
        &service.service_type,
        service.hourly_rate.clone(),
        service.fixed_price.clone(),
        service_type.as_deref(),
        hourly_rate,
        fixed_price,
        price,
    )?;

    if let Some(name) = name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(service_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-service-name-required",
                "name",
            ));
        }
        service.name = trimmed.to_string();
    }
    if let Some(description) = description {
        service.description = Some(description);
    }
    if let Some(category) = category {
        service.category = Some(category);
    }

    if let Some(raw) = currency {
        let normalized = normalize_currency(Some(&raw), "USD").map_err(|_| {
            service_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-invalid-value",
                "currency",
            )
        })?;
        service.currency = normalized;
    }
    if let Some(minutes) = duration_minutes {
        if minutes < 0 {
            return Err(service_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-service-invalid-value",
                "duration_minutes",
            ));
        }
        service.duration_minutes = Some(minutes);
    }

    let default_unit_value = if unit.is_none() && target_type != service.service_type {
        Some(default_unit(&target_type).to_string())
    } else {
        None
    };
    let unit_option = unit.as_deref().or(default_unit_value.as_deref());
    let options = ServiceOptions {
        unit: unit_option,
        billing_cycle: billing_cycle.as_deref(),
        trial_days,
        min_hours,
        max_hours,
        taxable: taxable.as_deref(),
    };
    let has_attribute_input = unit_option.is_some()
        || options.billing_cycle.is_some()
        || options.trial_days.is_some()
        || options.min_hours.is_some()
        || options.max_hours.is_some()
        || options.taxable.is_some();
    if has_attribute_input {
        let attributes =
            update_attributes(&locale, &target_type, &service.attributes, &options)?;
        service.attributes = attributes;
    }

    service.service_type = target_type;
    service.hourly_rate = next_hourly;
    service.fixed_price = next_fixed;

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
