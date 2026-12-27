//! Memory OS hook (issue #1178): recall injection before LLM calls and
//! post-turn extraction. No-ops when the `memory-os` feature is disabled
//! or the service was never initialized, preserving legacy behavior.
use botcore::config::ConfigManager;
use botcore::shared::state::AppState;
use botlib::traits::LLMProvider;
use diesel::{OptionalExtension, RunQueryDsl};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use uuid::Uuid;

static SERVICE: OnceLock<Arc<botmemory::MemoryService>> = OnceLock::new();

const LLM_BUDGET_SECS: u64 = 60;

pub fn init(pool: botmemory::DbPool) -> bool {
    let llm = llm_from_pool(pool.clone(), None);
    init_with(Arc::new(botmemory::MemoryService::new(pool, llm)))
}

/// Builds the memory service from the running server state and installs it as
/// the shared hook service. The extraction LLM resolves the deployment/bot
/// model configuration (falling back to the server's global provider) instead
/// of the old inert stub.
pub fn init_from_state(state: &Arc<AppState>) -> Arc<botmemory::MemoryService> {
    #[cfg(feature = "sampledata")]
    seed_sample_if_enabled(&state.conn);
    let service = Arc::new(botmemory::MemoryService::new(
        state.conn.clone(),
        llm_from_pool(state.conn.clone(), state.llm_provider.clone()),
    ));
    if !init_with(service.clone()) {
        log::warn!("memory service already initialized; mounting a fresh instance for routes");
    }
    service
}

/// Registers an already-built service so router state and hooks share it.
pub fn init_with(service: Arc<botmemory::MemoryService>) -> bool {
    SERVICE.set(service).is_ok()
}

fn service() -> Option<&'static Arc<botmemory::MemoryService>> {
    SERVICE.get()
}

#[cfg(feature = "sampledata")]
fn seed_sample_if_enabled(pool: &botmemory::DbPool) {
    if !botlib::dev_env_present!("GB_ALLOW_SAMPLEDATA") {
        return;
    }
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("memory sample seed pool: {error}");
            return;
        }
    };
    match botmemory::seed::seed_sample(&mut conn) {
        Ok(report)
            if report.memories_inserted > 0 || report.preferences_inserted > 0 =>
        {
            log::info!(
                "memory: sample fixture seeded ({} memories, {} chat preference note)",
                report.memories_inserted,
                report.preferences_inserted
            );
        }
        Ok(_) => {}
        Err(error) => log::warn!("memory: sample fixture skipped: {error}"),
    }
}

fn llm_from_pool(
    pool: botmemory::DbPool,
    fallback: Option<Arc<dyn LLMProvider>>,
) -> botmemory::LlmFn {
    Arc::new(move |system: &str, user: &str, params: &str| {
        generate_memory_llm(&pool, fallback.as_ref(), system, user, params)
    })
}

fn config_value(cfg: &ConfigManager, bot_id: &Uuid, key: &str) -> String {
    match cfg.get_config(bot_id, key, Some("")) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("memory LLM config `{key}` unavailable: {error}");
            String::new()
        }
    }
}

fn compose_prompt(system: &str, user: &str, params: &str) -> String {
    let mut prompt = format!("{system}\n\n{user}");
    let extra = params.trim();
    if !extra.is_empty() && extra != "{}" {
        prompt.push_str("\n\n");
        prompt.push_str(extra);
    }
    prompt
}

fn generate_memory_llm(
    pool: &botmemory::DbPool,
    fallback: Option<&Arc<dyn LLMProvider>>,
    system: &str,
    user: &str,
    params: &str,
) -> Result<String, String> {
    let cfg = ConfigManager::new(pool.clone());
    let nil = Uuid::nil();
    let url = config_value(&cfg, &nil, "llm-url");
    let key = config_value(&cfg, &nil, "llm-key");
    let model = config_value(&cfg, &nil, "llm-model");
    let provider_name = config_value(&cfg, &nil, "llm-provider");
    let provider: Arc<dyn LLMProvider> = if !url.trim().is_empty() {
        let explicit = if provider_name.trim().is_empty() {
            None
        } else {
            crate::llm::provider_factory::llm_provider_type_from_name(&provider_name)
        };
        let inner = crate::llm::provider_factory::create_llm_provider_from_url(
            &url,
            if model.trim().is_empty() {
                None
            } else {
                Some(model.clone())
            },
            None,
            explicit,
        );
        Arc::new(crate::llm::BotlibLLMProviderWrapper::new(inner, model, key))
    } else {
        match fallback {
            Some(provider) => provider.clone(),
            None => return Err("no LLM provider is configured for memory extraction".to_string()),
        }
    };
    let prompt = compose_prompt(system, user, params);
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new()
        .name("memory-llm".to_string())
        .spawn(move || {
            let outcome = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime
                    .block_on(provider.generate_simple(&prompt))
                    .map_err(|error| error.to_string()),
                Err(error) => Err(format!("memory LLM runtime unavailable: {error}")),
            };
            if let Err(error) = tx.send(outcome) {
                log::debug!("memory llm: result dropped: {error}");
            }
        });
    if let Err(error) = worker {
        return Err(format!("memory LLM worker could not start: {error}"));
    }
    match rx.recv_timeout(Duration::from_secs(LLM_BUDGET_SECS)) {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(error)) => Err(error),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err(format!("memory LLM call timed out after {LLM_BUDGET_SECS}s"))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err("memory LLM worker stopped before answering".to_string())
        }
    }
}

/// Resolves the caller's workspace branch from their verified user→org→branch
/// binding. Returns `None` when no binding exists (fail closed, never a global
/// fallback).
fn branch_for_user(conn: &mut diesel::PgConnection, user_id: Uuid) -> Option<Uuid> {
    #[derive(diesel::QueryableByName)]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT b.id FROM user_organizations uo \
         JOIN branches b ON b.org_id = uo.org_id \
         WHERE uo.user_id = $1 AND b.is_active = true \
         ORDER BY uo.is_default DESC, b.created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<BranchRow>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id)
}

/// Appends a memory context system message for this user when relevant
/// memories exist. Branch-shared rows are included when the user has a
/// workspace branch binding. Best-effort: any failure is logged and ignored.
pub fn inject_recall(
    state: &Arc<AppState>,
    user_id: Uuid,
    query_hint: &str,
    messages_val: &mut serde_json::Value,
) {
    std::hint::black_box(state);
    let Some(service) = service() else { return };
    if !service.enabled {
        return;
    }
    let mut conn = match service.pool.get() {
        Ok(c) => c,
        Err(e) => {
            log::error!("memory recall pool: {e}");
            return;
        }
    };
    let branch_claim = branch_for_user(&mut conn, user_id);
    let block = botmemory::recall::recall_block(&mut conn, user_id, branch_claim, query_hint, 512);
    if block.is_empty() {
        return;
    }
    if let Some(arr) = messages_val.as_array_mut() {
        if let Some(idx) = arr.iter().position(|m| m["role"] == "system") {
            if let Some(content) = arr[idx]["content"].as_str() {
                arr[idx]["content"] = serde_json::Value::String(format!("{content}\n\n{block}"));
                return;
            }
        }
        arr.insert(0, serde_json::json!({ "role": "system", "content": block }));
    } else {
        log::warn!("memory recall: messages payload is not an array");
    }
}

/// Post-turn extraction (sampled; explicit phrasing bypasses sampling).
pub async fn extract_from_turn(
    user_id: Uuid,
    branch_id: Uuid,
    session_id: Uuid,
    user_text: &str,
    assistant_text: &str,
) {
    let Some(service) = service() else { return };
    let resolved_branch = if branch_id.is_nil() {
        let mut conn = match service.pool.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::error!("memory extraction pool: {error}");
                return;
            }
        };
        branch_for_user(&mut conn, user_id)
    } else {
        Some(branch_id)
    };
    botmemory::extract::maybe_extract(
        service,
        user_id,
        resolved_branch,
        &session_id.to_string(),
        user_text,
        assistant_text,
    )
    .await;
}
