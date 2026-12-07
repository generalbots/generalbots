//! Assembly of the attendant router (#3287).
//!
//! `make_saas_router` used to build this inline with three stubs —
//! `llm_generate` returning an empty string, `process_content` returning an
//! empty string and `config_get` returning an empty string — so every assist
//! answer came back blank. The callbacks are wired here to the pipeline the rest
//! of the server uses:
//!
//! - `llm_generate` → the deployment's [`LLMProvider`](botlib::traits::LLMProvider),
//!   called through a bounded sync bridge (the same shape as
//!   `basic/runtime_llm.rs`, minus its default-bot resolution because the
//!   assist already resolved the session's bot).
//! - `process_content` → `botllm::llm_models::get_handler`, which strips
//!   ` thinking…</think>` before the JSON is parsed, exactly as the chat pipeline does.
//! - `config_get` → `botcore::config::ConfigManager`, so `llm-model`/`llm-key`
//!   come from the bot's own Vault path with the tenant-wide fallback.

use super::*;
use std::time::Duration;
use uuid::Uuid;

/// Budget for one assist answer. The panel waits on a click, so a stuck
/// provider must fail the request instead of the session.
const LLM_BUDGET: Duration = Duration::from_secs(90);

/// Build the attendance config from the running server and mount its router.
pub(super) fn build(app_state: &Arc<AppState>) -> Router<()> {
    attendance_router_with_state(attendance_config(app_state))
}

/// Single assembly seam: production and the route-contract test both drive this
/// function, so a route cannot be mounted in one and missing from the other.
pub(super) fn attendance_router_with_state(
    config: Arc<botattendance::AttendanceConfig>,
) -> Router<()> {
    crate::attendance::routes::configure_attendance_routes().with_state(config)
}

/// The callbacks the attendance crate needs from the server.
fn attendance_config(app_state: &Arc<AppState>) -> Arc<botattendance::AttendanceConfig> {
    Arc::new(botattendance::AttendanceConfig {
        pool: Arc::new(app_state.conn.clone()),
        master_key: botsecurity_crypto::encryption::load_master_encryption_key(),
        get_default_bot: Arc::new(|conn: &mut diesel::PgConnection| resolve_default_branch(conn)),
        llm_generate: llm_generate(app_state),
        process_content: Arc::new(|model: &str, raw: &str| {
            botllm::llm_models::get_handler(model).process_content(raw)
        }),
        config_get: config_get(app_state),
        // Sending a reply into the customer's channel, broadcasting a
        // notification and persisting a message all belong to the chat
        // pipeline; the attendant routes keep their previous behaviour until a
        // caller needs them.
        send_bot_response: None,
        broadcast_notification: None,
        save_message: None,
    })
}

/// One-shot generation through the deployment's provider.
fn llm_generate(app_state: &Arc<AppState>) -> botattendance::LlmGenerateFn {
    let provider = app_state.llm_provider.clone();
    Arc::new(
        move |prompt: &str,
              messages: &serde_json::Value,
              model: &str,
              key: &str|
              -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
            let Some(provider) = provider.clone() else {
                return Err(generation_error(
                    "no LLM provider is configured for this deployment".to_string(),
                ));
            };
            let composed = compose_prompt(prompt, messages);
            generate_blocking(provider, composed, model.to_string(), key.to_string())
                .map_err(generation_error)
        },
    )
}

/// Per-bot settings, read through the same resolver the chat pipeline uses.
fn config_get(app_state: &Arc<AppState>) -> botattendance::ConfigGetFn {
    let pool = app_state.conn.clone();
    Arc::new(move |bot_id: &Uuid, key: &str| {
        let manager = botcore::config::ConfigManager::new(pool.clone());
        match manager.get_config(bot_id, key, Some("")) {
            Ok(value) => value,
            Err(error) => {
                log::warn!("attendant config `{key}` for bot {bot_id}: {error}");
                String::new()
            }
        }
    })
}

fn generation_error(message: String) -> Box<dyn std::error::Error + Send + Sync> {
    message.into()
}

/// Block on one provider call from a dedicated thread, so a synchronous
/// callback never starves a Tokio worker.
fn generate_blocking(
    provider: Arc<dyn botlib::traits::LLMProvider>,
    prompt: String,
    model: String,
    key: String,
) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::Builder::new()
        .name("attendant-llm".to_string())
        .spawn(move || {
            let outcome = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime
                    .block_on(provider.generate(&prompt, &serde_json::Value::Null, &model, &key))
                    .map_err(|error| error.to_string()),
                Err(error) => Err(format!("LLM runtime unavailable: {error}")),
            };
            if let Err(error) = tx.send(outcome) {
                log::debug!("attendant llm: result dropped: {error}");
            }
        });
    if let Err(error) = worker {
        return Err(format!("LLM worker could not start: {error}"));
    }
    match rx.recv_timeout(LLM_BUDGET) {
        Ok(Ok(text)) => Ok(text),
        Ok(Err(error)) => Err(error),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(format!(
            "LLM generation timed out after {}s",
            LLM_BUDGET.as_secs()
        )),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err("LLM worker stopped before answering".to_string())
        }
    }
}

/// Providers take a single prompt: flatten the chat turns the attendance crate
/// built (system + user) into one text, keeping the fallback prompt otherwise.
fn compose_prompt(prompt: &str, messages: &serde_json::Value) -> String {
    let turns: Vec<String> = messages
        .as_array()
        .map(|turns| turns.iter().filter_map(turn_text).collect())
        .unwrap_or_default();
    if turns.is_empty() {
        prompt.to_string()
    } else {
        turns.join("\n\n")
    }
}

fn turn_text(turn: &serde_json::Value) -> Option<String> {
    let role = turn
        .get("role")
        .and_then(|role| role.as_str())
        .unwrap_or("user");
    let content = turn.get("content").and_then(|content| content.as_str())?;
    if content.trim().is_empty() {
        None
    } else {
        Some(format!("{role}: {content}"))
    }
}

#[cfg(test)]
#[path = "attendance_route_contract_tests.rs"]
mod attendance_route_contract_tests;
