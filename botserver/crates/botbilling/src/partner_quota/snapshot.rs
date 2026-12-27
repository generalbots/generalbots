//! Immutable partner offer-revision quota snapshots inside
//! `provider_offers.requirements` (#4655).
//!
//! Existing free-form requirements are preserved. A partner offer opts into a
//! structured policy by adding `quota_policy`; publishing validates it against
//! platform ceilings and seals the canonical policy hash into the immutable
//! revision row. Reading a revision never accepts an unsealed or tampered
//! policy.

use chrono::{DateTime, Utc};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::ceilings::validate_partner_policy;
use super::types::{
    validate_offer_plan_slug, OfferRevisionQuotaSnapshot, OperatorOverride,
    PartnerQuotaError, QuotaPolicy, PARTNER_QUOTA_SCHEMA_VERSION,
};

const QUOTA_POLICY_KEY: &str = "quota_policy";
const QUOTA_POLICY_HASH_KEY: &str = "quota_policy_sha256";
const QUOTA_POLICY_SCHEMA_KEY: &str = "quota_policy_schema_version";
const QUOTA_POLICY_OVERRIDE_KEY: &str = "quota_policy_override";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedOfferQuota {
    pub policy: QuotaPolicy,
    pub policy_sha256: String,
    pub operator_override: Option<OperatorOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedOfferRequirements {
    pub requirements: Value,
    pub quota: Option<PreparedOfferQuota>,
}

pub fn policy_sha256(policy: &QuotaPolicy) -> Result<String, PartnerQuotaError> {
    let bytes = serde_json::to_vec(policy)?;
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    Ok(hex::encode(hasher.finalize()))
}

fn scope_claim(
    object: &Map<String, Value>,
    key: &str,
) -> Result<Option<Uuid>, PartnerQuotaError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => Uuid::parse_str(raw.trim())
            .map(Some)
            .map_err(|_| {
                PartnerQuotaError::InvalidRequirements(format!(
                    "{key} must be a UUID"
                ))
            }),
        Some(_) => Err(PartnerQuotaError::InvalidRequirements(format!(
            "{key} must be a UUID string"
        ))),
    }
}

pub fn check_scope_claims(
    object: &Map<String, Value>,
    expected_provider_org_id: Uuid,
    expected_provider_branch_id: Uuid,
) -> Result<(), PartnerQuotaError> {
    if let Some(claim) = scope_claim(object, "provider_org_id")? {
        if claim != expected_provider_org_id {
            return Err(PartnerQuotaError::CrossProviderPolicy {
                expected: expected_provider_org_id,
                actual: claim,
            });
        }
    }
    if let Some(claim) = scope_claim(object, "provider_branch_id")? {
        if claim != expected_provider_branch_id {
            return Err(PartnerQuotaError::CrossBranchPolicy {
                expected: expected_provider_branch_id,
                actual: claim,
            });
        }
    }
    Ok(())
}

/// Validate partner-submitted requirements before publishing an offer revision.
///
/// Self-service partners cannot embed an operator override. When a policy is
/// present it is validated against the default platform ceilings and the
/// returned requirements carry the canonical policy plus its hash.
pub fn prepare_offer_requirements(
    requirements: &Value,
    expected_provider_org_id: Uuid,
    expected_provider_branch_id: Uuid,
    operator_override: Option<&OperatorOverride>,
) -> Result<PreparedOfferRequirements, PartnerQuotaError> {
    let Some(object) = requirements.as_object() else {
        return Ok(PreparedOfferRequirements {
            requirements: requirements.clone(),
            quota: None,
        });
    };
    check_scope_claims(object, expected_provider_org_id, expected_provider_branch_id)?;
    if object.contains_key("operator_override") || object.contains_key(QUOTA_POLICY_OVERRIDE_KEY) {
        return Err(PartnerQuotaError::InvalidOperatorOverride(
            "partner requests cannot carry operator overrides".to_string(),
        ));
    }
    let Some(raw_policy) = object.get(QUOTA_POLICY_KEY) else {
        return Ok(PreparedOfferRequirements {
            requirements: requirements.clone(),
            quota: None,
        });
    };
    if raw_policy.is_null() {
        return Err(PartnerQuotaError::InvalidRequirements(
            "quota_policy must be an object".to_string(),
        ));
    }
    let policy: QuotaPolicy = serde_json::from_value(raw_policy.clone())?;
    validate_partner_policy(&policy, operator_override)?;
    let policy_sha256 = policy_sha256(&policy)?;
    let mut normalized = object.clone();
    normalized.insert(
        QUOTA_POLICY_KEY.to_string(),
        serde_json::to_value(&policy)?,
    );
    normalized.insert(
        QUOTA_POLICY_HASH_KEY.to_string(),
        Value::String(policy_sha256.clone()),
    );
    normalized.insert(
        QUOTA_POLICY_SCHEMA_KEY.to_string(),
        Value::from(PARTNER_QUOTA_SCHEMA_VERSION),
    );
    if let Some(approval) = operator_override {
        normalized.insert(
            QUOTA_POLICY_OVERRIDE_KEY.to_string(),
            serde_json::to_value(approval)?,
        );
    } else {
        normalized.remove(QUOTA_POLICY_OVERRIDE_KEY);
    }
    Ok(PreparedOfferRequirements {
        requirements: Value::Object(normalized),
        quota: Some(PreparedOfferQuota {
            policy,
            policy_sha256,
            operator_override: operator_override.cloned(),
        }),
    })
}

/// Build a validated immutable snapshot for one offer revision.
pub fn build_offer_snapshot(
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    offer_id: Uuid,
    offer_revision: u64,
    plan: &str,
    policy: QuotaPolicy,
    operator_override: Option<OperatorOverride>,
    published_at: Option<DateTime<Utc>>,
) -> Result<OfferRevisionQuotaSnapshot, PartnerQuotaError> {
    validate_offer_plan_slug(plan)?;
    validate_partner_policy(&policy, operator_override.as_ref())?;
    let policy_sha256 = policy_sha256(&policy)?;
    let snapshot = OfferRevisionQuotaSnapshot {
        schema_version: PARTNER_QUOTA_SCHEMA_VERSION,
        provider_org_id,
        provider_branch_id,
        offer_id,
        offer_revision,
        plan: plan.trim().to_string(),
        policy,
        policy_sha256,
        published_at,
        operator_override,
    };
    snapshot.validate_shape()?;
    Ok(snapshot)
}

/// Serialize a snapshot into the canonical immutable requirements object.
pub fn seal_offer_requirements(
    requirements: &Value,
    snapshot: &OfferRevisionQuotaSnapshot,
) -> Result<Value, PartnerQuotaError> {
    snapshot.validate_shape()?;
    let computed = policy_sha256(&snapshot.policy)?;
    if computed != snapshot.policy_sha256 {
        return Err(PartnerQuotaError::SnapshotHashMismatch);
    }
    let mut object = match requirements {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };
    object.insert(
        QUOTA_POLICY_KEY.to_string(),
        serde_json::to_value(&snapshot.policy)?,
    );
    object.insert(
        QUOTA_POLICY_HASH_KEY.to_string(),
        Value::String(snapshot.policy_sha256.clone()),
    );
    object.insert(
        QUOTA_POLICY_SCHEMA_KEY.to_string(),
        Value::from(snapshot.schema_version),
    );
    match &snapshot.operator_override {
        Some(approval) => {
            object.insert(
                QUOTA_POLICY_OVERRIDE_KEY.to_string(),
                serde_json::to_value(approval)?,
            );
        }
        None => {
            object.remove(QUOTA_POLICY_OVERRIDE_KEY);
        }
    }
    Ok(Value::Object(object))
}

/// Read and verify the immutable policy snapshot from an offer revision row.
///
/// Returns `Ok(None)` when the offer does not declare a structured policy.
pub fn snapshot_from_requirements(
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    offer_id: Uuid,
    plan: &str,
    offer_revision: u64,
    published_at: Option<DateTime<Utc>>,
    requirements: &Value,
) -> Result<Option<OfferRevisionQuotaSnapshot>, PartnerQuotaError> {
    let Some(object) = requirements.as_object() else {
        return Ok(None);
    };
    check_scope_claims(object, provider_org_id, provider_branch_id)?;
    let Some(raw_policy) = object.get(QUOTA_POLICY_KEY) else {
        return Ok(None);
    };
    if raw_policy.is_null() {
        return Err(PartnerQuotaError::InvalidRequirements(
            "quota_policy must be an object".to_string(),
        ));
    }
    let policy: QuotaPolicy = serde_json::from_value(raw_policy.clone())?;
    policy.validate()?;
    let operator_override = match object.get(QUOTA_POLICY_OVERRIDE_KEY) {
        None | Some(Value::Null) => None,
        Some(value) => Some(serde_json::from_value::<OperatorOverride>(value.clone())?),
    };
    validate_partner_policy(&policy, operator_override.as_ref())?;
    let computed = policy_sha256(&policy)?;
    if let Some(stored) = object.get(QUOTA_POLICY_HASH_KEY) {
        let stored = stored.as_str().ok_or_else(|| {
            PartnerQuotaError::InvalidRequirements(
                "quota_policy_sha256 must be a string".to_string(),
            )
        })?;
        if stored != computed {
            return Err(PartnerQuotaError::SnapshotHashMismatch);
        }
    }
    if let Some(stored_version) = object.get(QUOTA_POLICY_SCHEMA_KEY) {
        let stored_version = stored_version.as_u64().ok_or_else(|| {
            PartnerQuotaError::InvalidRequirements(
                "quota_policy_schema_version must be an integer".to_string(),
            )
        })?;
        if stored_version != u64::from(policy.schema_version) {
            let actual = u16::try_from(stored_version).unwrap_or(policy.schema_version);
            return Err(PartnerQuotaError::InvalidSchemaVersion {
                expected: policy.schema_version,
                actual,
            });
        }
    }
    validate_offer_plan_slug(plan)?;
    let snapshot = OfferRevisionQuotaSnapshot {
        schema_version: policy.schema_version,
        provider_org_id,
        provider_branch_id,
        offer_id,
        offer_revision,
        plan: plan.trim().to_string(),
        policy,
        policy_sha256: computed,
        published_at,
        operator_override,
    };
    snapshot.validate_shape()?;
    Ok(Some(snapshot))
}
