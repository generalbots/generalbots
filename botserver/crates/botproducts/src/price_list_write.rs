use super::*;
use crate::list_price_lists::{parse_discount_percent, parse_price_list_validity};
use diesel::OptionalExtension;

fn normalize_optional_text(value: Option<Option<String>>) -> Option<Option<String>> {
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

pub async fn update_price_list(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdatePriceListRequest>,
) -> Result<Json<PriceList>, ApiError> {
    let locale = locale_from_headers(&headers);
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;
    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let current: PriceList = price_lists::table
        .filter(price_lists::id.eq(id))
        .filter(price_lists::branch_id.eq(branch_id))
        .first(&mut conn)
        .optional()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        .ok_or_else(|| api_error(&locale, StatusCode::NOT_FOUND, "error-price-list-not-found"))?;

    let name = match req.name {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(api_error_field(
                    &locale,
                    StatusCode::BAD_REQUEST,
                    "error-price-list-name-required",
                    "name",
                ));
            }
            trimmed.to_string()
        }
        None => current.name,
    };

    let currency = match req.currency.as_deref() {
        Some(raw) => normalize_currency(Some(raw), "USD").map_err(|_| {
            api_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-invalid-value",
                "currency",
            )
        })?,
        None => current.currency,
    };

    let valid_from_input = match req.valid_from {
        Some(value) => value,
        None => current.valid_from.map(|date| date.to_string()),
    };
    let valid_until_input = match req.valid_until {
        Some(value) => value,
        None => current.valid_until.map(|date| date.to_string()),
    };
    let (valid_from, valid_until) =
        parse_price_list_validity(valid_from_input.as_deref(), valid_until_input.as_deref())
            .map_err(|_| {
                api_error_field(
                    &locale,
                    StatusCode::BAD_REQUEST,
                    "error-invalid-value",
                    "valid_until",
                )
            })?;

    let discount_percent = match req.discount_percent {
        Some(value) => parse_discount_percent(Some(value)).map_err(|_| {
            api_error_field(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-invalid-value",
                "discount_percent",
            )
        })?,
        None => bd_to_f64(&current.discount_percent),
    };

    let description = match normalize_optional_text(req.description) {
        Some(value) => value,
        None => current.description,
    };
    let customer_group = match normalize_optional_text(req.customer_group) {
        Some(value) => value,
        None => current.customer_group,
    };
    let is_default = req.is_default.unwrap_or(current.is_default);
    let is_active = req.is_active.unwrap_or(current.is_active);
    let now = Utc::now();

    let updated = conn
        .transaction::<PriceList, diesel::result::Error, _>(|tx| {
            if is_default && !current.is_default {
                diesel::update(
                    price_lists::table
                        .filter(price_lists::branch_id.eq(branch_id))
                        .filter(price_lists::currency.eq(&currency))
                        .filter(price_lists::id.ne(id)),
                )
                .set(price_lists::is_default.eq(false))
                .execute(tx)?;
            }
            diesel::update(
                price_lists::table
                    .filter(price_lists::id.eq(id))
                    .filter(price_lists::branch_id.eq(branch_id)),
            )
            .set((
                price_lists::name.eq(name),
                price_lists::description.eq(description),
                price_lists::currency.eq(currency),
                price_lists::is_default.eq(is_default),
                price_lists::valid_from.eq(valid_from),
                price_lists::valid_until.eq(valid_until),
                price_lists::customer_group.eq(customer_group),
                price_lists::discount_percent.eq(bd(discount_percent)),
                price_lists::is_active.eq(is_active),
                price_lists::updated_at.eq(now),
            ))
            .get_result::<PriceList>(tx)
        })
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(updated))
}

pub async fn delete_price_list(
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
            diesel::delete(
                price_list_items::table.filter(price_list_items::price_list_id.eq(id)),
            )
            .execute(tx)?;
            diesel::delete(
                price_lists::table
                    .filter(price_lists::id.eq(id))
                    .filter(price_lists::branch_id.eq(branch_id)),
            )
            .execute(tx)
        })
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if deleted == 0 {
        return Err(api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-price-list-not-found",
        ));
    }

    Ok(StatusCode::NO_CONTENT)
}
