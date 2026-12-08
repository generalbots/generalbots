//! llm_setup - extracted from bootstrap.rs

use botcore::config::ConfigManager;
use log::info;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) fn init_llm_provider(
    config_manager: &ConfigManager,
    default_bot_id: &str,
    dynamic_llm_provider: Arc<crate::llm::dynamic_provider::DynamicLLMProvider>,
    pool: &botcore::shared::utils::DbPool,
    redis_client: Option<Arc<redis::Client>>,
) -> Arc<dyn crate::llm::traits::LLMProvider> {
    use crate::llm::cache::{
        CacheConfig, CachedLLMProvider, EmbeddingService, LocalEmbeddingService,
    };

    if let Some(ref cache) = redis_client {
        let bot_id = Uuid::parse_str(default_bot_id).map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        );
        // #3238 — the embedding request follows Settings → Model: endpoint,
        // credential, vector size and limits are derived from the selected
        // engine, and only the model name can differ. Reading the retired
        // `embedding-url`/`-key` rows here made the semantic cache use a
        // second, invisible endpoint.
        let embedding = botcore::kb::EmbeddingConfig::from_bot_config(pool, &bot_id);
        let semantic_cache_enabled = config_manager
            .get_config(&bot_id, "llm-cache-semantic", Some("false"))
            .unwrap_or_else(|_| "false".to_string())
            .to_lowercase()
            == "true";

        let similarity_threshold = config_manager
            .get_config(&bot_id, "llm-cache-threshold", Some("0.85"))
            .unwrap_or_else(|_| "0.85".to_string())
            .parse::<f32>()
            .unwrap_or(0.85);

        info!(
            "Embedding endpoint: {}",
            if embedding.embedding_url.is_empty() {
                "hash fallback"
            } else {
                &embedding.embedding_url
            }
        );
        info!("Embedding Model: {}", embedding.embedding_model);
        info!(
            "Embedding Key: {}",
            if embedding.embedding_key.is_some() {
                "configured"
            } else {
                "not set"
            }
        );
        info!("Semantic Cache Enabled: {}", semantic_cache_enabled);
        info!("Cache Similarity Threshold: {}", similarity_threshold);

        let embedding_service = if semantic_cache_enabled {
            Some(Arc::new(LocalEmbeddingService::new(
                embedding.embedding_url.clone(),
                embedding.embedding_model.clone(),
                embedding.embedding_key.clone(),
            )) as Arc<dyn EmbeddingService>)
        } else {
            None
        };

        let cache_config = CacheConfig {
            ttl: 3600,
            semantic_matching: semantic_cache_enabled,
            similarity_threshold,
            max_similarity_checks: 100,
            key_prefix: "llm_cache".to_string(),
        };

        Arc::new(CachedLLMProvider::with_db_pool(
            dynamic_llm_provider.clone() as Arc<dyn crate::llm::traits::LLMProvider>,
            cache.clone(),
            cache_config,
            embedding_service,
            pool.clone(),
        ))
    } else {
        dynamic_llm_provider.clone() as Arc<dyn crate::llm::traits::LLMProvider>
    }
}
