//! Protected scale operations API for the Cloud Infrastructure view (#4567/#4572).

use std::sync::Arc;

use axum::Router;
#[cfg(feature = "security")]
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json,
};
use botcore::shared::state::AppState;
#[cfg(feature = "security")]
use serde::Deserialize;
#[cfg(feature = "security")]
use serde_json::{json, Value};

#[cfg(feature = "security")]
fn router_inner() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/scale/runtime", get(runtime_handler))
        .route("/api/scale/cluster", get(cluster_handler))
        .route("/api/scale/machines", get(machines_handler))
        .route("/api/scale/enrollment-tokens", post(create_enrollment_token))
        .route("/api/scale/enroll", post(enroll_machine))
        .route(
            "/api/scale/machines/:machine_id/assignments",
            post(assignment_handler),
        )
        .route(
            "/api/scale/machines/:machine_id/drain",
            post(drain_handler),
        )
}

#[cfg(not(feature = "security"))]
fn router_inner() -> Router<Arc<AppState>> {
    Router::new()
}

pub fn router() -> Router<Arc<AppState>> {
    router_inner()
}

#[cfg(feature = "security")]
type ApiError = (StatusCode, Json<Value>);

#[cfg(feature = "security")]
type ApiResult = Result<Json<Value>, ApiError>;

#[cfg(feature = "security")]
fn api_error(status: StatusCode, message: impl Into<String>) -> ApiError {
    (
        status,
        Json(json!({ "error": message.into() })),
    )
}

#[cfg(feature = "security")]
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(feature = "security")]
fn heartbeat_ttl_ms() -> i64 {
    std::env::var("GB_HOST_HEARTBEAT_TTL_MS")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30_000)
}

#[cfg(feature = "security")]
fn cluster_store(pool: botscale_pg::PgPool) -> botscale_pg::cluster::PgClusterStore {
    botscale_pg::cluster::PgClusterStore::new(
        pool,
        env!("CARGO_PKG_VERSION"),
        heartbeat_ttl_ms(),
    )
}

#[cfg(feature = "security")]
fn actor_for(
    user: &crate::security::auth_api::types::AuthenticatedUser,
) -> botcontracts::cluster::ClusterActor {
    use botcontracts::cluster::{ActorKind, ClusterActor};
    let kind = if user.is_super_admin() {
        ActorKind::PlatformOperator
    } else if user.is_admin() {
        ActorKind::OrganizationAdmin
    } else {
        ActorKind::ReadOnly
    };
    let tenant_id = user
        .organization_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "default".to_string());
    ClusterActor {
        actor_id: user.user_id.to_string(),
        tenant_id,
        kind,
    }
}

#[cfg(feature = "security")]
async fn spawn_db<T, F>(label: &'static str, work: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            let status = if error.starts_with("forbidden") {
                StatusCode::FORBIDDEN
            } else if error.starts_with("conflict") {
                StatusCode::CONFLICT
            } else if error.starts_with("invalid") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            log::warn!("scale {label} failed: {error}");
            Err(api_error(status, error))
        }
        Err(error) => {
            log::warn!("scale {label} task failed: {error}");
            Err(api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "scale operation task failed",
            ))
        }
    }
}

#[cfg(feature = "security")]
async fn runtime_handler(
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
) -> Json<Value> {
    let role = crate::scale_runtime::role();
    Json(json!({
        "role": role.as_str(),
        "serves_public_http": role.serves_public_http(),
        "runs_schedulers": role.runs_schedulers(),
        "owns_migrations": role.owns_migrations(),
        "draining": crate::scale_runtime::is_draining(),
        "replica_id": std::env::var("GB_REPLICA_ID").ok(),
        "capabilities": role.capabilities().iter().map(|c| c.as_str()).collect::<Vec<_>>(),
        "viewer": user.user_id.to_string(),
    }))
}

#[cfg(feature = "security")]
async fn cluster_handler(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
) -> ApiResult {
    let pool = state.conn.clone();
    let (summary, machines) = spawn_db("cluster summary", move || {
        let store = cluster_store(pool);
        let now = now_ms();
        let summary = store.summary_with_queue(now)?;
        let machines = store.machines()?;
        Ok((summary, machines))
    })
    .await?;
    let roles: Vec<String> = summary.roles.iter().map(|(role, _)| role.clone()).collect();
    Ok(Json(json!({
        "status": "ok",
        "viewer": user.user_id.to_string(),
        "machines": {
            "total": summary.machines_total,
            "ready": summary.machines_ready,
            "stale": summary.machines_stale,
            "draining": summary.draining,
            "total_cpu_millicores": summary.total_cpu_millicores,
            "total_memory_mb": summary.total_memory_mb,
        },
        "roles": roles,
        "role_replicas": summary.roles,
        "queued_jobs": summary.queued_jobs,
        "oldest_wait_ms": summary.oldest_wait_ms,
        "records": machines,
    })))
}

#[cfg(feature = "security")]
async fn machines_handler(
    State(state): State<Arc<AppState>>,
    axum::Extension(_user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
) -> ApiResult {
    let pool = state.conn.clone();
    let machines = spawn_db("machine list", move || cluster_store(pool).machines()).await?;
    Ok(Json(json!({ "status": "ok", "machines": machines })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct CreateEnrollmentTokenRequest {
    #[serde(default)]
    organization_id: Option<String>,
    #[serde(default)]
    expires_in_seconds: Option<u64>,
}

#[cfg(feature = "security")]
async fn create_enrollment_token(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
    Json(request): Json<CreateEnrollmentTokenRequest>,
) -> ApiResult {
    let actor = actor_for(&user);
    if !actor.can_manage_infrastructure() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access required",
        ));
    }
    let organization_id = match (request.organization_id, actor.kind) {
        (
            Some(requested),
            botcontracts::cluster::ActorKind::PlatformOperator,
        ) if !requested.trim().is_empty() => requested,
        (Some(requested), _) if requested != actor.tenant_id => {
            return Err(api_error(
                StatusCode::FORBIDDEN,
                "cross-tenant enrollment token is forbidden",
            ));
        }
        _ => actor.tenant_id.clone(),
    };
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let token_hash = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(token.as_bytes()))
    };
    let ttl_seconds = request.expires_in_seconds.unwrap_or(3600).clamp(60, 86_400);
    let now = now_ms();
    let expires_at_ms = now.saturating_add((ttl_seconds as i64).saturating_mul(1000));
    let pool = state.conn.clone();
    let token_hash_for_db = token_hash.clone();
    let org_for_db = organization_id.clone();
    spawn_db("enrollment token", move || {
        cluster_store(pool).issue_enrollment_token(
            &actor,
            &token_hash_for_db,
            &org_for_db,
            expires_at_ms,
            now,
        )
    })
    .await?;
    Ok(Json(json!({
        "status": "created",
        "token": token,
        "token_hash": token_hash,
        "organization_id": organization_id,
        "expires_at_ms": expires_at_ms,
    })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct EnrollMachineRequest {
    machine_id: String,
    #[serde(default)]
    organization_id: Option<String>,
    name: String,
    address: String,
    software_version: String,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    cpu_millicores: u32,
    #[serde(default)]
    memory_mb: u64,
    #[serde(default)]
    disk_mb: u64,
}

#[cfg(feature = "security")]
async fn enroll_machine(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<EnrollMachineRequest>,
) -> ApiResult {
    let Some(token) = headers
        .get("x-enrollment-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
    else {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "x-enrollment-token header required",
        ));
    };
    let token_hash = {
        use sha2::{Digest, Sha256};
        hex::encode(Sha256::digest(token.as_bytes()))
    };
    let EnrollMachineRequest {
        machine_id,
        organization_id,
        name,
        address,
        software_version,
        capabilities,
        labels,
        cpu_millicores,
        memory_mb,
        disk_mb,
    } = request;
    let organization_id = organization_id.unwrap_or_else(|| "default".to_string());
    let now = now_ms();
    let pool = state.conn.clone();
    let record = spawn_db("machine enroll", move || {
        cluster_store(pool).enroll_machine(
            &token_hash,
            &machine_id,
            &organization_id,
            &name,
            &address,
            &software_version,
            capabilities,
            labels,
            cpu_millicores,
            memory_mb,
            disk_mb,
            now,
        )
    })
    .await?;
    Ok(Json(json!({ "status": "enrolled", "machine": record })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct AssignmentRequest {
    role: String,
    desired_replicas: u32,
    expected_generation: u64,
}

#[cfg(feature = "security")]
async fn assignment_handler(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
    Path(machine_id): Path<String>,
    Json(request): Json<AssignmentRequest>,
) -> ApiResult {
    let actor = actor_for(&user);
    if !actor.can_mutate_assignment() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access required",
        ));
    }
    let role = request
        .role
        .parse::<botcontracts::roles::ExecutionRole>()
        .map_err(|error| api_error(StatusCode::BAD_REQUEST, error))?;
    let now = now_ms();
    let pool = state.conn.clone();
    let preview = spawn_db("assignment", move || {
        cluster_store(pool).apply_assignment(
            &actor,
            &machine_id,
            role,
            request.desired_replicas,
            request.expected_generation,
            now,
        )
    })
    .await?;
    Ok(Json(json!({
        "status": "ok",
        "preview": serde_json::to_value(preview).unwrap_or(Value::Null),
    })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct DrainRequest {
    drain: bool,
}

#[cfg(feature = "security")]
async fn drain_handler(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
    Path(machine_id): Path<String>,
    Json(request): Json<DrainRequest>,
) -> ApiResult {
    let actor = actor_for(&user);
    if !actor.can_mutate_assignment() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access required",
        ));
    }
    let now = now_ms();
    let pool = state.conn.clone();
    let drain = request.drain;
    let machine_id_for_db = machine_id.clone();
    spawn_db("machine drain", move || {
        cluster_store(pool).set_drain(&actor, &machine_id_for_db, drain, now)
    })
    .await?;
    Ok(Json(json!({
        "status": if drain { "draining" } else { "ready" },
        "machine_id": machine_id,
    })))
}
