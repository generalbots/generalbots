//! Pins the derivation rules of `selected_engine.rs` (#3238).
//!
//! The guard at the end also fails if a later change reintroduces one of the
//! six retired `config.csv` embedding keys into the read path.

use super::*;

#[test]
fn endpoint_is_the_embeddings_sibling_of_the_chat_url() {
    assert_eq!(
        embeddings_endpoint_for("https://api.openai.com/v1/chat/completions").as_deref(),
        Some("https://api.openai.com/v1/embeddings")
    );
    assert_eq!(
        embeddings_endpoint_for("https://api.groq.com/openai/v1/completions").as_deref(),
        Some("https://api.groq.com/openai/v1/embeddings")
    );
    assert_eq!(
        embeddings_endpoint_for("https://api.mistral.ai/v1/").as_deref(),
        Some("https://api.mistral.ai/v1/embeddings")
    );
    assert_eq!(
        embeddings_endpoint_for("https://router.example.com/v1/embeddings").as_deref(),
        Some("https://router.example.com/v1/embeddings")
    );
}

#[test]
fn unusable_chat_urls_have_no_derived_endpoint() {
    assert_eq!(embeddings_endpoint_for(""), None);
    assert_eq!(embeddings_endpoint_for("   "), None);
    assert_eq!(embeddings_endpoint_for("/v1/chat/completions"), None);
}

#[test]
fn local_engine_uses_the_bundled_embedding_server() {
    let plan = plan(
        "http://localhost:8081/v1/chat/completions",
        "qwen.gguf",
        "",
        true,
    );
    assert_eq!(plan.url, LOCAL_EMBEDDING_ENDPOINT);
    assert_eq!(plan.model, DEFAULT_LOCAL_EMBEDDING_MODEL);
    assert_eq!(plan.dimensions, 384);
}

#[test]
fn local_engine_without_its_model_keeps_the_hash_fallback() {
    let plan = plan(
        "http://localhost:8081/v1/chat/completions",
        "qwen.gguf",
        "",
        false,
    );
    assert_eq!(plan.url, "");
    assert_eq!(plan.dimensions, 384);
}

#[test]
fn fresh_install_without_a_selected_engine_is_local() {
    assert!(is_local_engine("", ""));
    let plan = plan("", "", "", true);
    assert_eq!(plan.url, LOCAL_EMBEDDING_ENDPOINT);
    assert_eq!(plan.model, DEFAULT_LOCAL_EMBEDDING_MODEL);
}

#[test]
fn a_local_gguf_override_keeps_the_local_server_on_a_hosted_engine() {
    let plan = plan(
        "https://api.openai.com/v1/chat/completions",
        "gpt-4.1",
        "../../data/llm/bge-small-en-v1.5-f32.gguf",
        true,
    );
    assert_eq!(plan.url, LOCAL_EMBEDDING_ENDPOINT);
    assert_eq!(plan.model, "bge-small-en-v1.5-f32.gguf");
}

#[test]
fn hosted_engine_without_an_embedding_model_keeps_the_hash_fallback() {
    let plan = plan(
        "https://api.anthropic.com/v1/messages",
        "claude-sonnet",
        "",
        false,
    );
    assert_eq!(plan.url, "");
    assert_eq!(plan.dimensions, 384);
}

#[test]
fn hosted_engine_still_uses_the_bundled_server_when_it_is_installed() {
    let plan = plan(
        "https://api.anthropic.com/v1/messages",
        "claude-sonnet",
        "",
        true,
    );
    assert_eq!(plan.url, LOCAL_EMBEDDING_ENDPOINT);
    assert_eq!(plan.model, DEFAULT_LOCAL_EMBEDDING_MODEL);
}

#[test]
fn hosted_engine_with_an_embedding_model_follows_the_engine_endpoint() {
    let plan = plan(
        "https://api.openai.com/v1/chat/completions",
        "gpt-4.1",
        "text-embedding-3-large",
        false,
    );
    assert_eq!(plan.url, "https://api.openai.com/v1/embeddings");
    assert_eq!(plan.model, "text-embedding-3-large");
    assert_eq!(plan.dimensions, 1536);
}

#[test]
fn key_prefers_the_embedding_credential() {
    assert_eq!(
        choose_key(
            " emb-key ",
            "engine-key",
            "https://api.openai.com/v1/embeddings",
            "https://api.openai.com/v1/chat/completions"
        )
        .as_deref(),
        Some("emb-key")
    );
}

#[test]
fn key_falls_back_to_the_engine_credential_on_the_same_host() {
    assert_eq!(
        choose_key(
            "",
            "engine-key",
            "https://api.openai.com/v1/embeddings",
            "https://api.openai.com/v1/chat/completions"
        )
        .as_deref(),
        Some("engine-key")
    );
    assert_eq!(choose_key("", "engine-key", "", ""), None);
    assert_eq!(
        choose_key(
            "",
            "engine-key",
            "https://api.openai.com/v1/embeddings",
            "https://api.groq.com/openai/v1/chat/completions"
        ),
        None
    );
}

#[test]
fn read_path_has_no_retired_embedding_keys() {
    let sources = [
        ("from_env.rs", include_str!("from_env.rs")),
        ("selected_engine.rs", include_str!("selected_engine.rs")),
        ("config_read.rs", include_str!("config_read.rs")),
    ];
    let retired = [
        "embedding-url",
        "embedding-key",
        "embedding-dimensions",
        "embedding-batch-size",
        "embedding-concurrent",
        "embedding-timeout",
    ];
    for (file, source) in sources {
        for key in retired {
            let quoted = format!("\"{key}\"");
            assert!(
                !source.contains(&quoted),
                "{file} reads the retired config key {key}; it is derived from Settings → Model now (#3238)"
            );
        }
    }
}
