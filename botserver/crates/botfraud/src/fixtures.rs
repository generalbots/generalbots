//! Deterministic sample fixture for the Fraud app MVP (#4743).
//!
//! Only the dedicated sample branch receives these rows. Every insert uses a
//! fixed UUID + `ON CONFLICT (id) DO NOTHING`, so rerunning seeding never
//! duplicates rows and never touches a real tenant. Values use reserved
//! `.invalid` mail domains and documentation IP ranges — no real PII.

use chrono::{Duration, Utc};
use diesel::prelude::*;
use serde_json::Value;
use uuid::Uuid;

pub const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

pub const RULE_HIGH_AMOUNT_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0101);
pub const RULE_COUNTRY_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0102);
pub const RULE_EMAIL_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0103);

pub const BLOCK_EMAIL_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0201);
pub const BLOCK_IP_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0202);

pub const TX_LOW_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0301);
pub const TX_MEDIUM_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0302);
pub const TX_HIGH_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0303);
pub const TX_FALSE_POSITIVE_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0304);

pub const EVENT_MEDIUM_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0401);
pub const EVENT_HIGH_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0402);
pub const EVENT_FALSE_POSITIVE_ID: Uuid = Uuid::from_u128(0x4743_0000_0000_0000_0000_0000_0000_0403);

struct RuleSpec {
    id: Uuid,
    name: &'static str,
    rule_type: &'static str,
    condition: &'static str,
    action: &'static str,
    severity: &'static str,
}

const RULES: &[RuleSpec] = &[
    RuleSpec {
        id: RULE_HIGH_AMOUNT_ID,
        name: "High-value transaction",
        rule_type: "threshold",
        condition: r#"{"field":"amount","op":">","value":5000}"#,
        action: "review",
        severity: "high",
    },
    RuleSpec {
        id: RULE_COUNTRY_ID,
        name: "Suspicious country",
        rule_type: "geography",
        condition: r#"{"field":"country","op":"in","value":["XX","YU"]}"#,
        action: "flag",
        severity: "medium",
    },
    RuleSpec {
        id: RULE_EMAIL_ID,
        name: "Blocked email domain",
        rule_type: "custom",
        condition: r#"{"field":"email","op":"contains","value":"@fraud.invalid"}"#,
        action: "block",
        severity: "critical",
    },
];

struct BlockSpec {
    id: Uuid,
    block_type: &'static str,
    block_value: &'static str,
    reason: &'static str,
    expires_in_days: Option<i64>,
}

const BLOCKLIST: &[BlockSpec] = &[
    BlockSpec {
        id: BLOCK_EMAIL_ID,
        block_type: "email",
        block_value: "blocked@fraud.invalid",
        reason: "Confirmed fraud sample",
        expires_in_days: None,
    },
    BlockSpec {
        id: BLOCK_IP_ID,
        block_type: "ip",
        block_value: "198.51.100.23",
        reason: "Blocklisted IP sample",
        expires_in_days: Some(30),
    },
];

struct TxSpec {
    id: Uuid,
    cents: i64,
    status: &'static str,
    risk_score: i32,
    risk_level: &'static str,
    action_taken: &'static str,
    triggered: &'static [&'static str],
    false_positive: bool,
    age_hours: i64,
}

const TRANSACTIONS: &[TxSpec] = &[
    TxSpec {
        id: TX_LOW_ID,
        cents: 4250,
        status: "approved",
        risk_score: 5,
        risk_level: "low",
        action_taken: "allow",
        triggered: &[],
        false_positive: false,
        age_hours: 5,
    },
    TxSpec {
        id: TX_MEDIUM_ID,
        cents: 35000,
        status: "review",
        risk_score: 45,
        risk_level: "medium",
        action_taken: "flag",
        triggered: &["Suspicious country"],
        false_positive: false,
        age_hours: 3,
    },
    TxSpec {
        id: TX_HIGH_ID,
        cents: 850000,
        status: "blocked",
        risk_score: 90,
        risk_level: "critical",
        action_taken: "block",
        triggered: &["High-value transaction", "Blocked email domain"],
        false_positive: false,
        age_hours: 1,
    },
    TxSpec {
        id: TX_FALSE_POSITIVE_ID,
        cents: 12000,
        status: "approved",
        risk_score: 35,
        risk_level: "medium",
        action_taken: "allow",
        triggered: &["Suspicious country"],
        false_positive: true,
        age_hours: 7,
    },
];

struct EventSpec {
    id: Uuid,
    entity_id: Uuid,
    event_type: &'static str,
    risk_score: i32,
    risk_level: &'static str,
    action_taken: &'static str,
    triggered: &'static [&'static str],
    details: &'static str,
    review_decision: Option<&'static str>,
    review_reason: Option<&'static str>,
    review_revision: i32,
    false_positive: bool,
    age_hours: i64,
}

const EVENTS: &[EventSpec] = &[
    EventSpec {
        id: EVENT_MEDIUM_ID,
        entity_id: TX_MEDIUM_ID,
        event_type: "transaction",
        risk_score: 45,
        risk_level: "medium",
        action_taken: "flag",
        triggered: &["Suspicious country"],
        details: r#"{"amount":350,"currency":"BRL","country":"XX"}"#,
        review_decision: None,
        review_reason: None,
        review_revision: 0,
        false_positive: false,
        age_hours: 3,
    },
    EventSpec {
        id: EVENT_HIGH_ID,
        entity_id: TX_HIGH_ID,
        event_type: "transaction",
        risk_score: 90,
        risk_level: "critical",
        action_taken: "block",
        triggered: &["High-value transaction", "Blocked email domain"],
        details: r#"{"amount":8500,"currency":"BRL","email":"blocked@fraud.invalid","country":"XX"}"#,
        review_decision: None,
        review_reason: None,
        review_revision: 0,
        false_positive: false,
        age_hours: 1,
    },
    EventSpec {
        id: EVENT_FALSE_POSITIVE_ID,
        entity_id: TX_FALSE_POSITIVE_ID,
        event_type: "transaction",
        risk_score: 35,
        risk_level: "medium",
        action_taken: "allow",
        triggered: &["Suspicious country"],
        details: r#"{"amount":120,"currency":"BRL","country":"XX"}"#,
        review_decision: Some("dismiss"),
        review_reason: Some("Verified with the customer"),
        review_revision: 1,
        false_positive: true,
        age_hours: 7,
    },
];

fn parse_json(raw: &str) -> Result<Value, diesel::result::Error> {
    serde_json::from_str(raw)
        .map_err(|err| diesel::result::Error::QueryBuilderError(Box::new(err)))
}

fn trigger_names(names: &[&str]) -> Value {
    Value::Array(names.iter().map(|name| Value::String((*name).to_string())).collect())
}

#[derive(diesel::QueryableByName)]
struct ExistingMarker {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

/// Inserts the deterministic fixture for `branch` once. The last row inserted
/// (the dismissed false-positive event) is the marker; a rerun returns early.
pub fn seed_sample_fixture(
    conn: &mut PgConnection,
    branch: Uuid,
) -> Result<(), diesel::result::Error> {
    let marker = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM fraud_events WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(EVENT_FALSE_POSITIVE_ID)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<ExistingMarker>(conn)?;
    if marker.count > 0 {
        return Ok(());
    }

    for spec in RULES {
        let condition = parse_json(spec.condition)?;
        diesel::sql_query(
            "INSERT INTO fraud_rules (id, bot_id, branch_id, name, description, rule_type, \
             condition_json, action, severity, is_active) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(spec.id)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(spec.name)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(None::<String>)
        .bind::<diesel::sql_types::Text, _>(spec.rule_type)
        .bind::<diesel::sql_types::Jsonb, _>(&condition)
        .bind::<diesel::sql_types::Text, _>(spec.action)
        .bind::<diesel::sql_types::Text, _>(spec.severity)
        .execute(conn)?;
    }

    for spec in BLOCKLIST {
        let expires_at = spec
            .expires_in_days
            .map(|days| Utc::now() + Duration::days(days));
        diesel::sql_query(
            "INSERT INTO fraud_blocklist (id, bot_id, branch_id, block_type, block_value, reason, expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(spec.id)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(spec.block_type)
        .bind::<diesel::sql_types::Text, _>(spec.block_value)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(spec.reason))
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(expires_at)
        .execute(conn)?;
    }

    for spec in TRANSACTIONS {
        let amount = rust_decimal::Decimal::new(spec.cents, 2);
        let triggered = trigger_names(spec.triggered);
        let created_at = Utc::now() - Duration::hours(spec.age_hours);
        diesel::sql_query(
            "INSERT INTO fraud_transactions (id, bot_id, branch_id, user_id, amount, currency, \
             status, risk_score, risk_level, action_taken, triggered_rules, false_positive, created_at) \
             VALUES ($1, $2, $3, $4, $5, 'BRL', $6, $7, $8, $9, $10, $11, $12) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(spec.id)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(SAMPLE_USER_ID)
        .bind::<diesel::sql_types::Numeric, _>(amount)
        .bind::<diesel::sql_types::Text, _>(spec.status)
        .bind::<diesel::sql_types::Integer, _>(spec.risk_score)
        .bind::<diesel::sql_types::Text, _>(spec.risk_level)
        .bind::<diesel::sql_types::Text, _>(spec.action_taken)
        .bind::<diesel::sql_types::Jsonb, _>(&triggered)
        .bind::<diesel::sql_types::Bool, _>(spec.false_positive)
        .bind::<diesel::sql_types::Timestamptz, _>(created_at)
        .execute(conn)?;
    }

    for spec in EVENTS {
        let triggered = trigger_names(spec.triggered);
        let details = parse_json(spec.details)?;
        let created_at = Utc::now() - Duration::hours(spec.age_hours);
        let reviewed_at = spec
            .review_decision
            .map(|_| created_at + Duration::minutes(30));
        diesel::sql_query(
            "INSERT INTO fraud_events (id, bot_id, branch_id, event_type, entity_type, entity_id, \
             risk_score, risk_level, triggered_rules, action_taken, details, review_decision, \
             review_reason, reviewed_at, review_revision, false_positive, created_at) \
             VALUES ($1, $2, $3, $4, 'transaction', $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(spec.id)
        .bind::<diesel::sql_types::Uuid, _>(Uuid::nil())
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(spec.event_type)
        .bind::<diesel::sql_types::Uuid, _>(spec.entity_id)
        .bind::<diesel::sql_types::Integer, _>(spec.risk_score)
        .bind::<diesel::sql_types::Text, _>(spec.risk_level)
        .bind::<diesel::sql_types::Jsonb, _>(&triggered)
        .bind::<diesel::sql_types::Text, _>(spec.action_taken)
        .bind::<diesel::sql_types::Jsonb, _>(&details)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(spec.review_decision)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(spec.review_reason)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(reviewed_at)
        .bind::<diesel::sql_types::Integer, _>(spec.review_revision)
        .bind::<diesel::sql_types::Bool, _>(spec.false_positive)
        .bind::<diesel::sql_types::Timestamptz, _>(created_at)
        .execute(conn)?;
    }
    Ok(())
}

#[cfg(test)]
pub fn fixture_rules_for_tests() -> Vec<(&'static str, &'static str, Value, &'static str, &'static str)> {
    RULES
        .iter()
        .map(|spec| {
            (
                spec.name,
                spec.rule_type,
                serde_json::from_str(spec.condition).unwrap_or(Value::Null),
                spec.action,
                spec.severity,
            )
        })
        .collect()
}

#[cfg(test)]
pub fn fixture_details_for_tests() -> Vec<(&'static str, Value)> {
    use serde_json::json;
    vec![
        ("low", json!({"amount": 42.50, "currency": "BRL", "country": "BR"})),
        ("medium", json!({"amount": 350, "currency": "BRL", "country": "XX"})),
        (
            "high",
            json!({"amount": 8500, "currency": "BRL", "country": "XX", "email": "blocked@fraud.invalid"}),
        ),
    ]
}

#[cfg(test)]
#[path = "fixtures_tests.rs"]
mod fixtures_tests;
