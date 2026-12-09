//! Contract tests for [`super`] — the Vibe limits that used to be `VIBE_*`
//! environment variables (#3246).
//!
//! The order is project record → branch record → code default, and the
//! environment is never consulted. Database-backed functions are covered by
//! the schema and pure-helper tests here; the read/write path itself needs a
//! running Postgres.

use super::{
    apply_project_record, VibePolicy, VibePolicyUpdate, MAX_PROJECTS_PER_KIND_LIMIT,
    MAX_RUN_TIMEOUT_SECS, MIN_PROJECTS_PER_KIND, MIN_RUN_TIMEOUT_SECS, POLICY_SCHEMA,
    PROJECT_LIMITS_KEY, SAVE_PROJECT_LIMITS_SQL,
};
use crate::settings::{LLM_COST_PER_1M_TOKENS, MAX_PROJECTS_PER_KIND, RUN_TIMEOUT_SECS};
use serde_json::json;

#[test]
fn defaults_are_the_retired_variable_defaults() {
    let policy = VibePolicy::default();
    assert_eq!(policy.max_projects_per_kind, 2);
    assert_eq!(policy.max_projects_per_kind, MAX_PROJECTS_PER_KIND);
    assert_eq!(policy.run_timeout_secs, 600);
    assert_eq!(policy.run_timeout_secs, RUN_TIMEOUT_SECS);
    assert_eq!(policy.llm_cost_per_1m_tokens, LLM_COST_PER_1M_TOKENS);
}

#[test]
fn the_environment_cannot_raise_a_limit() {
    std::env::set_var("VIBE_MAX_PROJECTS_PER_KIND", "99");
    std::env::set_var("VIBE_RUN_TIMEOUT_SECS", "999999");
    std::env::set_var("VIBE_LLM_COST_PER_1M_TOKENS", "42");
    let policy = VibePolicy::default();
    std::env::remove_var("VIBE_MAX_PROJECTS_PER_KIND");
    std::env::remove_var("VIBE_RUN_TIMEOUT_SECS");
    std::env::remove_var("VIBE_LLM_COST_PER_1M_TOKENS");
    assert_eq!(policy.max_projects_per_kind, MAX_PROJECTS_PER_KIND);
    assert_eq!(policy.run_timeout_secs, RUN_TIMEOUT_SECS);
    assert_eq!(policy.llm_cost_per_1m_tokens, LLM_COST_PER_1M_TOKENS);
}

#[test]
fn validate_rejects_out_of_range_values() {
    let zero_cap = VibePolicy {
        max_projects_per_kind: 0,
        ..VibePolicy::default()
    };
    assert!(zero_cap.validate().is_err());

    let huge_cap = VibePolicy {
        max_projects_per_kind: MAX_PROJECTS_PER_KIND_LIMIT + 1,
        ..VibePolicy::default()
    };
    assert!(huge_cap.validate().is_err());

    let short_timeout = VibePolicy {
        run_timeout_secs: MIN_RUN_TIMEOUT_SECS - 1,
        ..VibePolicy::default()
    };
    assert!(short_timeout.validate().is_err());

    let long_timeout = VibePolicy {
        run_timeout_secs: MAX_RUN_TIMEOUT_SECS + 1,
        ..VibePolicy::default()
    };
    assert!(long_timeout.validate().is_err());

    let negative_price = VibePolicy {
        llm_cost_per_1m_tokens: -0.5,
        ..VibePolicy::default()
    };
    assert!(negative_price.validate().is_err());

    assert!(VibePolicy::default().validate().is_ok());
}

#[test]
fn normalise_repairs_a_corrupt_stored_row() {
    let repaired = VibePolicy {
        max_projects_per_kind: 0,
        run_timeout_secs: 0,
        llm_cost_per_1m_tokens: f64::NAN,
    }
    .normalised();
    assert_eq!(repaired.max_projects_per_kind, MIN_PROJECTS_PER_KIND);
    assert_eq!(repaired.run_timeout_secs, MIN_RUN_TIMEOUT_SECS);
    assert_eq!(repaired.llm_cost_per_1m_tokens, LLM_COST_PER_1M_TOKENS);

    let ceiling = VibePolicy {
        run_timeout_secs: u64::MAX,
        max_projects_per_kind: usize::MAX,
        ..VibePolicy::default()
    }
    .normalised();
    assert_eq!(ceiling.run_timeout_secs, MAX_RUN_TIMEOUT_SECS);
    assert_eq!(ceiling.max_projects_per_kind, MAX_PROJECTS_PER_KIND_LIMIT);
}

#[test]
fn a_project_record_overrides_only_the_run_scoped_values() {
    let payload = json!({
        (PROJECT_LIMITS_KEY): {
            "run_timeout_secs": 1800,
            "llm_cost_per_1m_tokens": 12.5,
            "max_projects_per_kind": 50
        }
    });
    let mut policy = VibePolicy::default();
    apply_project_record(&mut policy, &payload);
    assert_eq!(policy.run_timeout_secs, 1800);
    assert_eq!(policy.llm_cost_per_1m_tokens, 12.5);
    assert_eq!(
        policy.max_projects_per_kind, MAX_PROJECTS_PER_KIND,
        "the project cap belongs to the branch record, not to one project"
    );
}

#[test]
fn a_payload_without_limits_keeps_the_branch_policy() {
    let mut policy = VibePolicy::default();
    apply_project_record(&mut policy, &json!({ "description": "a calculator" }));
    assert_eq!(policy, VibePolicy::default());
}

#[test]
fn a_partial_update_writes_only_its_own_keys() {
    let update = VibePolicyUpdate {
        branch_id: None,
        max_projects_per_kind: None,
        run_timeout_secs: Some(900),
        llm_cost_per_1m_tokens: None,
    };
    assert_eq!(update.project_limits(), json!({ "run_timeout_secs": 900 }));

    let mut policy = VibePolicy::default();
    update.apply_to(&mut policy);
    assert_eq!(policy.run_timeout_secs, 900);
    assert_eq!(policy.max_projects_per_kind, MAX_PROJECTS_PER_KIND);
    assert_eq!(policy.llm_cost_per_1m_tokens, LLM_COST_PER_1M_TOKENS);
}

#[test]
fn the_project_limits_write_casts_the_path_to_text_array() {
    // Regression for #3246: without `::text[]` Postgres resolves
    // jsonb_set(jsonb, text, jsonb, boolean), which does not exist, and every
    // project-limits save failed with a 500.
    assert!(
        SAVE_PROJECT_LIMITS_SQL.contains("jsonb_set(payload, $2::text[], $3, true)"),
        "the jsonb_set path must be a text[]: {SAVE_PROJECT_LIMITS_SQL}"
    );
}

#[test]
fn the_branch_table_is_created_next_to_the_projects_table() {
    assert!(POLICY_SCHEMA.contains("vibe_policy"));
    assert!(POLICY_SCHEMA.contains("branch_id UUID PRIMARY KEY"));
    assert_eq!(PROJECT_LIMITS_KEY, "vibe_limits");
}
