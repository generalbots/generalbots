//! The Settings value wins and an environment variable is ignored (#3243).
//!
//! The resolver is pure, so a leftover `LLM_URL` / `LLM_MODEL` / `LLM_KEY` /
//! `LLM_PROVIDER` / `EMBEDDING_KEY` in a service unit cannot steer the bot once
//! **Settings → Model** has written the `gbo/llm` secret.

use super::*;

#[test]
fn stack_path_migration_prefers_the_new_name_when_legacy_matches() {
    assert_eq!(
        resolve_installed_stack_path(Some(" /srv/gbo "), Some("/srv/gbo")),
        Some("/srv/gbo".to_string())
    );
}

#[test]
fn stack_path_migration_accepts_legacy_name_until_removed() {
    assert_eq!(
        resolve_installed_stack_path(None, Some("/legacy/gbo")),
        Some("/legacy/gbo".to_string())
    );
}

#[test]
fn stack_path_migration_rejects_conflicting_names() {
    assert_eq!(
        resolve_installed_stack_path(Some("/new/gbo"), Some("/old/gbo")),
        None
    );
}

fn secret(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn with_env(name: &str, value: &str) -> Option<String> {
    std::env::set_var(name, value);
    std::env::var(name).ok()
}

fn restore(name: &str, previous: Option<String>) {
    match previous {
        Some(value) => std::env::set_var(name, value),
        None => std::env::remove_var(name),
    }
}

#[test]
fn settings_are_used_and_env_is_ignored() {
    let previous_url = with_env("LLM_URL", "http://env.example/v1");
    let previous_model = with_env("LLM_MODEL", "env-model");
    let previous_key = with_env("LLM_KEY", "env-key");
    let previous_provider = with_env("LLM_PROVIDER", "env-provider");
    let previous_embedding = with_env("EMBEDDING_KEY", "env-embedding");

    let configured = ModelSettings::from_secret(&secret(&[
        ("url", "https://api.openai.com/v1/chat/completions"),
        ("model", "gpt-4o"),
        ("openai_key", "vault-key"),
        ("provider", "openai"),
        ("embedding_key", "vault-embedding"),
    ]));
    assert_eq!(configured.url, "https://api.openai.com/v1/chat/completions");
    assert_eq!(configured.model, "gpt-4o");
    assert_eq!(configured.key, "vault-key");
    assert_eq!(configured.provider, "openai");
    assert_eq!(configured.embedding_key, "vault-embedding");

    // Nothing in Settings: the code default applies, never the environment.
    let empty = ModelSettings::from_secret(&secret(&[]));
    assert_eq!(empty, ModelSettings::default());
    assert!(empty.url().is_empty());
    assert_ne!(empty.model, "env-model");
    assert_ne!(empty.key, "env-key");

    restore("LLM_URL", previous_url);
    restore("LLM_MODEL", previous_model);
    restore("LLM_KEY", previous_key);
    restore("LLM_PROVIDER", previous_provider);
    restore("EMBEDDING_KEY", previous_embedding);
}

#[test]
fn data_dir_follows_the_installer_stack() {
    assert_eq!(
        data_dir_from(Some("/tmp/gb-settings-source")),
        PathBuf::from("/tmp/gb-settings-source/data")
    );
    assert_eq!(
        data_dir_from(Some("   ")),
        PathBuf::from(DEFAULT_STACK_PATH).join("data")
    );
    assert_eq!(
        data_dir_from(None),
        PathBuf::from(DEFAULT_STACK_PATH).join("data")
    );
}

#[test]
fn model_settings_round_trip_is_pure() {
    let settings = ModelSettings::from_secret(&secret(&[("url", " http://127.0.0.1:8081/v1 "), ("model", "local.gguf")]));
    assert_eq!(settings.url(), "http://127.0.0.1:8081/v1");
    assert_eq!(settings.model, "local.gguf");
}

/// The installer's staged choice is the non-Vault source (desktop/test stack).
#[test]
fn the_staged_installer_choice_resolves_without_vault() {
    let staged = ModelSettings::from_staged_json(
        r#"{"url":"http://127.0.0.1:9999/v1/chat/completions","model":"mock-gpt","api_key":"mock-key","provider":"openai"}"#,
    )
    .expect("a complete staged choice resolves");
    assert_eq!(staged.url, "http://127.0.0.1:9999/v1/chat/completions");
    assert_eq!(staged.model, "mock-gpt");
    assert_eq!(staged.key, "mock-key");
    assert_eq!(staged.provider, "openai");

    assert!(ModelSettings::from_staged_json(r#"{"url":"http://127.0.0.1:9999/v1"}"#).is_none());
    assert!(ModelSettings::from_staged_json("not json").is_none());
}

#[test]
fn absent_platform_entitlement_defaults_to_keyless_free_endpoint() {
    let free = free_model_settings();
    assert_eq!(free.url, FREE_LLM_ENDPOINT);
    assert_eq!(free.model, FREE_LLM_MODEL);
    assert_eq!(free.provider, FREE_LLM_PROVIDER);
    assert!(free.key.is_empty(), "free fallback must never carry an operator key");
    assert!(free.embedding_key.is_empty());
}
