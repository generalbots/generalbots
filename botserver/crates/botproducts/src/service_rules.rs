use super::*;
use botlib::i18n::Locale;

pub(super) const SERVICE_TYPE_HOURLY: &str = "hourly";
pub(super) const SERVICE_TYPE_FIXED: &str = "fixed";
pub(super) const SERVICE_TYPE_RECURRING: &str = "recurring";

pub(super) struct ServiceOptions<'a> {
    pub unit: Option<&'a str>,
    pub billing_cycle: Option<&'a str>,
    pub trial_days: Option<i32>,
    pub min_hours: Option<f64>,
    pub max_hours: Option<f64>,
    pub taxable: Option<&'a str>,
}

pub(super) fn service_error_field(
    locale: &Locale,
    status: StatusCode,
    code: &str,
    field: &str,
) -> ApiError {
    let (status, Json(mut body)) = api_error(locale, status, code);
    if let Some(map) = body.as_object_mut() {
        map.insert("field".to_string(), serde_json::json!(field));
    }
    (status, Json(body))
}

fn validation_error(locale: &Locale, code: &str, field: &str) -> ApiError {
    service_error_field(locale, StatusCode::BAD_REQUEST, code, field)
}

/// Form JSON arrives through HTMX `json-enc`, which may still carry an empty
/// or string-encoded amount. A blank value is missing (`None`), a deliberate
/// `0` stays `Some(0.0)`, and an unparseable value becomes non-finite so the
/// normal validation reports a localized 400 instead of a deserialization 422.
pub(crate) fn deserialize_optional_amount<'de, D>(
    deserializer: D,
) -> Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => match number.as_f64() {
            Some(amount) => Ok(Some(amount)),
            None => Ok(Some(f64::NAN)),
        },
        Some(serde_json::Value::String(raw)) => {
            let text = raw.trim();
            if text.is_empty() {
                Ok(None)
            } else {
                match text.parse::<f64>() {
                    Ok(amount) => Ok(Some(amount)),
                    Err(_) => Ok(Some(f64::NAN)),
                }
            }
        }
        Some(_) => Ok(Some(f64::NAN)),
    }
}

/// Same blank/string handling for optional whole-number form controls.
pub(crate) fn deserialize_optional_integer<'de, D>(
    deserializer: D,
) -> Result<Option<i32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = <Option<serde_json::Value> as serde::Deserialize>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => match number.as_i64() {
            Some(integer) => {
                let bounded = if integer < i64::from(i32::MIN) || integer > i64::from(i32::MAX) {
                    i32::MIN
                } else {
                    integer as i32
                };
                Ok(Some(bounded))
            }
            None => Ok(Some(i32::MIN)),
        },
        Some(serde_json::Value::String(raw)) => {
            let text = raw.trim();
            if text.is_empty() {
                Ok(None)
            } else {
                match text.parse::<i32>() {
                    Ok(integer) => Ok(Some(integer)),
                    Err(_) => Ok(Some(i32::MIN)),
                }
            }
        }
        Some(_) => Ok(Some(i32::MIN)),
    }
}

pub(super) fn resolve_service_type(
    locale: &Locale,
    raw: Option<&str>,
) -> Result<String, ApiError> {
    let value = match raw {
        Some(raw) => raw.trim().to_ascii_lowercase(),
        None => String::new(),
    };
    match value.as_str() {
        SERVICE_TYPE_HOURLY | SERVICE_TYPE_FIXED | SERVICE_TYPE_RECURRING => Ok(value),
        _ => Err(validation_error(
            locale,
            "error-service-invalid-type",
            "billing_type",
        )),
    }
}

fn validate_amount(
    locale: &Locale,
    value: Option<f64>,
    field: &str,
) -> Result<Option<BigDecimal>, ApiError> {
    match value {
        None => Ok(None),
        Some(amount) if !amount.is_finite() || amount < 0.0 => Err(validation_error(
            locale,
            "error-service-invalid-rate",
            field,
        )),
        Some(amount) => Ok(Some(bd(amount))),
    }
}

pub(super) fn resolve_create_rates(
    locale: &Locale,
    service_type: &str,
    hourly_rate: Option<f64>,
    fixed_price: Option<f64>,
    price: Option<f64>,
) -> Result<(Option<BigDecimal>, Option<BigDecimal>), ApiError> {
    let hourly = validate_amount(locale, hourly_rate, "price")?;
    let fixed = validate_amount(locale, fixed_price, "price")?;
    let generic = validate_amount(locale, price, "price")?;
    let provided = [hourly.is_some(), fixed.is_some(), generic.is_some()]
        .into_iter()
        .filter(|given| *given)
        .count();
    if provided > 1 {
        return Err(validation_error(
            locale,
            "error-service-conflicting-rates",
            "price",
        ));
    }

    match service_type {
        SERVICE_TYPE_HOURLY => {
            if fixed.is_some() {
                return Err(validation_error(
                    locale,
                    "error-service-conflicting-rates",
                    "price",
                ));
            }
            let rate = hourly.or(generic).ok_or_else(|| {
                validation_error(locale, "error-service-price-required", "price")
            })?;
            Ok((Some(rate), None))
        }
        SERVICE_TYPE_FIXED | SERVICE_TYPE_RECURRING => {
            if hourly.is_some() {
                return Err(validation_error(
                    locale,
                    "error-service-conflicting-rates",
                    "price",
                ));
            }
            let rate = fixed.or(generic).ok_or_else(|| {
                validation_error(locale, "error-service-price-required", "price")
            })?;
            Ok((None, Some(rate)))
        }
        _ => Err(validation_error(
            locale,
            "error-service-invalid-type",
            "billing_type",
        )),
    }
}

pub(super) fn resolve_update_rates(
    locale: &Locale,
    existing_type: &str,
    existing_hourly: Option<BigDecimal>,
    existing_fixed: Option<BigDecimal>,
    requested_type: Option<&str>,
    hourly_rate: Option<f64>,
    fixed_price: Option<f64>,
    price: Option<f64>,
) -> Result<(String, Option<BigDecimal>, Option<BigDecimal>), ApiError> {
    let target_type = match requested_type {
        Some(raw) => resolve_service_type(locale, Some(raw))?,
        None => resolve_service_type(locale, Some(existing_type))?,
    };

    let hourly = validate_amount(locale, hourly_rate, "price")?;
    let fixed = validate_amount(locale, fixed_price, "price")?;
    let generic = validate_amount(locale, price, "price")?;
    let provided = [hourly.is_some(), fixed.is_some(), generic.is_some()]
        .into_iter()
        .filter(|given| *given)
        .count();
    if provided > 1 {
        return Err(validation_error(
            locale,
            "error-service-conflicting-rates",
            "price",
        ));
    }

    if provided == 1 {
        if let Some(rate) = hourly {
            if target_type != SERVICE_TYPE_HOURLY {
                return Err(validation_error(
                    locale,
                    "error-service-conflicting-rates",
                    "price",
                ));
            }
            return Ok((target_type, Some(rate), None));
        }
        if let Some(rate) = fixed {
            if target_type == SERVICE_TYPE_HOURLY {
                return Err(validation_error(
                    locale,
                    "error-service-conflicting-rates",
                    "price",
                ));
            }
            return Ok((target_type, None, Some(rate)));
        }
        if let Some(rate) = generic {
            if target_type == SERVICE_TYPE_HOURLY {
                return Ok((target_type, Some(rate), None));
            }
            return Ok((target_type, None, Some(rate)));
        }
    }

    if target_type == existing_type {
        return Ok((target_type, existing_hourly, existing_fixed));
    }

    let moved = if target_type == SERVICE_TYPE_HOURLY {
        existing_hourly.or(existing_fixed)
    } else {
        existing_fixed.or(existing_hourly)
    }
    .ok_or_else(|| validation_error(locale, "error-service-price-required", "price"))?;

    if target_type == SERVICE_TYPE_HOURLY {
        Ok((target_type, Some(moved), None))
    } else {
        Ok((target_type, None, Some(moved)))
    }
}

pub(super) fn default_unit(service_type: &str) -> &'static str {
    match service_type {
        SERVICE_TYPE_HOURLY => "hour",
        SERVICE_TYPE_RECURRING => "month",
        _ => "project",
    }
}

fn normalize_unit(locale: &Locale, raw: &str) -> Result<Option<String>, ApiError> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return Ok(None);
    }
    match value.as_str() {
        "hour" | "day" | "project" | "month" | "year" => Ok(Some(value)),
        _ => Err(validation_error(
            locale,
            "error-service-invalid-value",
            "unit",
        )),
    }
}

fn normalize_billing_cycle(locale: &Locale, raw: &str) -> Result<Option<String>, ApiError> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return Ok(None);
    }
    match value.as_str() {
        "monthly" | "quarterly" | "annually" => Ok(Some(value)),
        _ => Err(validation_error(
            locale,
            "error-service-invalid-billing-cycle",
            "billing_cycle",
        )),
    }
}

fn normalize_taxable(locale: &Locale, raw: &str) -> Result<Option<bool>, ApiError> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return Ok(None);
    }
    match value.as_str() {
        "yes" | "true" | "1" | "taxable" => Ok(Some(true)),
        "no" | "false" | "0" | "exempt" => Ok(Some(false)),
        _ => Err(validation_error(
            locale,
            "error-service-invalid-value",
            "taxable",
        )),
    }
}

fn validate_hours(
    locale: &Locale,
    value: Option<f64>,
    field: &str,
) -> Result<Option<f64>, ApiError> {
    match value {
        None => Ok(None),
        Some(hours) if !hours.is_finite() || hours < 0.0 => Err(validation_error(
            locale,
            "error-service-invalid-hours",
            field,
        )),
        Some(hours) => Ok(Some(hours)),
    }
}

fn apply_options(
    locale: &Locale,
    service_type: &str,
    map: &mut serde_json::Map<String, serde_json::Value>,
    options: &ServiceOptions<'_>,
    fill_defaults: bool,
) -> Result<(), ApiError> {
    match options.unit {
        Some(raw) => match normalize_unit(locale, raw)? {
            Some(unit) => {
                map.insert("unit".to_string(), serde_json::json!(unit));
            }
            None => {
                map.remove("unit");
                if fill_defaults {
                    map.insert(
                        "unit".to_string(),
                        serde_json::json!(default_unit(service_type)),
                    );
                }
            }
        },
        None if fill_defaults && !map.contains_key("unit") => {
            map.insert(
                "unit".to_string(),
                serde_json::json!(default_unit(service_type)),
            );
        }
        None => {}
    }

    if let Some(raw) = options.billing_cycle {
        match normalize_billing_cycle(locale, raw)? {
            Some(cycle) => {
                map.insert("billing_cycle".to_string(), serde_json::json!(cycle));
            }
            None => {
                map.remove("billing_cycle");
            }
        }
    }

    if let Some(days) = options.trial_days {
        if days < 0 {
            return Err(validation_error(
                locale,
                "error-service-invalid-trial-days",
                "trial_days",
            ));
        }
        map.insert("trial_days".to_string(), serde_json::json!(days));
    }

    if let Some(hours) = validate_hours(locale, options.min_hours, "min_hours")? {
        map.insert("min_hours".to_string(), serde_json::json!(hours));
    }
    if let Some(hours) = validate_hours(locale, options.max_hours, "max_hours")? {
        map.insert("max_hours".to_string(), serde_json::json!(hours));
    }
    let min_hours = map.get("min_hours").and_then(serde_json::Value::as_f64);
    let max_hours = map.get("max_hours").and_then(serde_json::Value::as_f64);
    if let (Some(min), Some(max)) = (min_hours, max_hours) {
        if max < min {
            return Err(validation_error(
                locale,
                "error-service-invalid-hours",
                "max_hours",
            ));
        }
    }

    if let Some(raw) = options.taxable {
        match normalize_taxable(locale, raw)? {
            Some(taxable) => {
                map.insert("taxable".to_string(), serde_json::json!(taxable));
            }
            None => {
                map.remove("taxable");
            }
        }
    }

    Ok(())
}

pub(super) fn create_attributes(
    locale: &Locale,
    service_type: &str,
    options: &ServiceOptions<'_>,
) -> Result<serde_json::Value, ApiError> {
    let mut map = serde_json::Map::new();
    apply_options(locale, service_type, &mut map, options, true)?;
    Ok(serde_json::Value::Object(map))
}

pub(super) fn update_attributes(
    locale: &Locale,
    service_type: &str,
    existing: &serde_json::Value,
    options: &ServiceOptions<'_>,
) -> Result<serde_json::Value, ApiError> {
    let mut map = match existing {
        serde_json::Value::Object(map) => map.clone(),
        _ => serde_json::Map::new(),
    };
    apply_options(locale, service_type, &mut map, options, false)?;
    Ok(serde_json::Value::Object(map))
}
