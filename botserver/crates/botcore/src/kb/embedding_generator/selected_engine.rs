//! Which engine the embedding requests belong to, derived from
//! **Settings → Model** (#3238).
//!
//! The retired `config.csv` carried a second, independent embedding endpoint
//! (`embedding-url`, `embedding-key`, `embedding-dimensions`,
//! `embedding-batch-size`, `embedding-concurrent`, `embedding-timeout`). Those
//! keys made a person configure the same provider twice, and the copy drifted
//! from the model selection without any warning. Only the model name stays
//! configurable ([`EMBEDDING_MODEL_KEY`]): the embedding model a provider
//! exposes cannot be derived from its chat model, while the endpoint, the
//! credential, the vector size and the request limits all follow the selected
//! engine.
//!
//! Rules, one per test in `selected_engine_tests.rs`:
//!
//! * the bundled llama.cpp server owns the request whenever no hosted
//!   embedding model is named — it is used when its GGUF is installed or
//!   already answering, and the hash fallback applies when it is not;
//! * a local engine (loopback endpoint, `.gguf` chat model, or no engine
//!   selected yet) always embeds locally;
//! * a local GGUF named as the embedding model keeps the local server even
//!   when the chat engine is hosted: a file on disk is not a hosted model;
//! * a hosted engine embeds at `/embeddings` of the same endpoint, but only
//!   when a person named a hosted embedding model, so selecting a provider
//!   that cannot embed never turns a working hash fallback into failing
//!   requests.

use super::local_embedding;
use super::EmbeddingConfig;

/// The one embedding value a person can still set (Settings → Model).
pub(crate) const EMBEDDING_MODEL_KEY: &str = "embedding-model";

/// GGUF the installer ships and the local llama.cpp embedding server loads
/// when no other model is named.
pub(crate) const DEFAULT_LOCAL_EMBEDDING_MODEL: &str = "bge-small-en-v1.5-f32.gguf";

/// Loopback endpoint of the embedding server the stack starts.
pub(crate) const LOCAL_EMBEDDING_ENDPOINT: &str = "http://localhost:8082/v1/embeddings";

/// Request limits of the selected engine. They are engine facts, not knobs:
/// the old keys let a person set a batch size the server did not accept.
pub(crate) const BATCH_SIZE: usize = 16;
pub(crate) const MAX_CONCURRENT_REQUESTS: usize = 1;
pub(crate) const TIMEOUT_SECONDS: u64 = 60;
pub(crate) const CONNECT_TIMEOUT_SECONDS: u64 = 10;

/// Resolved embedding request: where to send it, which model to name and how
/// wide the vectors are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EmbeddingPlan {
    pub url: String,
    pub model: String,
    pub dimensions: usize,
}

/// True when the selected chat engine runs on this machine. An empty
/// selection counts as local: a stack without Settings → Model yet has only
/// the bundled engine.
pub(crate) fn is_local_engine(chat_url: &str, engine_model: &str) -> bool {
    let url = chat_url.trim();
    let model = engine_model.trim();
    if url.is_empty() && model.is_empty() {
        return true;
    }
    model.ends_with(".gguf") || local_embedding::is_loopback_embedding_url(url)
}

/// Bare GGUF filename the local embedding server should load.
pub(crate) fn local_embedding_model_name(override_model: &str) -> &str {
    let name = override_model.trim();
    if name.is_empty() {
        DEFAULT_LOCAL_EMBEDDING_MODEL
    } else {
        local_embedding::model_file_name(name)
    }
}

/// The `/embeddings` sibling of an OpenAI-compatible chat endpoint.
///
/// Pure and conservative: an endpoint that cannot be read yields `None`, and
/// the caller keeps the hash fallback instead of guessing a URL.
pub(crate) fn embeddings_endpoint_for(chat_url: &str) -> Option<String> {
    let mut base = chat_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return None;
    }
    for suffix in [
        "/chat/completions",
        "/completions",
        "/chat",
        "/messages",
        "/responses",
    ] {
        if let Some(stripped) = base.strip_suffix(suffix) {
            base = stripped.trim_end_matches('/');
            break;
        }
    }
    if base.is_empty() {
        return None;
    }
    if base.ends_with("/embeddings") {
        return accepted(base.to_string());
    }
    accepted(format!("{base}/embeddings"))
}

/// Only an absolute URL with a host is usable as an endpoint.
fn accepted(candidate: String) -> Option<String> {
    let parsed = url::Url::parse(&candidate).ok()?;
    parsed.host_str()?;
    Some(candidate)
}

/// Resolve the embedding request for the selected engine.
///
/// `local_available` is the caller's probe of the bundled server (model file
/// present or server answering); it only matters for a local engine.
pub(crate) fn plan(
    engine_url: &str,
    engine_model: &str,
    override_model: &str,
    local_available: bool,
) -> EmbeddingPlan {
    let override_model = override_model.trim();
    // Nothing named, a GGUF file, or a local chat engine: the bundled server
    // owns the request. Losing the bundled model degrades to the hash
    // fallback, never to a request to a provider that was not selected.
    let wants_local = override_model.is_empty()
        || override_model.ends_with(".gguf")
        || is_local_engine(engine_url, engine_model);

    if wants_local {
        let model = local_embedding_model_name(override_model);
        return EmbeddingPlan {
            url: if local_available {
                LOCAL_EMBEDDING_ENDPOINT.to_string()
            } else {
                String::new()
            },
            model: model.to_string(),
            dimensions: EmbeddingConfig::detect_dimensions(model),
        };
    }

    // Hosted engine with a hosted embedding model named: the same provider
    // answers both, on its `/embeddings` route.
    EmbeddingPlan {
        url: embeddings_endpoint_for(engine_url).unwrap_or_default(),
        model: override_model.to_string(),
        dimensions: EmbeddingConfig::detect_dimensions(override_model),
    }
}

/// The credential of the derived endpoint: the Settings → Model embedding key
/// (`gbo/llm.embedding_key`), else the engine key when the embedding endpoint
/// and the chat endpoint share a host — one provider, one credential.
///
/// Pure so both branches are pinned by a test; the Vault reads happen in the
/// caller.
pub(crate) fn choose_key(
    embedding_key: &str,
    engine_key: &str,
    endpoint: &str,
    engine_url: &str,
) -> Option<String> {
    let embedding_key = embedding_key.trim();
    if !embedding_key.is_empty() {
        return Some(embedding_key.to_string());
    }
    let engine_key = engine_key.trim();
    if engine_key.is_empty() || !same_host(endpoint, engine_url) {
        return None;
    }
    Some(engine_key.to_string())
}

fn host_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    parsed.host_str().map(|host| host.to_ascii_lowercase())
}

fn same_host(a: &str, b: &str) -> bool {
    matches!((host_of(a), host_of(b)), (Some(x), Some(y)) if x == y)
}

#[cfg(test)]
#[path = "selected_engine_tests.rs"]
mod selected_engine_tests;
