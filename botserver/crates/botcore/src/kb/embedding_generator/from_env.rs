use super::selected_engine;
use super::*;

impl Default for EmbeddingConfig {
    /// No bot context (the `KnowledgeBaseManager::new` path): the bundled
    /// local server and its shipped model, with no endpoint until the caller
    /// resolves one. `from_bot_config` derives the real request.
    fn default() -> Self {
        Self {
            embedding_url: String::new(),
            embedding_model: selected_engine::DEFAULT_LOCAL_EMBEDDING_MODEL.to_string(),
            embedding_key: None,
            dimensions: 384, // BGE-Small vector size, the shipped GGUF
            batch_size: selected_engine::BATCH_SIZE,
            timeout_seconds: selected_engine::TIMEOUT_SECONDS,
            max_concurrent_requests: selected_engine::MAX_CONCURRENT_REQUESTS,
            connect_timeout_seconds: selected_engine::CONNECT_TIMEOUT_SECONDS,
        }
    }
}

impl EmbeddingConfig {
    pub fn from_env() -> Self {
        Self::default()
    }

    /// Build the request from **Settings → Model** (#3238).
    ///
    /// The engine (endpoint, chat model, credential) is the selection a person
    /// made; the embedding endpoint, key, vector size and request limits are
    /// derived from it by [`selected_engine`]. Only `embedding-model` is read
    /// separately, because two engines embed with different models.
    pub fn from_bot_config(pool: &DbPool, bot_id: &uuid::Uuid) -> Self {
        use crate::config::ConfigManager;

        let config_manager = ConfigManager::new(pool.clone());

        let engine_url = read_setting(&config_manager, bot_id, "llm-url");
        let engine_model = read_setting(&config_manager, bot_id, "llm-model");
        let embedding_model = read_setting(
            &config_manager,
            bot_id,
            selected_engine::EMBEDDING_MODEL_KEY,
        );

        // The bundled server can only start when its GGUF exists, and a fresh
        // desktop install that chose a hosted engine does not ship one (#1799).
        let local_model = selected_engine::local_embedding_model_name(&embedding_model);
        let local_available = local_embedding::local_embedding_model_installed(local_model)
            || is_embedding_server_ready();
        let embedding = selected_engine::plan(
            &engine_url,
            &engine_model,
            &embedding_model,
            local_available,
        );

        let embedding_key = selected_engine::choose_key(
            &crate::config::embedding_key(),
            &crate::config::llm_key(),
            &embedding.url,
            &engine_url,
        );

        botlog::safe_info!(
            "EmbeddingConfig::from_bot_config - bot_id: {}, url: {}, model: {}, key: {}, dimensions: {}, source: {}",
            bot_id,
            botlib::text::truncate_at_char_boundary(&embedding.url, 50),
            embedding.model,
            if embedding_key.is_some() { "SET" } else { "NONE" },
            embedding.dimensions,
            if embedding.url.is_empty() {
                "hash fallback"
            } else if selected_engine::is_local_engine(&engine_url, &engine_model) {
                "local engine"
            } else {
                "selected engine"
            }
        );

        Self {
            embedding_url: embedding.url,
            embedding_model: embedding.model,
            embedding_key,
            dimensions: embedding.dimensions,
            batch_size: selected_engine::BATCH_SIZE,
            timeout_seconds: selected_engine::TIMEOUT_SECONDS,
            max_concurrent_requests: selected_engine::MAX_CONCURRENT_REQUESTS,
            connect_timeout_seconds: selected_engine::CONNECT_TIMEOUT_SECONDS,
        }
    }

    pub(super) fn detect_dimensions(model: &str) -> usize {
        if model.contains("gemma") || model.contains("Gemma") {
            2048
        } else if model.contains("small") || model.contains("MiniLM") {
            384
        } else if model.contains("base") || model.contains("mpnet") {
            768
        } else if model.contains("large") || model.contains("ada") {
            1536
        } else {
            384
        }
    }
}

/// Read one Settings value, logging a failure instead of dropping it silently.
fn read_setting(
    config_manager: &crate::config::ConfigManager,
    bot_id: &uuid::Uuid,
    key: &str,
) -> String {
    match config_manager.get_config(bot_id, key, Some("")) {
        Ok(value) => value,
        Err(err) => {
            log::warn!("failed to read {key} setting for bot {bot_id}: {err}");
            String::new()
        }
    }
}
