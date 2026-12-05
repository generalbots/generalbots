//! Hot registry and JSON persistence for the workbook enterprise policy
//! (#3197).
//!
//! The persisted workbook JSON is the source of truth: the `policy` key sits
//! next to the existing `settings` key, so no new table is required and a
//! reload of the document restores the policy. The registry only keeps the
//! policy of workbooks currently open on the server, so a handler can decide a
//! write without re-reading Drive — exactly like `workbook_settings_store`.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use super::enterprise_policy::EnterprisePolicy;

static POLICIES: OnceLock<RwLock<HashMap<String, EnterprisePolicy>>> = OnceLock::new();

fn policy_store() -> &'static RwLock<HashMap<String, EnterprisePolicy>> {
    POLICIES.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Remembers the effective policy of an open workbook.
pub fn set_enterprise_policy(sheet_id: &str, policy: EnterprisePolicy) {
    let normalized = policy.normalized();
    match policy_store().write() {
        Ok(mut store) => {
            store.insert(sheet_id.to_string(), normalized);
        }
        Err(poisoned) => {
            poisoned
                .into_inner()
                .insert(sheet_id.to_string(), normalized);
        }
    }
}

/// Returns the cached policy. A workbook that was never opened here has the
/// permissive default, so behaviour is unchanged until a policy is written.
pub fn enterprise_policy(sheet_id: &str) -> EnterprisePolicy {
    let fallback = EnterprisePolicy::default();
    match policy_store().read() {
        Ok(store) => store.get(sheet_id).cloned().unwrap_or(fallback),
        Err(poisoned) => poisoned
            .into_inner()
            .get(sheet_id)
            .cloned()
            .unwrap_or(fallback),
    }
}

/// Mutates the cached policy in place and returns the result of `change`.
pub fn update_enterprise_policy<T>(
    sheet_id: &str,
    change: impl FnOnce(&mut EnterprisePolicy) -> T,
) -> T {
    let mut policy = enterprise_policy(sheet_id);
    let outcome = change(&mut policy);
    set_enterprise_policy(sheet_id, policy);
    outcome
}

pub fn forget_enterprise_policy(sheet_id: &str) {
    match policy_store().write() {
        Ok(mut store) => {
            store.remove(sheet_id);
        }
        Err(poisoned) => {
            poisoned.into_inner().remove(sheet_id);
        }
    }
}

/// Reads the `policy` key out of a workbook document. A document written before
/// this feature (or a malformed one) yields the permissive default.
#[must_use]
pub fn policy_from_workbook_bytes(bytes: &[u8]) -> EnterprisePolicy {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(value) => policy_from_value(value),
        Err(error) => {
            log::warn!("workbook policy: unreadable document, using defaults: {error}");
            EnterprisePolicy::default()
        }
    }
}

/// String counterpart used where the document is already decoded.
#[must_use]
pub fn policy_from_workbook_json(json: &str) -> EnterprisePolicy {
    match serde_json::from_str::<serde_json::Value>(json) {
        Ok(value) => policy_from_value(value),
        Err(error) => {
            log::warn!("workbook policy: invalid JSON, using defaults: {error}");
            EnterprisePolicy::default()
        }
    }
}

fn policy_from_value(value: serde_json::Value) -> EnterprisePolicy {
    let Some(object) = value.as_object() else {
        return EnterprisePolicy::default();
    };
    match object
        .get("policy")
        .and_then(|raw| serde_json::from_value::<EnterprisePolicy>(raw.clone()).ok())
    {
        Some(policy) => policy.normalized(),
        None => EnterprisePolicy::default(),
    }
}

/// Writes `policy` into a workbook JSON document without changing the shape of
/// `Spreadsheet` (whose literals are owned by the `botsheet` crate).
pub fn embed_policy_in_workbook_json(
    json: &str,
    policy: &EnterprisePolicy,
) -> Result<String, String> {
    let mut value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("invalid workbook JSON: {error}"))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| "workbook JSON must be an object".to_string())?;
    let encoded = serde_json::to_value(policy)
        .map_err(|error| format!("policy serialization failed: {error}"))?;
    object.insert("policy".to_string(), encoded);
    serde_json::to_string(&value).map_err(|error| format!("workbook serialization failed: {error}"))
}

#[cfg(test)]
#[path = "enterprise_policy_store_tests.rs"]
mod enterprise_policy_store_tests;
