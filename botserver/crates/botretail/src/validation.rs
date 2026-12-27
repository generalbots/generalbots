//! Pure validation helpers shared by the retail mutation handlers.
//!
//! Every function returns a user-facing error string on rejection; handlers
//! map that to HTTP 400 so the UI receives an honest validation message
//! instead of storing malformed rows.

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{json, Value};

/// Validated branch fields ready for persistence.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BranchValues {
    pub code: String,
    pub name: String,
    pub address: String,
    pub manager: String,
    pub status: String,
    pub stock_value: Option<Decimal>,
}

/// Validated promotion fields ready for persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PromotionValues {
    pub name: String,
    pub kind: String,
    pub discount: String,
    pub status: String,
    pub valid_from: Option<NaiveDate>,
    pub valid_to: Option<NaiveDate>,
}

/// Validated supplier fields ready for persistence.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SupplierValues {
    pub cnpj: String,
    pub name: String,
    pub contact: String,
    pub email: String,
    pub lead_time_days: i32,
    pub rating: f64,
}

/// Validated stock movement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MovementValues {
    pub kind: String,
    pub delta: i64,
    pub reason: String,
    pub reference: String,
}

const MAX_RULES: usize = 25;

pub(crate) fn clean_trimmed(raw: &str, max: usize) -> String {
    raw.trim().chars().take(max).collect()
}

pub(crate) fn clean_required(raw: &str, field: &str, max: usize) -> Result<String, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(format!("{field} is required"));
    }
    if text.chars().count() > max {
        return Err(format!("{field} is too long"));
    }
    Ok(text.to_string())
}

pub(crate) fn normalize_status(raw: &str, allowed: &[&str], default: &str) -> Result<String, String> {
    let text = raw.trim().to_ascii_lowercase();
    if text.is_empty() {
        return Ok(default.to_string());
    }
    if allowed.iter().any(|value| *value == text.as_str()) {
        return Ok(text);
    }
    Err(format!("Unsupported status '{raw}'"))
}

pub(crate) fn parse_decimal(raw: &str, field: &str) -> Result<Decimal, String> {
    let mut text = raw.trim().to_string();
    if let Some(rest) = text.strip_prefix("R$") {
        text = rest.trim().to_string();
    }
    if text.contains(',') && !text.contains('.') {
        text = text.replace(',', ".");
    }
    if text.is_empty() {
        return Err(format!("{field} is required"));
    }
    text.parse::<Decimal>()
        .map_err(|_| format!("Invalid {field}"))
}

pub(crate) fn validate_branch(
    code: &str,
    name: &str,
    address: &str,
    manager: &str,
    status: &str,
    stock_value: Option<&str>,
) -> Result<BranchValues, String> {
    let name = clean_required(name, "Branch name", 160)?;
    let code = clean_trimmed(code, 40);
    let address = clean_trimmed(address, 240);
    let manager = clean_trimmed(manager, 160);
    let status = normalize_status(status, &["active", "inactive"], "active")?;
    let stock_value = match stock_value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => {
            let value = parse_decimal(raw, "stock value")?;
            if value < Decimal::ZERO {
                return Err("Stock value cannot be negative".to_string());
            }
            Some(value)
        }
        None => None,
    };
    Ok(BranchValues {
        code,
        name,
        address,
        manager,
        status,
        stock_value,
    })
}

fn number_value(value: &Value, field: &str) -> Result<f64, String> {
    let parsed = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    };
    match parsed {
        Some(number) if number.is_finite() => Ok(number),
        _ => Err(format!("Invalid {field}")),
    }
}

fn object_field<'a>(object: &'a serde_json::Map<String, Value>, key: &str) -> &'a Value {
    object.get(key).unwrap_or(&Value::Null)
}

/// Validates a branch pricing-rule array and returns its normalized JSON.
pub(crate) fn validate_pricing_rules(raw: &Value) -> Result<Value, String> {
    let Some(items) = raw.as_array() else {
        return Err("Pricing rules must be a list".to_string());
    };
    if items.len() > MAX_RULES {
        return Err(format!("At most {MAX_RULES} pricing rules are allowed"));
    }
    let mut normalized = Vec::with_capacity(items.len());
    for item in items {
        let Some(object) = item.as_object() else {
            return Err("Each pricing rule must be an object".to_string());
        };
        let name = match object_field(object, "name").as_str() {
            Some(text) => clean_required(text, "Rule name", 120)?,
            None => return Err("Rule name is required".to_string()),
        };
        let margin = number_value(object_field(object, "margin"), "margin")?;
        let min_margin = number_value(object_field(object, "min_margin"), "minimum margin")?;
        let markup = number_value(object_field(object, "markup"), "markup")?;
        if !(0.0..=100.0).contains(&margin) || !(0.0..=100.0).contains(&min_margin) {
            return Err("Margins must be between 0 and 100".to_string());
        }
        if min_margin > margin {
            return Err("Minimum margin cannot exceed margin".to_string());
        }
        if !(markup > 0.0 && markup <= 20.0) {
            return Err("Markup must be greater than 0 and at most 20".to_string());
        }
        normalized.push(json!({
            "name": name,
            "margin": margin,
            "min_margin": min_margin,
            "markup": markup,
        }));
    }
    Ok(Value::Array(normalized))
}

pub(crate) fn validate_promotion(input: PromotionValues) -> Result<PromotionValues, String> {
    let name = clean_required(&input.name, "Promotion name", 160)?;
    let raw_kind = input.kind.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let kind = match raw_kind.as_str() {
        "percent" | "percentage" => "percent",
        "fixed" | "fixed_amount" => "fixed",
        "bogo" => "bogo",
        "bundle" => "bundle",
        "pay_for_nm" => "pay_for_nm",
        _ => return Err("Unsupported promotion type".to_string()),
    };
    let discount = input.discount.trim().to_string();
    if discount.is_empty() || discount.chars().count() > 80 {
        return Err("Discount is required".to_string());
    }
    match kind {
        "percent" => {
            let parsed = parse_decimal(discount.trim_end_matches('%'), "percentage discount")?;
            if parsed < Decimal::ZERO || parsed > Decimal::ONE_HUNDRED {
                return Err("Percentage discount must be between 0 and 100".to_string());
            }
        }
        "fixed" => {
            let parsed = parse_decimal(&discount, "fixed discount")?;
            if parsed < Decimal::ZERO {
                return Err("Discount cannot be negative".to_string());
            }
        }
        _ if !discount.chars().any(|ch| ch.is_ascii_digit()) => {
            return Err("Discount specification must include a quantity".to_string());
        }
        _ => {}
    }
    if let (Some(from), Some(to)) = (input.valid_from, input.valid_to) {
        if to < from {
            return Err("Valid to cannot be before valid from".to_string());
        }
    }
    let status = normalize_status(
        &input.status,
        &["active", "paused", "expired", "inactive"],
        "active",
    )?;
    Ok(PromotionValues {
        name,
        kind: kind.to_string(),
        discount,
        status,
        valid_from: input.valid_from,
        valid_to: input.valid_to,
    })
}

pub(crate) fn validate_supplier(input: SupplierValues) -> Result<SupplierValues, String> {
    let name = clean_required(&input.name, "Supplier name", 160)?;
    let cnpj = clean_trimmed(&input.cnpj, 20);
    let contact = clean_trimmed(&input.contact, 160);
    let email = input.email.trim().to_string();
    if !email.is_empty() {
        if email.chars().count() > 254 || email.contains(char::is_whitespace) {
            return Err("Invalid supplier email".to_string());
        }
        let Some((local, domain)) = email.split_once('@') else {
            return Err("Invalid supplier email".to_string());
        };
        if local.is_empty() || !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
            return Err("Invalid supplier email".to_string());
        }
    }
    if !(0..=3650).contains(&input.lead_time_days) {
        return Err("Lead time must be between 0 and 3650 days".to_string());
    }
    if !input.rating.is_finite() || !(0.0..=5.0).contains(&input.rating) {
        return Err("Rating must be between 0 and 5".to_string());
    }
    Ok(SupplierValues {
        cnpj,
        name,
        contact,
        email,
        lead_time_days: input.lead_time_days,
        rating: input.rating,
    })
}

pub(crate) fn validate_movement(
    kind: &str,
    delta: i64,
    reason: &str,
    reference: &str,
) -> Result<MovementValues, String> {
    let raw = kind.trim().to_ascii_lowercase();
    let kind = match raw.as_str() {
        "inbound" => "Inbound",
        "outbound" => "Outbound",
        "transfer" => "Transfer",
        "adjustment" => "Adjustment",
        "return" => "Return",
        _ => return Err("Unsupported movement type".to_string()),
    };
    if delta == 0 {
        return Err("Movement quantity must not be zero".to_string());
    }
    let sign_ok = match kind {
        "Inbound" | "Return" => delta > 0,
        "Outbound" => delta < 0,
        _ => true,
    };
    if !sign_ok {
        return Err("Movement quantity sign does not match the movement type".to_string());
    }
    Ok(MovementValues {
        kind: kind.to_string(),
        delta,
        reason: clean_trimmed(reason, 240),
        reference: clean_trimmed(reference, 120),
    })
}

pub(crate) fn apply_delta(on_hand: i64, delta: i64) -> Result<i64, String> {
    let next = on_hand
        .checked_add(delta)
        .ok_or_else(|| "Stock quantity overflow".to_string())?;
    if next < 0 {
        return Err("Movement would make stock negative".to_string());
    }
    Ok(next)
}

pub(crate) fn validate_quantity(quantity: i64, field: &str) -> Result<i64, String> {
    if !(1..=1_000_000).contains(&quantity) {
        return Err(format!("{field} must be between 1 and 1000000"));
    }
    Ok(quantity)
}

pub(crate) fn validate_reorder_status(raw: &str, default: &str) -> Result<String, String> {
    normalize_status(raw, &["planned", "ordered", "received", "cancelled"], default)
}

pub(crate) fn validate_tier(raw: &str) -> Result<String, String> {
    let text = raw.trim().to_ascii_lowercase();
    let tier = match text.as_str() {
        "retail" => "Retail",
        "wholesale" => "Wholesale",
        "reseller" => "Reseller",
        "vip" => "Vip",
        "promo" => "Promo",
        _ => return Err("Unsupported price tier".to_string()),
    };
    Ok(tier.to_string())
}

#[cfg(test)]
#[path = "validation_tests.rs"]
mod validation_tests;
