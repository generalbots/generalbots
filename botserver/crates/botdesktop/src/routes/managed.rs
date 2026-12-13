//! `/api/desktop/managed*` — the managed virtual-desktop lifecycle (#3434).

use super::*;
use axum::extract::Path;

use crate::managed::{self, incus, CreateDesktopRequest, ManagedDesktop, PROFILES};

const DEFAULT_QUOTA: i64 = 2;

fn quota() -> i64 {
    std::env::var("GB_VDI_QUOTA")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_QUOTA)
}

fn profile_image() -> Option<String> {
    std::env::var("GB_VDI_IMAGE")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn fail(status: StatusCode, message: impl Into<String>) -> (StatusCode, Json<serde_json::Value>) {
    (
        status,
        Json(serde_json::json!({ "success": false, "error": message.into() })),
    )
}

fn ok_json(value: serde_json::Value) -> (StatusCode, Json<serde_json::Value>) {
    (StatusCode::OK, Json(serde_json::json!({ "success": true, "data": value })))
}

fn require_owner(
    user: &AuthenticatedUser,
    desktop: &ManagedDesktop,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if user.is_admin() || desktop.user_id == user.user_id {
        return Ok(());
    }
    Err(fail(
        StatusCode::FORBIDDEN,
        "this desktop belongs to another user",
    ))
}

/// `GET /api/desktop/managed/profiles`
pub async fn list_profiles(Extension(user): Extension<AuthenticatedUser>) -> impl IntoResponse {
    if let Err(status) = require_authenticated(&user) {
        return fail(status, "Authentication required");
    }
    let image = profile_image().unwrap_or_else(|| "gb-desktop-vnc".to_string());
    let profiles: Vec<serde_json::Value> = PROFILES
        .iter()
        .map(|profile| {
            serde_json::json!({
                "id": profile.id,
                "cpu": profile.cpu,
                "memory_mb": profile.memory_mb,
                "disk_gb": profile.disk_gb,
                "image": image,
                "label_key": profile.label_key,
            })
        })
        .collect();
    let incus_available = incus::available().await;
    ok_json(serde_json::json!({
        "profiles": profiles,
        "quota": quota(),
        "image": image,
        "incus_available": incus_available,
        "reason": if incus_available { serde_json::Value::Null } else { serde_json::Value::String(incus::INCUS_UNAVAILABLE.to_string()) },
    }))
}

/// `GET /api/desktop/managed`
pub async fn list_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> impl IntoResponse {
    if let Err(status) = require_authenticated(&user) {
        return fail(status, "Authentication required");
    }
    let Some(pool) = state.pool.clone() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "database is not available");
    };
    match managed::list_for_user(&pool, user.user_id, user.is_admin()) {
        Ok(items) => ok_json(serde_json::json!({
            "items": items,
            "quota": quota(),
            "incus_available": incus::available().await,
        })),
        Err(error) => {
            warn!("managed desktops: list failed: {error}");
            fail(StatusCode::INTERNAL_SERVER_ERROR, error)
        }
    }
}

/// `POST /api/desktop/managed` — creates the row immediately and provisions in
/// the background, so the wizard shows real stages instead of a dead spinner.
pub async fn create_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateDesktopRequest>,
) -> impl IntoResponse {
    if let Err(status) = require_authenticated(&user) {
        return fail(status, "Authentication required");
    }
    let Some(pool) = state.pool.clone() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "database is not available");
    };

    let name = match managed::validate_name(&req.name) {
        Ok(name) => name,
        Err(error) => return fail(StatusCode::BAD_REQUEST, error),
    };
    let profile = match managed::ResolvedProfile::resolve(&req) {
        Ok(profile) => profile,
        Err(error) => return fail(StatusCode::BAD_REQUEST, error),
    };
    if !incus::available().await {
        return fail(StatusCode::SERVICE_UNAVAILABLE, incus::INCUS_UNAVAILABLE);
    }
    let used = match managed::count_for_user(&pool, user.user_id) {
        Ok(used) => used,
        Err(error) => return fail(StatusCode::INTERNAL_SERVER_ERROR, error),
    };
    let limit = quota();
    if used >= limit {
        return fail(
            StatusCode::CONFLICT,
            format!("desktop quota reached ({used}/{limit}); delete a desktop or ask an administrator to raise GB_VDI_QUOTA"),
        );
    }
    let container = match managed::container_name(user.user_id, &name) {
        Ok(container) => container,
        Err(error) => return fail(StatusCode::BAD_REQUEST, error),
    };
    if let Err(error) = managed::ensure_schema(&pool) {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, error);
    }

    let image = req
        .image
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(profile_image)
        .unwrap_or_else(|| profile.image.clone());

    let desktop = ManagedDesktop {
        id: Uuid::new_v4(),
        user_id: user.user_id,
        org_id: user.organization_id,
        name,
        profile: profile.id.clone(),
        image: image.clone(),
        cpu: profile.cpu as i32,
        memory_mb: profile.memory_mb as i32,
        disk_gb: profile.disk_gb as i32,
        container: container.clone(),
        status: "queued".to_string(),
        stage: "queued".to_string(),
        error: None,
        ip: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        last_used_at: None,
    };

    if let Err(error) = managed::insert(&pool, &desktop) {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, error);
    }

    let provision_pool = pool.clone();
    let provision_id = desktop.id;
    let provision_profile = profile.clone();
    let provision_image = image.clone();
    tokio::spawn(async move {
        crate::managed::provision::run(
            provision_pool,
            provision_id,
            container,
            provision_image,
            provision_profile.cpu,
            provision_profile.memory_mb,
            provision_profile.disk_gb,
        )
        .await;
    });

    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({ "success": true, "data": desktop })),
    )
}

/// `GET /api/desktop/managed/:id`
pub async fn get_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    if let Err(status) = require_authenticated(&user) {
        return fail(status, "Authentication required");
    }
    let Some(pool) = state.pool.clone() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "database is not available");
    };
    match managed::get(&pool, user.user_id, user.is_admin(), id) {
        Ok(Some(desktop)) => ok_json(serde_json::to_value(desktop).unwrap_or_default()),
        Ok(None) => fail(StatusCode::NOT_FOUND, format!("desktop {id} not found")),
        Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

async fn load_owned(
    pool: &DbPool,
    user: &AuthenticatedUser,
    id: Uuid,
) -> Result<ManagedDesktop, (StatusCode, Json<serde_json::Value>)> {
    match managed::get(pool, user.user_id, user.is_admin(), id) {
        Ok(Some(desktop)) => {
            require_owner(user, &desktop)?;
            Ok(desktop)
        }
        Ok(None) => Err(fail(StatusCode::NOT_FOUND, format!("desktop {id} not found"))),
        Err(error) => Err(fail(StatusCode::INTERNAL_SERVER_ERROR, error)),
    }
}

async fn lifecycle(
    state: AppState,
    user: AuthenticatedUser,
    id: Uuid,
    action: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    if let Err(status) = require_authenticated(&user) {
        return fail(status, "Authentication required");
    }
    let Some(pool) = state.pool.clone() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "database is not available");
    };
    let desktop = match load_owned(&pool, &user, id).await {
        Ok(desktop) => desktop,
        Err(response) => return response,
    };
    match action {
        "start" => {
            if let Err(error) = incus::start(&desktop.container).await {
                let _ = managed::set_state(&pool, id, "failed", "starting", Some(error.as_str()), None);
                return fail(StatusCode::CONFLICT, error);
            }
            let _ = managed::set_state(&pool, id, "ready", "ready", None, desktop.ip.as_deref());
        }
        "stop" => {
            if let Err(error) = incus::stop(&desktop.container).await {
                return fail(StatusCode::CONFLICT, error);
            }
            let _ = managed::set_state(&pool, id, "stopped", "stopped", None, desktop.ip.as_deref());
        }
        "reset" => {
            let _ = managed::set_state(&pool, id, "provisioning", "resetting", None, None);
            if let Err(error) = incus::delete(&desktop.container).await {
                if !error.to_ascii_lowercase().contains("not found") {
                    let _ = managed::set_state(&pool, id, "failed", "resetting", Some(error.as_str()), None);
                    return fail(StatusCode::CONFLICT, error);
                }
            }
            let cleanup_pool = pool.clone();
            let container = desktop.container.clone();
            let image = desktop.image.clone();
            let (cpu, memory_mb, disk_gb) = (
                desktop.cpu.max(1) as u32,
                desktop.memory_mb.max(1024) as u32,
                desktop.disk_gb.max(10) as u32,
            );
            tokio::spawn(async move {
                crate::managed::provision::run(cleanup_pool, id, container, image, cpu, memory_mb, disk_gb).await;
            });
        }
        "delete" => {
            let _ = managed::set_state(&pool, id, "deleting", "deleting", None, None);
            let removed = incus::delete(&desktop.container).await;
            if let Err(error) = &removed {
                // A container that is already gone must not block removing the
                // row; only a real refusal is reported.
                if !error.to_ascii_lowercase().contains("not found") {
                    let _ = managed::set_state(&pool, id, "failed", "deleting", Some(error.as_str()), None);
                    return fail(StatusCode::CONFLICT, error.clone());
                }
            }
            if let Err(error) = managed::remove(&pool, id) {
                return fail(StatusCode::INTERNAL_SERVER_ERROR, error);
            }
            return ok_json(serde_json::json!({ "deleted": true }));
        }
        _ => return fail(StatusCode::BAD_REQUEST, "unknown action"),
    }
    match managed::get(&pool, user.user_id, user.is_admin(), id) {
        Ok(Some(desktop)) => ok_json(serde_json::to_value(desktop).unwrap_or_default()),
        Ok(None) => fail(StatusCode::NOT_FOUND, format!("desktop {id} not found")),
        Err(error) => fail(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

pub async fn start_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    lifecycle(state, user, id, "start").await
}

pub async fn stop_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    lifecycle(state, user, id, "stop").await
}

pub async fn reset_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    lifecycle(state, user, id, "reset").await
}

pub async fn delete_managed(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    lifecycle(state, user, id, "delete").await
}

/// `POST /api/desktop/managed/:id/connect` — registers the proxy session for
/// the running desktop and returns the WebSocket path the viewer opens.
pub async fn connect_managed(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    if let Err(status) = require_authenticated(&user) {
        return fail(status, "Authentication required");
    }
    let Some(pool) = state.pool.clone() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "database is not available");
    };
    let desktop = match load_owned(&pool, &user, id).await {
        Ok(desktop) => desktop,
        Err(response) => return response,
    };
    if desktop.status != "ready" {
        return fail(
            StatusCode::CONFLICT,
            format!(
                "desktop is {} (stage {}); wait for it to be ready or start it first",
                desktop.status, desktop.stage
            ),
        );
    }
    let Some(ip) = desktop.ip.clone().filter(|value| !value.is_empty()) else {
        return fail(
            StatusCode::CONFLICT,
            "desktop has no network address yet; retry in a moment",
        );
    };

    let session = DesktopSession::with_protocol(
        user.user_id,
        user.organization_id,
        None,
        ip,
        5900,
        "vnc",
        extract_client_ip(&addr),
    );
    match state.session_manager.register_session(session).await {
        Ok(session) => {
            let _ = managed::touch(&pool, id);
            let _ = managed::set_state(&pool, id, "ready", "ready", None, None);
            ok_json(serde_json::json!({
                "id": session.id,
                "protocol": "vnc",
                "ws_path": format!("/api/desktop/ws/proxy/{}", session.id),
                "desktop": desktop.id,
            }))
        }
        Err(SessionError::RateLimitExceeded { max, .. }) => fail(
            StatusCode::TOO_MANY_REQUESTS,
            format!("maximum {max} concurrent connections per user"),
        ),
        Err(error) => {
            warn!("managed desktops: connect failed: {error}");
            fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &error,
                    "botdesktop::routes::managed::connect",
                    None,
                ),
            )
        }
    }
}
