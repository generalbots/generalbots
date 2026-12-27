//! Deterministic plan sample fixture and idempotent seeding (#4764).
//!
//! The fixture is static JSON (no real PII, secrets, outbound calls or paid
//! models): one plan with four tasks across every status and priority, with a
//! completed task and an overdue in-progress task. `botsampledata` can call
//! [`seed_sample_plan`] for the sample tenant/branch; re-running returns the
//! existing plan unchanged.

use super::*;

pub const SAMPLE_PLAN_FIXTURE: &str = include_str!("../fixtures/seed_plan_4764.json");
pub const SAMPLE_IMPORT_FIXTURE: &str = include_str!("../fixtures/import_plan_4764.json");

/// Parses the static plan snapshot fixture without mutating the store.
pub fn sample_plan_fixture() -> Result<Plan, String> {
    serde_json::from_str::<Plan>(SAMPLE_PLAN_FIXTURE).map_err(|error| error.to_string())
}

/// Seeds the sample plan for a tenant/branch scope.
///
/// The plan id is chosen by the caller (for a deterministic sample tenant
/// scope) and the fixture's owner/org/branch are replaced with the supplied
/// scope. A second call for the same id and scope returns the existing plan
/// without writing a duplicate row; reusing an id for another scope fails.
pub async fn seed_sample_plan(
    plan_id: &str,
    owner_id: &str,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
) -> Result<Plan, String> {
    let plan_id = plan_id.trim();
    let owner_id = owner_id.trim();
    if plan_id.is_empty() {
        return Err("plan_id is required".to_string());
    }
    if owner_id.is_empty() {
        return Err("owner_id is required".to_string());
    }
    let org_id = org_id.filter(|value| !value.is_nil());
    let branch_id = branch_id.filter(|value| !value.is_nil());
    let branch_text = branch_id.map(|value| value.to_string());

    let mut fixture = sample_plan_fixture()?;
    fixture.id = plan_id.to_string();
    fixture.owner_id = owner_id.to_string();
    fixture.org_id = org_id.map(|value| value.to_string());
    fixture.branch_id = branch_text.clone();

    {
        let mut store = get_store().write().await;
        if let Some(existing) = store.get(plan_id) {
            if existing.owner_id == owner_id && existing.branch_id == branch_text {
                return Ok(existing.clone());
            }
            return Err("sample plan id already belongs to another scope".to_string());
        }
        store.insert(plan_id.to_string(), fixture.clone());
    }
    persist_all().await;
    Ok(fixture)
}

#[cfg(test)]
#[path = "seed_tests.rs"]
mod seed_tests;
