use super::*;

#[test]
fn free_plan_uses_catalog_limits() {
    let limits = limits_for_plan("free");
    assert_eq!(limits.messages_per_day, LimitValue::Limited(10));
    assert_eq!(limits.api_calls_per_day, LimitValue::Limited(100));
    assert_eq!(limits.bots, LimitValue::Limited(1));
    assert_eq!(limits.storage_bytes, LimitValue::Limited(20 * 1024 * 1024));
}

#[test]
fn standard_plan_maps_shared() {
    let (key, limits) = resolve_plan(Some("Standard"));
    assert_eq!(key, "shared");
    assert_eq!(limits.messages_per_day, LimitValue::Unlimited);
    assert_eq!(
        limits.storage_bytes,
        LimitValue::Limited(50 * 1024 * 1024 * 1024)
    );
}

#[test]
fn unknown_plan_fails_closed_to_free() {
    let (key, limits) = resolve_plan(Some("does-not-exist"));
    assert_eq!(key, "free");
    assert_eq!(limits.messages_per_day, LimitValue::Limited(10));
}

#[test]
fn contract_plan_identity_requires_the_explicit_key() {
    use crate::entitlements::{
        resolve_plan_key_for_contract, PlanIdentityError,
    };
    assert_eq!(
        resolve_plan_key_for_contract(Some("shared"), Some("GBO Free Service"), 0),
        Ok("shared".to_string())
    );
    assert_eq!(
        resolve_plan_key_for_contract(Some("free"), Some("GBO Standard Service"), 39900),
        Ok("free".to_string())
    );
    assert_eq!(
        resolve_plan_key_for_contract(None, Some("GBO Free Service"), 0),
        Err(PlanIdentityError::MissingPlanKey)
    );
    assert_eq!(
        resolve_plan_key_for_contract(Some("enterprise"), None, 0),
        Err(PlanIdentityError::UnknownPlanKey("enterprise".to_string()))
    );
}

#[tokio::test]
async fn persistent_admission_without_database_fails_closed() {
    let manager = QuotaManager::new();
    let result = manager
        .admit_bot_metric(Uuid::new_v4(), UsageMetric::Messages, 1)
        .await;
    assert!(result.is_err(), "missing durable counter must fail closed");
}

#[test]
fn quota_setting_overrides_replace_catalog_limits_and_support_unlimited() {
    let mut limits = limits_for_plan("free");
    let overrides = HashMap::from([
        ("messages".to_string(), 25_i64),
        ("api_calls_per_day".to_string(), 250_i64),
        ("bots".to_string(), 3_i64),
        ("users".to_string(), 4_i64),
        ("kb_documents".to_string(), 30_i64),
        ("storage_mb".to_string(), 64_i64),
        ("uploads_per_hour".to_string(), -1_i64),
    ]);
    apply_quota_overrides(&mut limits, &overrides);
    assert_eq!(limits.messages_per_day, LimitValue::Limited(25));
    assert_eq!(limits.api_calls_per_day, LimitValue::Limited(250));
    assert_eq!(limits.bots, LimitValue::Limited(3));
    assert_eq!(limits.users, LimitValue::Limited(4));
    assert_eq!(limits.kb_documents, LimitValue::Limited(30));
    assert_eq!(limits.storage_bytes, LimitValue::Limited(64 * 1024 * 1024));
    assert_eq!(limits.uploads_per_hour, LimitValue::Unlimited);
    // Untouched metrics keep the catalog value.
    assert_eq!(limits.emails_per_day, LimitValue::Limited(10));
}
