use super::*;
use diesel::OptionalExtension;
use serde::{Deserialize, Deserializer};

/// Partial product update. Omitted fields are preserved; nullable fields accept
/// an explicit `null`/blank value to clear, while numeric zero is a real value.
#[derive(Debug, Deserialize)]
pub struct UpdateProductRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "de_nullable_string")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "de_nullable_string")]
    pub sku: Option<Option<String>>,
    #[serde(default, deserialize_with = "de_nullable_string")]
    pub category: Option<Option<String>>,
    #[serde(default, deserialize_with = "de_present_value")]
    pub price: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "de_present_value")]
    pub cost: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "de_present_value")]
    pub tax_rate: Option<serde_json::Value>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default, deserialize_with = "de_present_value")]
    pub stock_quantity: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "de_present_value")]
    pub low_stock_threshold: Option<serde_json::Value>,
    #[serde(default)]
    pub is_active: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "de_nullable_string")]
    pub barcode: Option<Option<String>>,
}

/// Decodes a nullable field while preserving absent (`None`), explicit `null`
/// (`Some(None)`) and replacement (`Some(Some(value))`).
fn de_nullable_string<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(Some(value))
}

/// Keeps an explicit JSON `null` as `Some(Value::Null)` instead of letting
/// `Option<Value>` collapse it into an omitted field.
fn de_present_value<'de, D>(deserializer: D) -> Result<Option<serde_json::Value>, D::Error>
where
    D: Deserializer<'de>,
{
    serde_json::Value::deserialize(deserializer).map(Some)
}

#[derive(Debug)]
struct FieldError {
    field: &'static str,
    code: &'static str,
}

#[derive(Debug, Clone)]
struct ValidatedProductUpdate {
    name: Option<String>,
    sku: Option<Option<String>>,
    description: Option<Option<String>>,
    category: Option<Option<String>>,
    price: Option<BigDecimal>,
    cost: Option<Option<BigDecimal>>,
    tax_rate: Option<BigDecimal>,
    unit: Option<String>,
    stock_quantity: Option<i32>,
    low_stock_threshold: Option<i32>,
    is_active: Option<bool>,
    barcode: Option<Option<String>>,
}

/// Only the supported business fields are updated; unrelated metadata (org,
/// bot, currency, images, product type, scope ids and created_at) is left
/// untouched by the single scoped changeset.
#[derive(AsChangeset)]
#[diesel(table_name = products)]
struct ProductChangeset {
    name: String,
    sku: Option<String>,
    description: Option<String>,
    category: Option<String>,
    price: BigDecimal,
    cost: Option<BigDecimal>,
    tax_rate: BigDecimal,
    unit: String,
    stock_quantity: i32,
    low_stock_threshold: i32,
    is_active: bool,
    attributes: serde_json::Value,
    updated_at: DateTime<Utc>,
}

fn normalize_clearable(value: Option<Option<String>>) -> Option<Option<String>> {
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

fn parse_f64(value: &serde_json::Value) -> Option<f64> {
    match value {
        serde_json::Value::Number(number) => number.as_f64().filter(|v| v.is_finite()),
        serde_json::Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
            }
        }
        _ => None,
    }
}

fn parse_decimal(
    value: &serde_json::Value,
    field: &'static str,
    code: &'static str,
) -> Result<BigDecimal, FieldError> {
    let parsed = parse_f64(value).ok_or(FieldError { field, code })?;
    if parsed < 0.0 {
        return Err(FieldError { field, code });
    }
    BigDecimal::from_str(&parsed.to_string()).map_err(|_| FieldError { field, code })
}

fn parse_whole(
    value: &serde_json::Value,
    field: &'static str,
    code: &'static str,
) -> Result<i32, FieldError> {
    let parsed = match value {
        serde_json::Value::Number(number) => number
            .as_i64()
            .and_then(|v| i32::try_from(v).ok()),
        serde_json::Value::String(text) => text.trim().parse::<i32>().ok(),
        _ => None,
    };
    parsed.ok_or(FieldError { field, code })
}

fn is_blank(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => true,
        serde_json::Value::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

fn validate_update(req: UpdateProductRequest) -> Result<ValidatedProductUpdate, FieldError> {
    let name = match req.name {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(FieldError {
                    field: "name",
                    code: "error-product-name-required",
                });
            }
            Some(trimmed.to_string())
        }
        None => None,
    };

    let unit = match req.unit {
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(FieldError {
                    field: "unit",
                    code: "error-product-invalid-unit",
                });
            }
            Some(trimmed.to_string())
        }
        None => None,
    };

    let price = match req.price.as_ref() {
        Some(value) => Some(parse_decimal(
            value,
            "price",
            "error-product-invalid-price",
        )?),
        None => None,
    };

    let cost = match req.cost.as_ref() {
        Some(value) if is_blank(value) => Some(None),
        Some(value) => Some(Some(parse_decimal(
            value,
            "cost",
            "error-product-invalid-cost",
        )?)),
        None => None,
    };

    let tax_rate = match req.tax_rate.as_ref() {
        Some(value) => Some(parse_decimal(
            value,
            "tax_rate",
            "error-product-invalid-tax-rate",
        )?),
        None => None,
    };

    let stock_quantity = match req.stock_quantity.as_ref() {
        Some(value) => {
            let parsed = parse_whole(
                value,
                "stock_quantity",
                "error-product-invalid-stock",
            )?;
            if parsed < -1 {
                return Err(FieldError {
                    field: "stock_quantity",
                    code: "error-product-invalid-stock",
                });
            }
            Some(parsed)
        }
        None => None,
    };

    let low_stock_threshold = match req.low_stock_threshold.as_ref() {
        Some(value) => {
            let parsed = parse_whole(
                value,
                "low_stock_threshold",
                "error-product-invalid-threshold",
            )?;
            if parsed < 0 {
                return Err(FieldError {
                    field: "low_stock_threshold",
                    code: "error-product-invalid-threshold",
                });
            }
            Some(parsed)
        }
        None => None,
    };

    let is_active = if let Some(active) = req.is_active {
        Some(active)
    } else if let Some(status) = req.status.as_deref() {
        Some(parse_active_status(status).ok_or(FieldError {
            field: "status",
            code: "error-product-invalid-status",
        })?)
    } else {
        None
    };

    Ok(ValidatedProductUpdate {
        name,
        sku: normalize_clearable(req.sku),
        description: normalize_clearable(req.description),
        category: normalize_clearable(req.category),
        price,
        cost,
        tax_rate,
        unit,
        stock_quantity,
        low_stock_threshold,
        is_active,
        barcode: normalize_clearable(req.barcode),
    })
}

fn apply_barcode(
    current: &serde_json::Value,
    barcode: Option<Option<String>>,
) -> serde_json::Value {
    let Some(barcode) = barcode else {
        return current.clone();
    };
    let mut attributes = match current {
        serde_json::Value::Object(map) => serde_json::Value::Object(map.clone()),
        _ => serde_json::json!({}),
    };
    if let Some(map) = attributes.as_object_mut() {
        match barcode {
            Some(value) => {
                map.insert("barcode".to_string(), serde_json::json!(value));
            }
            None => {
                map.remove("barcode");
            }
        }
    }
    attributes
}

/// Update a product owned by the caller's verified branch.
///
/// Validation runs before any write, then the read/lock and the single scoped
/// UPDATE share one transaction: a rejected edit leaves every stored business
/// value unchanged and a successful edit persists all supported fields at once.
pub async fn update_product(
    State(state): State<Arc<ProductsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateProductRequest>,
) -> Result<Json<Product>, ApiError> {
    let locale = locale_from_headers(&headers);
    // Object-level authorization: only the owning branch may modify a product.
    let branch_id = verified_branch(&headers, &state.pool).ok_or_else(|| unauthorized(&locale))?;

    let update = validate_update(req).map_err(|error| {
        api_error_field(
            &locale,
            StatusCode::BAD_REQUEST,
            error.code,
            error.field,
        )
    })?;

    let mut conn = state
        .pool
        .get()
        .map_err(|e| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let now = Utc::now();

    let outcome = conn
        .transaction::<Option<Product>, diesel::result::Error, _>(|tx| {
            let existing: Option<Product> = products::table
                .filter(products::id.eq(id))
                .filter(products::branch_id.eq(branch_id))
                .for_update()
                .first(tx)
                .optional()?;
            let Some(current) = existing else {
                return Ok(None);
            };

            let attributes = apply_barcode(&current.attributes, update.barcode.clone());
            let changeset = ProductChangeset {
                name: update.name.unwrap_or(current.name),
                sku: match update.sku {
                    Some(value) => value,
                    None => current.sku,
                },
                description: match update.description {
                    Some(value) => value,
                    None => current.description,
                },
                category: match update.category {
                    Some(value) => value,
                    None => current.category,
                },
                price: update.price.unwrap_or(current.price),
                cost: match update.cost {
                    Some(value) => value,
                    None => current.cost,
                },
                tax_rate: update.tax_rate.unwrap_or(current.tax_rate),
                unit: update.unit.unwrap_or(current.unit),
                stock_quantity: update.stock_quantity.unwrap_or(current.stock_quantity),
                low_stock_threshold: update
                    .low_stock_threshold
                    .unwrap_or(current.low_stock_threshold),
                is_active: update.is_active.unwrap_or(current.is_active),
                attributes,
                updated_at: now,
            };

            let updated: Product = diesel::update(
                products::table
                    .filter(products::id.eq(id))
                    .filter(products::branch_id.eq(branch_id)),
            )
            .set(&changeset)
            .get_result(tx)?;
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
