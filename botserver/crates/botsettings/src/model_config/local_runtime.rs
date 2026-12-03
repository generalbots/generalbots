//! Local inference runtime: install, update, status (#2561).
//!
//! The `llm` component (llama.cpp) is installed by the package manager the same
//! way the wizard does it.  The endpoints here let a Settings panel install it
//! without re-running the wizard, and replace an installed engine with the
//! build this version pins (see `engine_update`). The job those endpoints
//! report lives in `install_job`.

use axum::{extract::{Extension, Path, State}, http::StatusCode, response::Json};
use botcore::config::ConfigManager;
use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;
use serde::Serialize;
use serde_json::json;
use std::sync::Arc;

use super::install_job::{
    current_install_job, new_job, run_install, JobSnapshot, INSTALL_JOB, STATE_RUNNING,
};
use super::{api_error, engine_update, require_admin, local_hardware, ApiResult};

// ── runtime status ───────────────────────────────────────────────────────

#[derive(Serialize)]
pub(super) struct RuntimeStatus {
    /// The llama-server binary exists on disk.
    pub installed: bool,
    /// The chat-completions port (8081) answers TCP.
    pub runtime_reachable: bool,
    /// A download/install job is running right now.
    pub installing: bool,
    /// Progress of the running install job, if any.
    pub install_job: Option<JobSnapshot>,
    /// Human-readable reason when the install would fail immediately.
    pub install_blocked: Option<String>,
    /// What would be installed: the download source and estimated size.
    pub install_info: InstallInfo,
    /// The llama.cpp build installed, when it was recorded at install time.
    pub build: Option<String>,
    /// The build this version of the product installs.
    pub available_build: Option<String>,
    /// An engine is installed and it is not `available_build`, or it is
    /// damaged.
    pub update_available: bool,
    /// The last start found the engine files changed since the install.
    pub engine_damaged: bool,
}

#[derive(Serialize)]
pub(super) struct InstallInfo {
    /// Display name of the runtime component.
    pub component: &'static str,
    /// Where the archive would be downloaded from (empty when bundled).
    pub download_host: &'static str,
    /// Approximate download size in bytes (0 when bundled/unknown).
    pub download_size_bytes: u64,
}

pub(super) async fn runtime_status() -> RuntimeStatus {
    let installed = engine_update::server_binary().is_some();

    let reachable = crate::on_device_ai::runtime_ctl::port_open().await;

    let (installing, install_job) = current_install_job();

    let install_blocked = if installing {
        Some("An install is already running.".to_string())
    } else if installed {
        None
    } else {
        // Check disk space.
        let dir = local_hardware::models_dir();
        if let Some(free) = local_hardware::free_bytes_for(&dir) {
            // llama-server archive is ~100 MB; require at least 500 MB.
            if free < 500_000_000 {
                Some("Insufficient disk space (need at least 500 MB).".to_string())
            } else {
                None
            }
        } else {
            None
        }
    };

    RuntimeStatus {
        installed,
        runtime_reachable: reachable,
        installing,
        install_job,
        install_blocked,
        install_info: InstallInfo {
            component: "llama.cpp (inference engine)",
            download_host: "github.com",
            download_size_bytes: engine_update::download_bytes(),
        },
        build: engine_update::installed_build(),
        available_build: engine_update::available_build(),
        update_available: engine_update::update_available(),
        engine_damaged: installed && crate::on_device_ai::engine_integrity::damaged(),
    }
}

// ── POST /api/llm/runtime/install ────────────────────────────────────────

/// Installs the engine, or replaces an installed one that is not the pinned
/// build. An engine that is already the pinned build is refused.
pub(super) async fn handle_install(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> ApiResult {
    require_admin(&user)?;

    let update = engine_update::server_binary().is_some();
    if update && !engine_update::update_available() {
        return Err(api_error(StatusCode::CONFLICT, "already_installed"));
    }
    // Refuse if a job is already running.
    {
        let guard = INSTALL_JOB.lock().map_err(|_| {
            api_error(StatusCode::INTERNAL_SERVER_ERROR, "lock_failed")
        })?;
        if let Some(job) = guard.as_ref() {
            if job.state() == STATE_RUNNING {
                return Ok(Json(json!({ "job_id": job.id, "already_running": true })));
            }
        }
    }

    let job = new_job(update);
    let id = job.id.clone();

    {
        let mut guard = INSTALL_JOB.lock().map_err(|_| {
            api_error(StatusCode::INTERNAL_SERVER_ERROR, "lock_failed")
        })?;
        *guard = Some(Arc::clone(&job));
    }

    // What a restart of the running model needs, read before the job starts.
    let config = ConfigManager::new(state.conn.clone());
    let nil = uuid::Uuid::nil();
    let gpu_layers = config.get_config(&nil, "llm-server-gpu-layers", Some("")).unwrap_or_else(|err| {
        log::warn!("failed to read llm-server-gpu-layers config: {err}");
        String::new()
    });
    let ctx_size = config.get_config(&nil, "llm-server-ctx-size", Some("")).unwrap_or_else(|err| {
        log::warn!("failed to read llm-server-ctx-size config: {err}");
        String::new()
    });

    tokio::spawn(async move {
        run_install(job, gpu_layers, ctx_size).await;
    });

    Ok(Json(json!({ "job_id": id, "update": update })))
}

// ── GET /api/llm/runtime/status ──────────────────────────────────────────

pub(super) async fn handle_status(
    Extension(user): Extension<AuthenticatedUser>,
) -> ApiResult {
    require_admin(&user)?;
    let status = runtime_status().await;
    Ok(Json(json!(status)))
}

// ── POST /api/llm/runtime/verify ─────────────────────────────────────────

/// Re-hashes the installed engine against the record written at install time.
/// The answer carries the same `engine_integrity_failed` code a refused start
/// gets, so Settings can show the result and offer the reinstall (#3087).
pub(super) async fn handle_verify(
    Extension(user): Extension<AuthenticatedUser>,
) -> ApiResult {
    require_admin(&user)?;

    let dir = engine_update::engine_dir();
    if engine_update::server_binary_in(&dir).is_none() {
        return Ok(Json(json!({
            "installed": false,
            "intact": false,
            "recorded": false,
            "code": "",
            "reason": "",
        })));
    }
    // Hashing hundreds of megabytes must not hold the async runtime.
    let verdict = tokio::task::spawn_blocking(move || {
        crate::on_device_ai::engine_integrity::verify(&dir)
    })
    .await
    .map_err(|err| {
        log::error!("[model_config] engine verification task failed: {err}");
        api_error(StatusCode::INTERNAL_SERVER_ERROR, "verify_failed")
    })?;

    match verdict {
        Ok(crate::on_device_ai::engine_integrity::Verdict::Recorded) => Ok(Json(json!({
            "installed": true,
            "intact": true,
            "recorded": true,
            "code": "",
            "reason": "",
        }))),
        Ok(_) => Ok(Json(json!({
            "installed": true,
            "intact": true,
            "recorded": false,
            "code": "",
            "reason": "",
        }))),
        Err(reason) => {
            log::warn!("[model_config] engine verification failed: {reason}");
            Ok(Json(json!({
                "installed": true,
                "intact": false,
                "recorded": false,
                "code": crate::on_device_ai::engine_integrity::CODE_ENGINE_INTEGRITY,
                "reason": reason,
            })))
        }
    }
}

// ── GET /api/llm/runtime/jobs/:id ────────────────────────────────────────

pub(super) async fn handle_job_status(
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> ApiResult {
    require_admin(&user)?;
    let guard = INSTALL_JOB.lock().map_err(|_| {
        api_error(StatusCode::INTERNAL_SERVER_ERROR, "lock_failed")
    })?;
    match guard.as_ref() {
        Some(job) if job.id == id => Ok(Json(json!(job.snapshot()))),
        _ => Err(api_error(StatusCode::NOT_FOUND, "job_not_found")),
    }
}
