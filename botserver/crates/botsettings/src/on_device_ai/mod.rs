//! Settings → On-device AI (#2109).
//!
//! Local-only model management: the catalogue is grouped by VRAM tier, each
//! row can be downloaded, activated or deleted, and the active choice is
//! persisted in Vault (`secret/gbo/llm`). No external provider keys are read
//! or written here — this page manages weights that run on the device.
//!
//! Activation writes the choice and reports `restart_required`: the local
//! engine picks the new weights up on its next start. Restarting the engine
//! in-process is out of scope for this slice.

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::Json,
    routing::{delete, get, post},
    Router,
};
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) mod catalog;
pub mod engine_guard;
pub(crate) mod engine_guard_startup;
pub mod engine_integrity;
pub(crate) mod hardware;
mod jobs;
pub mod download_lease;
pub mod launch_plan;
pub(crate) mod model_metadata;
mod start_failure;
pub mod runtime_ctl;
pub mod runtime_release;
pub mod runtime_restart;
pub mod runtime_spawn;
pub mod runtime_stop;
mod window_check;
pub(crate) mod vault_store;

use catalog::ModelSpec;

type ApiError = (StatusCode, Json<Value>);

fn error(status: StatusCode, code: &str) -> ApiError {
    (status, Json(json!({ "error": code })))
}

fn require_admin(user: &AuthenticatedUser) -> Result<(), ApiError> {
    // The single-user desktop install has one principal: the local owner.
    let local_owner = user.metadata.contains_key("desktop_local");
    if user.is_admin() || user.is_super_admin() || local_owner {
        return Ok(());
    }
    Err(error(StatusCode::FORBIDDEN, "admin_required"))
}

pub fn configure_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/llm/local/hardware", get(hardware_status))
        .route("/api/llm/local/models", get(list_models))
        .route("/api/llm/local/models/:id/download", post(start_download))
        .route("/api/llm/local/models/:id", delete(delete_model))
        .route("/api/llm/local/jobs/:id", get(job_status))
        .route("/api/llm/local/jobs/:id/cancel", post(cancel_job))
        .route("/api/llm/local/activate", post(activate))
        .route("/api/llm/local/restart", post(runtime_restart::handle))
        .route("/api/llm/local/profiles", get(list_profiles))
}

async fn hardware_status(
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let probe = hardware::probe();
    Ok(Json(json!(probe)))
}

async fn list_models(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let probe = hardware::probe();
    let configured = vault_store::active_model(&state);
    let dir = hardware::models_dir();
    let tiers: Vec<Value> = catalog::tier_groups()
        .iter()
        .map(|group| {
            let rows: Vec<Value> = group
                .models
                .iter()
                .copied()
                .map(|spec| model_row(spec, &probe, &configured, &dir))
                .collect();
            json!({ "tier_gb": group.tier_gb, "label": &group.label, "models": rows })
        })
        .collect();
    let recommended = catalog::recommended(probe.vram_gb, probe.ram_gb);
    // When the active model is not in the catalogue (removed entry, or a file
    // the person placed manually) include it as an "unlisted" entry so the UI
    // can still show and label it.
    let bare = vault_store::bare_name(&configured);
    let active_in_catalog = !bare.is_empty()
        && catalog::CATALOG.iter().any(|spec| spec.file == bare);
    let unlisted = if !bare.is_empty() && !active_in_catalog {
        let path = dir.join(bare);
        let downloaded = path.exists();
        Some(json!({
            "id": "__unlisted__",
            "name": bare,
            "params": "",
            "quant": "",
            "size_bytes": std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
            "min_vram_gb": 0,
            "repo": "",
            "file": bare,
            "status": catalog::row_status(true, downloaded, false),
            "progress": null,
            "job_id": null,
            "partial_bytes": 0,
            "active": true,
            "downloaded": downloaded,
            "fits": true,
            "fit_verdict": "comfortable",
            "checksum_pinned": false,
            "server_only": false,
            "licence": "",
            "source_host": "",
            "capabilities": ["chat"],
        }))
    } else {
        None
    };
    Ok(Json(json!({
        "hardware": &probe,
        "active_model": bare,
        "recommended": recommended.id,
        "recommended_fits": catalog::fits(recommended, probe.vram_gb, probe.ram_gb),
        "recommended_verdict": catalog::fit_verdict(recommended, probe.vram_gb, probe.ram_gb),
        "models_dir": dir.to_string_lossy(),
        "free_bytes": hardware::free_bytes_for(&dir),
        "last_launch": launch_plan::last_launch(),
        "engine_guard": engine_guard_startup::last_report(),
        "tiers": tiers,
        "unlisted": unlisted,
    })))
}

fn model_row(
    spec: &'static ModelSpec,
    probe: &hardware::Hardware,
    configured: &str,
    dir: &std::path::Path,
) -> Value {
    let active = vault_store::is_active(configured, spec);
    let downloaded = dir.join(spec.file).exists();
    let partial = std::fs::metadata(dir.join(format!("{}.part", spec.file)))
        .map(|meta| meta.len())
        .unwrap_or(0);
    let progress = jobs::progress(spec.id);
    let status = catalog::row_status(active, downloaded, progress.is_some());
    json!({
        "id": spec.id,
        "name": spec.name,
        "params": spec.params,
        "quant": spec.quant,
        "size_bytes": spec.size_bytes,
        "min_vram_gb": spec.min_vram_gb,
        "repo": spec.repo,
        "file": spec.file,
        "status": status,
        "progress": progress,
        "job_id": jobs::active_job_id(spec.id),
        "partial_bytes": partial,
        "active": active,
        "downloaded": downloaded,
        "fits": catalog::fits(spec, probe.vram_gb, probe.ram_gb),
        "fit_verdict": catalog::fit_verdict(spec, probe.vram_gb, probe.ram_gb),
        "checksum_pinned": !spec.sha256.is_empty(),
        "server_only": spec.server_only,
        "licence": spec.licence,
        "source_host": spec.source_host,
        "capabilities": catalog::capabilities(spec),
    })
}

async fn start_download(
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let spec = catalog::find(&id).ok_or_else(|| error(StatusCode::NOT_FOUND, "model_not_found"))?;
    if spec.repo.is_empty() {
        return Err(error(StatusCode::CONFLICT, "no_remote_source"));
    }
    let dir = hardware::models_dir();
    if let Some(free) = hardware::free_bytes_for(&dir) {
        let needed = spec.size_bytes.saturating_add(spec.size_bytes / 10);
        if free < needed {
            return Err(error(StatusCode::CONFLICT, "insufficient_disk"));
        }
    }
    match jobs::start(spec, &dir) {
        Ok(job_id) => {
            crate::model_config::prepare_engine();
            Ok(Json(json!({ "job_id": job_id })))
        }
        // #3165 — another replica owns this download (the claim file in the
        // models directory names it). Not an error the person caused, and not
        // a 500: the same artifact will appear when the owner finishes.
        Err(reason) if reason.starts_with("download_owned_elsewhere:") => {
            log::info!("[on_device_ai] download for {id} is owned by another replica: {reason}");
            Err(error(StatusCode::CONFLICT, "download_owned_elsewhere"))
        }
        Err(reason) => {
            log::error!("[on_device_ai] cannot start download for {id}: {reason}");
            Err(error(StatusCode::INTERNAL_SERVER_ERROR, "download_unavailable"))
        }
    }
}

async fn job_status(
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    match jobs::snapshot(&id) {
        Some(snapshot) => Ok(Json(json!(snapshot))),
        None => Err(error(StatusCode::NOT_FOUND, "job_not_found")),
    }
}

async fn cancel_job(
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    match jobs::cancel(&id) {
        Ok(()) => Ok(Json(json!({ "ok": true }))),
        Err(reason) => Err(error(StatusCode::NOT_FOUND, &reason)),
    }
}

async fn delete_model(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let spec = catalog::find(&id).ok_or_else(|| error(StatusCode::NOT_FOUND, "model_not_found"))?;
    let configured = vault_store::active_model(&state);
    if vault_store::is_active(&configured, spec) {
        return Err(error(StatusCode::CONFLICT, "active_model_cannot_be_deleted"));
    }
    let dir = hardware::models_dir();
    for path in [dir.join(spec.file), dir.join(format!("{}.part", spec.file))] {
        if path.exists() {
            if let Err(reason) = std::fs::remove_file(&path) {
                log::error!("[on_device_ai] cannot delete {}: {reason}", path.display());
                return Err(error(StatusCode::INTERNAL_SERVER_ERROR, "delete_failed"));
            }
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ActivateRequest {
    model_id: String,
    profile: Option<String>,
}

async fn activate(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<ActivateRequest>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let spec = catalog::find(&request.model_id)
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "model_not_found"))?;
    let dir = hardware::models_dir();
    if !spec.server_only && !dir.join(spec.file).exists() {
        return Err(error(StatusCode::CONFLICT, "model_not_downloaded"));
    }
    let profile = match request.profile.as_deref() {
        Some(id) => Some(
            catalog::find_profile(id)
                .ok_or_else(|| error(StatusCode::BAD_REQUEST, "unknown_profile"))?,
        ),
        None => None,
    };
    // Step 1: ensure the runtime FIRST -- before persisting the choice.
    // If the runtime fails, nothing is written and the previous mode stays.
    let config_mgr = botcore::config::ConfigManager::new(state.conn.clone());
    let nil = uuid::Uuid::nil();
    let gpu_layers = config_mgr
        .get_config(&nil, "llm-server-gpu-layers", Some(""))
        .unwrap_or_else(|err| {
            log::warn!("failed to read llm-server-gpu-layers config: {err}");
            String::new()
        });
    let ctx_size = config_mgr
        .get_config(&nil, "llm-server-ctx-size", Some(""))
        .unwrap_or_else(|err| {
            log::warn!("failed to read llm-server-ctx-size config: {err}");
            String::new()
        });

    if let Err(code) = crate::model_config::ensure_engine().await {
        log::error!("[on_device_ai] local engine not available: {code}");
        return Err(error(StatusCode::INTERNAL_SERVER_ERROR, code));
    }
    let runtime_result =
        match runtime_ctl::desired_from_config(spec.file, &gpu_layers, &ctx_size) {
            Some(desired) => runtime_ctl::ensure_or_restore(&desired).await,
            None => runtime_ctl::EnsureOutcome::Failed(
                "Model file not found on disk.".to_string(),
            ),
        };

    if let Some(reason) = runtime_result.error_message() {
        log::error!("[on_device_ai] runtime ensure failed: {reason}");
        return Err(error(
            StatusCode::INTERNAL_SERVER_ERROR,
            runtime_ctl::failure_code(reason),
        ));
    }

    // Step 2: runtime is healthy -- persist the choice.
    let url_written = vault_store::save_choice(&state, spec, profile)
        .await
        .map_err(|reason| {
            log::error!("[on_device_ai] cannot persist choice: {reason}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "vault_write_failed")
        })?;

    // Step 3: hot-swap the LLM provider.
    let swapped = hot_swap_provider(&state, spec).await;
    if !swapped {
        log::info!("[on_device_ai] provider hot-swap skipped (DynamicLLMProvider not available); restart required");
    }
    Ok(Json(json!({
        "active": spec.file,
        "profile": profile.map(|profile| profile.id),
        "restarted": matches!(runtime_result, runtime_ctl::EnsureOutcome::Started),
        "restart_required": !swapped,
        "provider_swapped": swapped,
        "url_written": url_written,
    })))
}

/// Attempt to hot-swap the LLM provider at runtime.
///
/// The swap uses `LlmHotSwap`, a type-erased callback registered by the server
/// init code in `state.extensions`. This avoids a compile-time dependency on
/// `botllm` from `botsettings`.
async fn hot_swap_provider(state: &Arc<AppState>, spec: &ModelSpec) -> bool {
    let swap: Option<Arc<LlmHotSwap>> = state.extensions.get::<LlmHotSwap>().await;
    let Some(swap) = swap else {
        return false;
    };
    let url = "http://localhost:8081/v1/chat/completions".to_string();
    let model = if spec.file.is_empty() {
        None
    } else {
        Some(spec.file.to_string())
    };
    (swap.apply)(url, model).await;
    log::info!(
        "[on_device_ai] provider hot-swapped to model {}",
        spec.file
    );
    true
}

/// Type-erased callback for swapping the LLM provider at runtime.
/// Registered once by server init; consumed by the activate endpoint.
pub struct LlmHotSwap {
    pub apply: Box<
        dyn Fn(String, Option<String>) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>
            + Send
            + Sync,
    >,
}

async fn list_profiles(
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    Ok(Json(json!(catalog::profiles())))
}
