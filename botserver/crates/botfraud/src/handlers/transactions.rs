//! Transaction endpoints: listing scored transactions and analyzing new ones.

use axum::{
    extract::State,
    http::HeaderMap,
    Json,
};
use diesel::prelude::*;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::engine::FraudEngineError;
use crate::schema::prepare_branch;
use crate::types::FraudAssessmentRequest;
use crate::validation::{
    transaction_status_for_action, validate_assessment,
};

use super::error::{ApiError, ApiResult};
use super::state::{resolve_caller, FraudState};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FraudTransaction {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub user_id: Uuid,
    pub amount: String,
    pub currency: String,
    pub status: String,
    pub risk_score: Option<i32>,
    #[serde(default)]
    pub risk_level: Option<String>,
    #[serde(default)]
    pub action_taken: Option<String>,
    #[serde(default)]
    pub false_positive: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct TransactionRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: rust_decimal::Decimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    risk_score: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    risk_level: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    action_taken: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    false_positive: bool,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn list_transactions(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<FraudTransaction>>> {
    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("list_transactions schema", err))?;
    let rows = diesel::sql_query(
        "SELECT id, branch_id, user_id, amount, currency, status, risk_score, risk_level, \
         action_taken, false_positive, created_at \
         FROM fraud_transactions WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .load::<TransactionRow>(&mut conn)
    .map_err(|err| ApiError::internal("list_transactions", err))?;

    Ok(Json(
        rows.into_iter()
            .map(|r| FraudTransaction {
                id: r.id,
                branch_id: r.branch_id,
                user_id: r.user_id,
                amount: r.amount.to_string(),
                currency: r.currency,
                status: r.status,
                risk_score: r.risk_score,
                risk_level: r.risk_level,
                action_taken: r.action_taken,
                false_positive: r.false_positive,
                created_at: r.created_at,
            })
            .collect(),
    ))
}

fn parse_amount(payload: &Value) -> Result<(f64, rust_decimal::Decimal), ApiError> {
    let raw = payload
        .get("amount")
        .or_else(|| payload.get("details").and_then(|details| details.get("amount")))
        .ok_or_else(|| ApiError::bad_request("invalid_amount", "amount is required"))?;
    let number = match raw {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
    .filter(|value| value.is_finite() && *value > 0.0 && *value <= 1_000_000_000.0)
    .ok_or_else(|| ApiError::bad_request("invalid_amount", "amount must be a positive number"))?;
    let cents = (number * 100.0).round() as i64;
    Ok((number, rust_decimal::Decimal::new(cents, 2)))
}

fn parse_currency(payload: &Value) -> Result<String, ApiError> {
    let Some(raw) = payload.get("currency") else {
        return Ok("BRL".to_string());
    };
    let Some(text) = raw.as_str() else {
        return Err(ApiError::bad_request("invalid_currency", "currency must be text"));
    };
    let currency = text.trim().to_ascii_uppercase();
    if currency.len() == 3 && currency.chars().all(|c| c.is_ascii_alphabetic()) {
        Ok(currency)
    } else {
        Err(ApiError::bad_request("invalid_currency", "currency must be a 3-letter code"))
    }
}

fn extract_details(
    payload: &Value,
    amount: f64,
    currency: &str,
) -> Result<Value, ApiError> {
    let mut details = match payload.get("details") {
        Some(Value::Object(map)) => Value::Object(map.clone()),
        Some(_) => return Err(ApiError::bad_request("invalid_details", "details must be an object")),
        None => json!({}),
    };
    if let Some(map) = details.as_object_mut() {
        map.insert("amount".to_string(), json!(amount));
        map.insert("currency".to_string(), json!(currency));
        for key in ["ip", "email", "phone", "cpf", "cnpj", "card_bin", "device", "country"] {
            if let Some(value) = payload.get(key).and_then(Value::as_str) {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    map.insert(key.to_string(), json!(trimmed));
                }
            }
        }
    }
    Ok(details)
}

fn optional_text(payload: &Value, key: &str) -> Option<String> {
    payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub async fn create_transaction(
    State(state): State<Arc<FraudState>>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> ApiResult<Json<Value>> {
    let (amount_number, amount) = parse_amount(&payload)?;
    let currency = parse_currency(&payload)?;
    let details = extract_details(&payload, amount_number, &currency)?;
    let event_type = optional_text(&payload, "event_type").unwrap_or_else(|| "transaction".into());
    let entity_type = optional_text(&payload, "entity_type").unwrap_or_else(|| "transaction".into());
    validate_assessment(&event_type, &entity_type, &details)
        .map_err(|code| ApiError::bad_request(code, "invalid transaction payload"))?;

    let mut conn = state.pool.get().map_err(|_| ApiError::service_unavailable())?;
    let caller = resolve_caller(&headers, &mut conn)?;
    caller.require_write()?;
    prepare_branch(&mut conn, caller.branch)
        .map_err(|err| ApiError::internal("create_transaction schema", err))?;

    let user_id = match optional_text(&payload, "user_id") {
        Some(raw) => Uuid::parse_str(&raw)
            .map_err(|_| ApiError::bad_request("invalid_user_id", "user_id must be a UUID"))?,
        None => caller.user_id.unwrap_or_else(Uuid::nil),
    };
    let tx_id = Uuid::new_v4();
    let assessment_request = FraudAssessmentRequest {
        event_type,
        entity_type,
        entity_id: tx_id,
        details,
        branch_id: None,
    };
    let outcome = state
        .engine
        .assess(caller.branch, &assessment_request)
        .await
        .map_err(|err| match err {
            FraudEngineError::Unavailable => ApiError::service_unavailable(),
            FraudEngineError::Database(err) => ApiError::internal("create_transaction assess", err),
        })?;
    let status = transaction_status_for_action(&outcome.action_taken);
    let triggered = serde_json::to_value(&outcome.triggered_rules).unwrap_or_else(|err| {
        log::warn!("Failed to serialize triggered fraud rules: {err}");
        json!([])
    });

    diesel::sql_query(
        "INSERT INTO fraud_transactions (id, bot_id, branch_id, user_id, amount, currency, status, \
         risk_score, risk_level, action_taken, triggered_rules, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(&tx_id)
    .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
    .bind::<diesel::sql_types::Uuid, _>(caller.branch)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Numeric, _>(amount)
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Integer, _>(outcome.risk_score)
    .bind::<diesel::sql_types::Text, _>(&outcome.risk_level)
    .bind::<diesel::sql_types::Text, _>(&outcome.action_taken)
    .bind::<diesel::sql_types::Jsonb, _>(&triggered)
    .execute(&mut conn)
    .map_err(|err| ApiError::internal("create_transaction insert", err))?;

    Ok(Json(json!({
        "success": true,
        "id": tx_id,
        "branch_id": caller.branch,
        "amount": amount.to_string(),
        "currency": currency,
        "status": status,
        "risk_score": outcome.risk_score,
        "risk_level": outcome.risk_level,
        "action_taken": outcome.action_taken,
        "triggered_rules": outcome.triggered_rules,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_parsing_accepts_numbers_and_strings_and_rejects_bad_values() {
        assert!(parse_amount(&json!({"amount": 12.5})).is_ok());
        assert!(parse_amount(&json!({"amount": "12.50"})).is_ok());
        assert!(parse_amount(&json!({"details": {"amount": 3}})).is_ok());
        for payload in [
            json!({}),
            json!({"amount": 0}),
            json!({"amount": -1}),
            json!({"amount": "abc"}),
            json!({"amount": null}),
            json!({"amount": 1_000_000_001}),
        ] {
            assert_eq!(
                parse_amount(&payload).err().map(|error| error.code),
                Some("invalid_amount"),
                "payload: {payload}"
            );
        }
    }

    #[test]
    fn currency_defaults_to_brl_and_validates_codes() {
        assert_eq!(parse_currency(&json!({})).ok().as_deref(), Some("BRL"));
        assert_eq!(parse_currency(&json!({"currency": " usd "})).ok().as_deref(), Some("USD"));
        for payload in [json!({"currency": "US"}), json!({"currency": "USDT"}), json!({"currency": 1})] {
            assert_eq!(
                parse_currency(&payload).err().map(|error| error.code),
                Some("invalid_currency")
            );
        }
    }

    #[test]
    fn details_merge_amount_currency_and_whitelisted_identifiers_only() {
        let payload = json!({
            "amount": 100,
            "currency": "brl",
            "email": " user@fraud.invalid ",
            "ip": "",
            "country": "BR",
            "secret": "ignored"
        });
        let details = extract_details(&payload, 100.0, "BRL").expect("details");
        assert_eq!(details["amount"], json!(100.0));
        assert_eq!(details["currency"], json!("BRL"));
        assert_eq!(details["email"], json!("user@fraud.invalid"));
        assert_eq!(details["country"], json!("BR"));
        assert!(details.get("ip").is_none());
        assert!(details.get("secret").is_none());
    }

    #[test]
    fn non_object_details_are_rejected() {
        assert_eq!(
            extract_details(&json!({"details": []}), 1.0, "BRL")
                .err()
                .map(|error| error.code),
            Some("invalid_details")
        );
    }
}
