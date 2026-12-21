//! Offline tests of provider resolution and prompt shaping (#3252).
//!
//! The secret chain is exercised with an in-memory config source, so the
//! precedence is pinned without Vault: central `gbo/llm` → tenant secret, with
//! a typed refusal when nothing is configured. The environment is not a source
//! (#3243).

use axum::http::StatusCode;

use super::context::ExistingGoals;
use super::errors::AiSuggestError;
use super::prompt::{
    build_prompt, repair_prompt, summarize_existing, MAX_CONTEXT_CHARS, MAX_INTENT_CHARS,
    MAX_PROMPT_CHARS,
};
use super::provider::{resolve_endpoint, ConfigGap};
use super::test_support::{existing_with, prompt_context, StubConfig, BRANCH, ORG};

#[test]
fn no_provider_configuration_is_a_typed_refusal() {
    let gap = match resolve_endpoint(&StubConfig::default(), ORG, BRANCH, uuid::Uuid::nil(), true) {
        Ok(_) => panic!("an empty configuration cannot resolve"),
        Err(gap) => gap,
    };
    assert_eq!(gap, ConfigGap::Url);
    let refusal = AiSuggestError::NotConfigured {
        reason: gap.reason(),
    };
    assert_eq!(refusal.code(), super::errors::CODE_NOT_CONFIGURED);
    assert_eq!(refusal.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(!refusal.retryable());
}

#[test]
fn a_remote_endpoint_without_a_key_is_a_typed_refusal() {
    let source = StubConfig::default().with_vault(
        "gbo/llm",
        &[
            ("url", "https://api.example.com/v1/chat/completions"),
            ("model", "gpt-4o-mini"),
        ],
    );
    assert_eq!(
        resolve_endpoint(&source, ORG, BRANCH, uuid::Uuid::nil(), true),
        Err(ConfigGap::Key)
    );
}

#[test]
fn a_local_endpoint_may_run_without_a_key() {
    let source = StubConfig::default().with_vault(
        "gbo/llm",
        &[
            ("url", "http://127.0.0.1:8081/v1/chat/completions"),
            ("model", "local-llama"),
        ],
    );
    let endpoint = match resolve_endpoint(&source, ORG, BRANCH, uuid::Uuid::nil(), true) {
        Ok(endpoint) => endpoint,
        Err(gap) => panic!("a local endpoint may omit the key, got {gap:?}"),
    };
    assert!(endpoint.key.is_empty());
    assert_eq!(endpoint.model, "local-llama");
}

#[test]
fn the_tenant_path_fills_fields_the_central_secret_leaves_empty() {
    let tenant = format!("gbo/{ORG}/{BRANCH}/{}", uuid::Uuid::nil());
    let source = StubConfig::default()
        .with_vault("gbo/llm", &[("url", "https://api.example.com/v1")])
        .with_vault(
            &tenant,
            &[("llm-model", "tenant-model"), ("llm-key", "tenant-key")],
        );
    let endpoint = match resolve_endpoint(&source, ORG, BRANCH, uuid::Uuid::nil(), true) {
        Ok(endpoint) => endpoint,
        Err(gap) => panic!("tenant fields must complete the endpoint, got {gap:?}"),
    };
    assert_eq!(endpoint.url, "https://api.example.com/v1");
    assert_eq!(endpoint.model, "tenant-model");
    assert_eq!(endpoint.key, "tenant-key");
}

/// #3243 — the environment is not a source: a `LLM_MODEL` left in a unit file
/// must not override the model **Settings → Model** stored.
#[test]
fn the_secret_store_wins_and_the_environment_is_not_read() {
    let source = StubConfig::default().with_vault(
        "gbo/llm",
        &[
            ("url", "https://api.example.com/v1"),
            ("model", "central-model"),
            ("openai_key", "central-key"),
        ],
    );
    std::env::set_var("LLM_MODEL", "env-model");
    std::env::set_var("LLM_URL", "http://env.example/v1");
    let endpoint = match resolve_endpoint(&source, ORG, BRANCH, uuid::Uuid::nil(), true) {
        Ok(endpoint) => endpoint,
        Err(gap) => panic!("endpoint must resolve, got {gap:?}"),
    };
    assert_eq!(endpoint.model, "central-model");
    assert_eq!(endpoint.url, "https://api.example.com/v1");
    std::env::remove_var("LLM_MODEL");
    std::env::remove_var("LLM_URL");
}

#[test]
fn unentitled_tenant_never_inherits_the_central_paid_key() {
    let source = StubConfig::default().with_vault(
        "gbo/llm",
        &[
            ("url", "https://api.example.com/v1"),
            ("model", "central-model"),
            ("openai_key", "operator-paid-key"),
        ],
    );
    assert_eq!(
        resolve_endpoint(&source, ORG, BRANCH, uuid::Uuid::nil(), false),
        Err(ConfigGap::Url)
    );
}

#[test]
fn the_prompt_carries_the_workspace_context_and_no_secret() {
    let existing = existing_with(&["Reduce the support backlog", "Grow net revenue"]);
    let context = prompt_context("reduce support first response to 2h", "q4-2026", &existing);
    let built = build_prompt(&context);

    assert!(built.user.contains("reduce support first response to 2h"));
    assert!(built.user.contains("Reduce the support backlog"));
    assert!(built.user.contains("Median first response time"));
    assert!(built.user.contains("q4-2026"));
    assert!(built.user.contains(&ORG.to_string()));
    assert!(built.user.contains(&BRANCH.to_string()));
    assert!(built.system.contains("\"suggestions\""));
    // No secret can reach the prompt: the endpoint key is not part of
    // `PromptContext` at all, and nothing here formats it.
    assert!(!built.user.contains("openai_key"));
    assert!(!built.user.contains("llm-key"));
    assert!(!built.system.contains("api.example.com"));
    assert!(built.user.chars().count() <= MAX_PROMPT_CHARS);
}

#[test]
fn a_very_long_intent_is_truncated_to_the_budget() {
    let existing = ExistingGoals::default();
    let long_intent = "reduce support first response ".repeat(200);
    let context = prompt_context(&long_intent, "q4-2026", &existing);
    let built = build_prompt(&context);
    assert!(built.user.chars().count() <= MAX_PROMPT_CHARS);
    assert!(
        built.user.chars().count() <= MAX_INTENT_CHARS + MAX_CONTEXT_CHARS + 400,
        "the intent must be cut to MAX_INTENT_CHARS before the template is added"
    );
    assert!(long_intent.chars().count() > MAX_INTENT_CHARS);
}

#[test]
fn the_existing_goals_summary_respects_its_budget() {
    let titles: Vec<String> = (0..200)
        .map(|index| format!("Objective number {index}"))
        .collect();
    let existing = ExistingGoals {
        objectives: titles
            .iter()
            .map(|title| super::context::ExistingObjective {
                title: title.clone(),
                period: "q4-2026".to_string(),
                status: "in_progress".to_string(),
            })
            .collect(),
        key_results: Vec::new(),
    };
    let summary = summarize_existing(&existing);
    assert!(summary.chars().count() <= MAX_CONTEXT_CHARS);
    assert!(summary.contains("Objective number 0"));
}

#[test]
fn the_repair_prompt_names_the_reason_and_keeps_the_schema() {
    let existing = ExistingGoals::default();
    let context = prompt_context("reduce first response time", "q4-2026", &existing);
    let built = build_prompt(&context);
    let repair = repair_prompt(&built, "unreadable_json");
    assert!(repair.user.contains("unreadable_json"));
    assert!(repair
        .user
        .contains("Reply with the JSON object only. No prose, no code fences."));
    assert!(!repair.user.contains("I refuse to answer in JSON"));
    assert_eq!(repair.system, built.system);
}
