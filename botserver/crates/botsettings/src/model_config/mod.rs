//! Settings > Model — read, switch and test the LLM configuration (#2561).
//!
//! Admin-only. The API key is stored in Vault; never echoed on read.
//! `test` sends one tiny fixed-prompt request with a short timeout.

use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::Json,
    routing::{get, post, put},
    Router,
};
use botsecurity::auth::AuthenticatedUser;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

use botcore::config::{ConfigManager, ModelSettings};
use botcore::shared::state::AppState;
use botcoresecrets::SecretsManager;

use super::on_device_ai::catalog as local_catalog;
use super::on_device_ai::hardware as local_hardware;

// Config keys are optional: an unreadable key is treated as "not configured"
// and the failure is logged rather than silently becoming an empty string.
fn config_value(cfg: &ConfigManager, key: &str) -> String {
    match cfg.get_config(&uuid::Uuid::nil(), key, Some("")) {
        Ok(value) => value,
        Err(err) => { log::warn!("failed to read {key} config: {err}"); String::new() }
    }
}

// ── types ────────────────────────────────────────────────────────────────

type ApiResult = Result<Json<Value>, (StatusCode, Json<Value>)>;

fn api_error(status: StatusCode, code: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": code })))
}

/// The modes the Settings UI can switch between.  `claude-code` and
/// `chatgpt-plan` are excluded: they need the agent workspace, which this
/// edition does not compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ModelMode {
    Local,
    OwnKey,
    Free,
}

impl ModelMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::OwnKey => "own_key",
            Self::Free => "free",
        }
    }
}

/// Infer the current mode from the stored endpoint URL.
pub(crate) fn infer_mode(url: &str, model: &str) -> ModelMode {
    if url.trim().is_empty() && model.trim().is_empty() {
        return ModelMode::Free;
    }
    if is_loopback(url) {
        return ModelMode::Local;
    }
    if is_free_endpoint(url) {
        return ModelMode::Free;
    }
    ModelMode::OwnKey
}

fn is_loopback(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    low.contains("localhost") || low.contains("127.0.0.1") || low.contains("[::1]")
}

/// The keyless free-tier endpoint shipped in the wizard defaults.
pub const FREE_ENDPOINT: &str = "https://api.kilo.ai/api/gateway/chat/completions";
pub const FREE_MODEL: &str = "nvidia/nemotron-3-ultra-550b-a55b:free";
pub const FREE_PROVIDER: &str = "kilo";

pub fn is_free_endpoint(url: &str) -> bool {
    url.trim()
        .to_ascii_lowercase()
        .starts_with("https://api.kilo.ai/")
}

// ── auth ─────────────────────────────────────────────────────────────────

/// Same gate as the on-device AI page: admin, super-admin, or the single
/// desktop-local owner.
fn require_admin(user: &AuthenticatedUser) -> Result<(), (StatusCode, Json<Value>)> {
    let local_owner = user.metadata.contains_key("desktop_local");
    if user.is_admin() || user.is_super_admin() || local_owner {
        return Ok(());
    }
    Err(api_error(StatusCode::FORBIDDEN, "admin_required"))
}

// ── Vault path constant ──────────────────────────────────────────────────

const CENTRAL_LLM_PATH: &str = "gbo/llm";

/// Which Vault scope Settings → Model reads and writes for this caller.
///
/// The global `gbo/llm` secret belongs to the platform/operator and is only
/// accessible to platform-entitled organizations (Private Cloud / platform
/// contract) or single-tenant admins. Other tenant admins get their own
/// `gbo/org/<org>/llm` secret, so one tenant can never read, overwrite or
/// spend another tenant's credentials (#4648).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LlmConfigScope {
    Platform,
    Tenant { org_id: uuid::Uuid, path: String },
}

pub(crate) fn scope_for_caller(
    local_owner: bool,
    is_admin: bool,
    is_super_admin: bool,
    org_id: Option<uuid::Uuid>,
    org_entitled: bool,
) -> Option<LlmConfigScope> {
    if !(local_owner || is_admin || is_super_admin) {
        return None;
    }
    let privileged = local_owner || is_super_admin || (is_admin && org_id.is_none());
    if privileged {
        return Some(LlmConfigScope::Platform);
    }
    match org_id.filter(|id| !id.is_nil()) {
        Some(org_id) if org_entitled => Some(LlmConfigScope::Platform),
        Some(org_id) => Some(LlmConfigScope::Tenant {
            org_id,
            path: format!("gbo/org/{org_id}/llm"),
        }),
        None => Some(LlmConfigScope::Platform),
    }
}

pub(crate) fn config_scope(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
) -> Result<LlmConfigScope, (StatusCode, Json<Value>)> {
    require_admin(user)?;
    let org_id = user.organization_id.filter(|id| !id.is_nil());
    let org_entitled = org_id
        .map(|org| ConfigManager::new(state.conn.clone()).platform_llm_entitled_org(&org))
        .unwrap_or(false);
    scope_for_caller(
        user.metadata.contains_key("desktop_local"),
        user.is_admin(),
        user.is_super_admin(),
        user.organization_id,
        org_entitled,
    )
    .ok_or_else(|| api_error(StatusCode::FORBIDDEN, "admin_required"))
}

/// Accounts and global provider-account secrets are platform-only.
pub(crate) fn require_platform_scope(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
) -> Result<LlmConfigScope, (StatusCode, Json<Value>)> {
    let scope = config_scope(state, user)?;
    match scope {
        LlmConfigScope::Platform => Ok(scope),
        LlmConfigScope::Tenant { .. } => Err(api_error(
            StatusCode::FORBIDDEN,
            "platform_model_admin_required",
        )),
    }
}

pub(crate) async fn scoped_model_settings(scope: &LlmConfigScope) -> ModelSettings {
    match scope {
        LlmConfigScope::Platform => ModelSettings::load(),
        LlmConfigScope::Tenant { path, .. } => match SecretsManager::get_clone() {
            Ok(secrets) => secrets
                .get_secret(path)
                .await
                .map(|map| ModelSettings::from_secret(&map))
                .unwrap_or_default(),
            Err(_) => ModelSettings::default(),
        },
    }
}

// ── GET /api/llm/config — current model configuration ────────────────────

async fn handle_get_config(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> ApiResult {
    let config_scope = config_scope(&state, &user)?;

    let (url, model, key, provider) = match &config_scope {
        LlmConfigScope::Platform => {
            let cfg = ConfigManager::new(state.conn.clone());
            (
                config_value(&cfg, "llm-url"),
                config_value(&cfg, "llm-model"),
                config_value(&cfg, "llm-key"),
                config_value(&cfg, "llm-provider"),
            )
        }
        LlmConfigScope::Tenant { .. } => {
            let settings = scoped_model_settings(&config_scope).await;
            (settings.url, settings.model, settings.key, settings.provider)
        }
    };

    let mode = infer_mode(&url, &model);
    let (host, endpoint_scope) = crate::model_config::destination::describe(&url);
    let runtime = local_runtime::runtime_status().await;

    let active_local_model = if mode == ModelMode::Local {
        let bare = super::on_device_ai::vault_store::bare_name(&model);
        if bare.is_empty() { None } else { Some(bare.to_string()) }
    } else {
        None
    };

    // Probe the actual running runtime to report what model it really has.
    let runtime_probe = super::on_device_ai::runtime_ctl::probe().await;

    let inconsistent = write_sets::is_inconsistent(&url, &model);
    let has_account_key = if matches!(&config_scope, LlmConfigScope::Platform) {
        accounts::has_key_for(&url, if provider.is_empty() { None } else { Some(&provider) }).await
    } else {
        false
    };

    let mut resp = json!({
        "mode": mode.as_str(),
        "provider": provider,
        "endpoint": url,
        "endpoint_host": host,
        "endpoint_scope": endpoint_scope.as_str(),
        "model": model,
        "has_key": !key.trim().is_empty(),
        "has_account_key": has_account_key,
        "key_hint": write_sets::key_hint(&key),
        "local_runtime": {
            "installed": runtime.installed,
            "runtime_reachable": runtime_probe.reachable,
            "running": runtime_probe.reachable,
            "loaded_model": if runtime_probe.loaded_model.is_empty() { serde_json::Value::Null } else { serde_json::json!(runtime_probe.loaded_model) },
            "active_model": active_local_model,
            "last_failure": super::on_device_ai::runtime_ctl::last_failure()
                .map(|(model, code)| json!({ "model": model, "code": code })),
            "installing": runtime.installing,
            "install_job": runtime.install_job,
            "install_info": runtime.install_info,
            "build": runtime.build,
            "available_build": runtime.available_build,
            "update_available": runtime.update_available,
        },
    });
    if inconsistent {
        resp["inconsistent"] = json!(true);
    }

    Ok(Json(resp))
}

// ── PUT /api/llm/config — switch the model configuration ─────────────────

#[derive(Deserialize)]
struct SwitchRequest {
    mode: ModelMode,
    /// Required for `own_key`; ignored for `local` and `free`.
    endpoint: Option<String>,
    /// Required for `own_key`; optional for `free` (has a default).
    model: Option<String>,
    /// The API key. Required for `own_key` when the endpoint needs one.
    /// Never echoed back.
    api_key: Option<String>,
    /// Provider hint (e.g. "openai"); auto-detected from the URL when absent.
    provider: Option<String>,
    /// For `local` mode: which downloaded model file to activate.
    local_model_id: Option<String>,
    /// For `local` mode: optional performance profile.
    local_profile: Option<String>,
}

async fn handle_put_config(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<SwitchRequest>,
) -> ApiResult {
    let config_scope = config_scope(&state, &user)?;

    let secrets = SecretsManager::get_clone()
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_unavailable"))?;
    if !secrets.is_enabled() {
        return Err(api_error(StatusCode::SERVICE_UNAVAILABLE, "vault_not_enabled"));
    }

    let scope_path = match &config_scope {
        LlmConfigScope::Platform => CENTRAL_LLM_PATH.to_string(),
        LlmConfigScope::Tenant { path, .. } => path.clone(),
    };
    let existing: HashMap<String, String> = secrets.get_secret(&scope_path).await
        .unwrap_or_else(|err| { log::warn!("LLM config unreadable at {scope_path}: {err}"); HashMap::new() });

    // ── build the write-sets::Target and validate mode-specific fields ──
    let target = match req.mode {
        ModelMode::Local => {
            if matches!(&config_scope, LlmConfigScope::Tenant { .. }) {
                return Err(api_error(StatusCode::FORBIDDEN, "local_model_platform_only"));
            }
            let runtime = local_runtime::runtime_status().await;
            if !runtime.installed {
                return Err(api_error(StatusCode::CONFLICT, "runtime_not_installed"));
            }
            let model_id = req.local_model_id.as_deref().unwrap_or("");
            if model_id.is_empty() {
                return Err(api_error(StatusCode::BAD_REQUEST, "local_model_id_required"));
            }
            let spec = local_catalog::find(model_id)
                .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "model_not_found"))?;
            let dir = local_hardware::models_dir();
            if !spec.server_only && !dir.join(spec.file).exists() {
                return Err(api_error(StatusCode::CONFLICT, "model_not_downloaded"));
            }
            // Write optional profile settings (ctx-size, gpu-layers).
            if let Some(prof_id) = req.local_profile.as_deref() {
                let profile = local_catalog::find_profile(prof_id)
                    .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "unknown_profile"))?;
                super::on_device_ai::vault_store::save_profile(&state, profile)
                    .map_err(|reason| {
                        log::error!("[model_config] profile write failed: {reason}");
                        api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_write_failed")
                    })?;
            }
            write_sets::Target::Local { file: spec.file.to_string() }
        }
        ModelMode::OwnKey => {
            let endpoint = req.endpoint.as_deref().unwrap_or("").trim().to_string();
            let model = req.model.as_deref().unwrap_or("").trim().to_string();
            if endpoint.is_empty() {
                return Err(api_error(StatusCode::BAD_REQUEST, "endpoint_required"));
            }
            if model.is_empty() {
                return Err(api_error(StatusCode::BAD_REQUEST, "model_required"));
            }
            if reqwest::Url::parse(&endpoint).is_err() {
                return Err(api_error(StatusCode::BAD_REQUEST, "invalid_endpoint_url"));
            }
            // Reuse a saved key only within the same scope: same-host keeps
            // the stored key via write_sets::compute; a new host may use a
            // platform provider account only in the platform scope.
            let typed_key = req.api_key.as_deref().map(str::trim)
                .filter(|key| !key.is_empty()).map(str::to_string);
            let old_url = existing.get("url").map(String::as_str).unwrap_or("");
            let key = match typed_key {
                Some(key) => Some(key),
                None if write_sets::same_host(old_url, &endpoint) => None,
                None if matches!(&config_scope, LlmConfigScope::Platform) => {
                    accounts::key_for_host_or_provider(&endpoint, req.provider.as_deref()).await
                }
                None => None,
            };
            write_sets::Target::OwnKey {
                endpoint,
                model,
                key,
                provider: req.provider.clone(),
            }
        }
        ModelMode::Free => write_sets::Target::Free,
    };

    // ── compute and persist the maps through the single pure function ───
    let nil = uuid::Uuid::nil();
    let bot_path = format!("gbo/{nil}/{nil}/{nil}");
    let per_bot: HashMap<String, String> = if matches!(&config_scope, LlmConfigScope::Platform) {
        secrets.get_secret(&bot_path).await
            .unwrap_or_else(|err| { log::warn!("per-bot LLM config unreadable: {err}"); HashMap::new() })
    } else {
        HashMap::new()
    };

    let (new_central, new_per_bot) = write_sets::compute(&existing, &per_bot, &target);

    // ── Step 1: for local mode, ensure the runtime FIRST ───────────────
    // If the runtime fails, nothing is persisted and the previous mode stays.
    let mut runtime_restarted = false;
    if req.mode == ModelMode::Local {
        let config_mgr = ConfigManager::new(state.conn.clone());
        let gpu_layers = config_value(&config_mgr, "llm-server-gpu-layers");
        let ctx_size = config_value(&config_mgr, "llm-server-ctx-size");
        let model_file = new_central.get("model").cloned().unwrap_or_else(String::new);

        if let Err(code) = ensure_engine().await {
            log::error!("[model_config] local engine not available: {code}");
            return Err(api_error(StatusCode::INTERNAL_SERVER_ERROR, code));
        }
        use super::on_device_ai::runtime_ctl;
        let result =
            match runtime_ctl::desired_from_config(&model_file, &gpu_layers, &ctx_size) {
                Some(desired) => runtime_ctl::ensure_or_restore(&desired).await,
                None => runtime_ctl::EnsureOutcome::Failed(
                    "Model file not found on disk.".to_string(),
                ),
            };

        if let Some(reason) = result.error_message() {
            log::error!("[model_config] runtime ensure failed: {reason}");
            return Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                runtime_ctl::failure_code(reason),
            ));
        }
        runtime_restarted = matches!(result, runtime_ctl::EnsureOutcome::Started);
    }

    // ── Step 2: runtime healthy (or not local) -- persist the choice ───
    match &config_scope {
        LlmConfigScope::Platform => {
            secrets
                .put_secret(CENTRAL_LLM_PATH, new_central.clone())
                .await
                .map_err(|e| {
                    log::error!("[model_config] vault write failed at {scope_path}: {e}");
                    api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_write_failed")
                })?;
        }
        LlmConfigScope::Tenant { path, .. } => {
            secrets
                .put_secret(path, new_central.clone())
                .await
                .map_err(|e| {
                    log::error!("[model_config] tenant vault write failed at {path}: {e}");
                    api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_write_failed")
                })?;
        }
    }
    if matches!(&config_scope, LlmConfigScope::Platform) {
        secrets
            .put_secret(&bot_path, new_per_bot)
            .await
            .map_err(|e| {
                log::error!("[model_config] per-bot vault write failed: {e}");
                api_error(StatusCode::INTERNAL_SERVER_ERROR, "vault_write_failed")
            })?;
        // A hosted choice frees the card the local model held.
        super::on_device_ai::runtime_release::release_in_background(ConfigManager::new(state.conn.clone()), &new_central);
    }

    // ── Step 3: hot-swap the running provider (platform scope only) ────
    let swap_url = new_central.get("url").cloned().unwrap_or_else(String::new);
    let swap_model = new_central.get("model").cloned();
    let swapped = if matches!(&config_scope, LlmConfigScope::Platform) {
        let swap: Option<std::sync::Arc<super::on_device_ai::LlmHotSwap>> =
            state.extensions.get::<super::on_device_ai::LlmHotSwap>().await;
        if let Some(swap) = swap {
            (swap.apply)(swap_url, swap_model).await;
            true
        } else {
            false
        }
    } else {
        false
    };
    Ok(Json(json!({
        "ok": true,
        "mode": req.mode.as_str(),
        "scope": match &config_scope { LlmConfigScope::Platform => "platform", LlmConfigScope::Tenant { .. } => "tenant" },
        "effective_on_next_turn": true,
        "restart_required": !swapped && matches!(&config_scope, LlmConfigScope::Platform),
        "provider_swapped": swapped,
        "runtime_restarted": runtime_restarted,
    })))
}

mod test_endpoint;
pub mod accounts;
pub mod agent_models;
mod engine_install;
mod engine_ready;
mod engine_update;
mod install_job;
mod local_runtime;
pub(crate) use engine_ready::{ensure_engine, prepare_engine};
pub(crate) mod write_sets;

// ── GET /api/llm/config/modes — available modes for the edition ──────────

async fn handle_modes(
    Extension(user): Extension<AuthenticatedUser>,
) -> ApiResult {
    require_admin(&user)?;

    let hardware = local_hardware::probe();
    let models_dir = local_hardware::models_dir();
    let has_local_models = models_dir.exists()
        && std::fs::read_dir(&models_dir)
            .map(|mut d| d.any(|e| {
                e.ok()
                    .map(|e| e.path().extension().and_then(|x| x.to_str()) == Some("gguf"))
                    .unwrap_or(false)
            }))
            .unwrap_or(false);
    let runtime = local_runtime::runtime_status().await;

    Ok(Json(json!({
        "modes": [
            {
                "id": "local",
                "available": true,
                "runtime_installed": runtime.installed,
                "runtime_reachable": runtime.runtime_reachable,
                "has_downloaded_models": has_local_models,
                "hardware": {
                    "device": hardware.device,
                    "vram_gb": hardware.vram_gb,
                    "vram_free_gb": hardware.vram_free_gb,
                    "driver": hardware.driver,
                    "cuda_usable": hardware.cuda_usable,
                    "ram_gb": hardware.ram_gb,
                    "backend": hardware.backend,
                },
                "install_info": runtime.install_info,
                "note": if !runtime.installed {
                    "The inference engine is not installed. Install it first."
                } else if hardware.vram_gb == 0 {
                    "No GPU detected; the model will run on CPU (slower)."
                } else {
                    ""
                },
            },
            {
                "id": "own_key",
                "available": true,
                "note": "Connect to any OpenAI-compatible endpoint.",
            },
            {
                "id": "free",
                "available": true,
                "note": "Keyless hosted model; lower rate limits.",
            },
        ],
    })))
}

// ── routes ───────────────────────────────────────────────────────────────

pub fn configure_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/llm/config", get(handle_get_config))
        .route("/api/llm/config", put(handle_put_config))
        .route("/api/llm/config/test", post(test_endpoint::handle_test))
        .route("/api/llm/config/modes", get(handle_modes))
        .route("/api/llm/runtime/status", get(local_runtime::handle_status))
        .route("/api/llm/runtime/install", post(local_runtime::handle_install))
        .route("/api/llm/runtime/verify", post(local_runtime::handle_verify))
        .route("/api/llm/runtime/jobs/:id", get(local_runtime::handle_job_status))
        .merge(accounts::configure_routes())
}

pub(crate) mod destination;

// ── tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_mode_classifies_correctly() {
        assert_eq!(infer_mode("http://localhost:8081/v1/chat/completions", "model.gguf"), ModelMode::Local);
        assert_eq!(infer_mode("http://127.0.0.1:8081/v1", "m"), ModelMode::Local);
        assert_eq!(infer_mode(FREE_ENDPOINT, FREE_MODEL), ModelMode::Free);
        assert_eq!(infer_mode("https://api.kilo.ai/other", "x"), ModelMode::Free);
        assert_eq!(infer_mode("https://api.openai.com/v1/chat/completions", "gpt-4o"), ModelMode::OwnKey);
        assert_eq!(infer_mode("", ""), ModelMode::Free);
    }

    #[test]
    fn free_endpoint_detected() {
        assert!(is_free_endpoint(FREE_ENDPOINT));
        assert!(is_free_endpoint("https://api.kilo.ai/something"));
        assert!(!is_free_endpoint("https://api.openai.com/v1"));
    }

    #[test]
    fn non_entitled_tenant_admin_gets_tenant_scope_not_platform() {
        let org = uuid::Uuid::new_v4();
        let scope = scope_for_caller(false, true, false, Some(org), false).expect("admin allowed");
        assert_eq!(
            scope,
            LlmConfigScope::Tenant { org_id: org, path: format!("gbo/org/{org}/llm") }
        );
    }

    #[test]
    fn platform_entitled_or_privileged_admin_gets_platform_scope() {
        let org = uuid::Uuid::new_v4();
        assert_eq!(
            scope_for_caller(false, true, false, Some(org), true),
            Some(LlmConfigScope::Platform)
        );
        assert_eq!(
            scope_for_caller(false, true, false, None, false),
            Some(LlmConfigScope::Platform)
        );
        assert_eq!(
            scope_for_caller(true, false, false, Some(org), false),
            Some(LlmConfigScope::Platform)
        );
        assert_eq!(
            scope_for_caller(false, true, true, Some(org), false),
            Some(LlmConfigScope::Platform)
        );
        assert_eq!(scope_for_caller(false, false, false, Some(org), false), None);
    }
}
