//! Protected scale operations API for the Cloud Infrastructure view (#4567/#4572).

use std::sync::Arc;

use axum::Router;
#[cfg(feature = "security")]
use axum::{
    extract::{Path, Query, State},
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
        .route(
            "/api/scale/placements",
            get(placements_handler).post(placement_dispatch),
        )
        .route("/api/scale/edge/ready", get(edge_ready))
        .route("/api/scale/edge/caddyfile", get(edge_caddyfile))
        .route("/api/scale/enrollment-tokens", post(create_enrollment_token))
        .route("/api/scale/enroll", post(enroll_machine))
        .route("/api/scale/hosts/register", post(host_register))
        .route("/api/scale/hosts/heartbeat", post(host_heartbeat))
        .route("/api/scale/hosts/commands/claim", post(host_claim))
        .route(
            "/api/scale/hosts/commands/:job_id/complete",
            post(host_complete),
        )
        .route("/api/scale/hosts/commands/:job_id/fail", post(host_fail))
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

#[cfg(feature = "security")]
fn sha256_hex(value: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(value.as_bytes()))
}

#[cfg(feature = "security")]
struct HostCredentials {
    host_id: String,
    token_hash: String,
    enrollment_hash: Option<String>,
}

#[cfg(feature = "security")]
fn host_credentials(headers: &HeaderMap) -> Result<HostCredentials, ApiError> {
    let host_id = headers
        .get("x-host-id")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "x-host-id header required"))?;
    let token = headers
        .get("x-host-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "x-host-token header required"))?;
    let enrollment_hash = headers
        .get("x-enrollment-token")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(sha256_hex);
    Ok(HostCredentials {
        host_id,
        token_hash: sha256_hex(&token),
        enrollment_hash,
    })
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct HostRegisterRequest {
    address: String,
    #[serde(default)]
    cpu_millicores_total: u32,
    #[serde(default)]
    memory_mb_total: u64,
    #[serde(default)]
    disk_mb_total: u64,
    #[serde(default)]
    max_vms: u32,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    version: String,
    #[serde(default)]
    reserved_headroom_percent: u8,
}

#[cfg(feature = "security")]
async fn host_register(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<HostRegisterRequest>,
) -> ApiResult {
    let credentials = host_credentials(&headers)?;
    let now = now_ms();
    let host = botcontracts::placement::HostRecord {
        host_id: credentials.host_id.clone(),
        address: request.address.trim().to_string(),
        state: botcontracts::placement::HostState::Ready,
        cpu_millicores_total: request.cpu_millicores_total,
        cpu_millicores_used: 0,
        memory_mb_total: request.memory_mb_total,
        memory_mb_used: 0,
        disk_mb_total: request.disk_mb_total,
        disk_mb_used: 0,
        active_vms: 0,
        max_vms: request.max_vms.max(1),
        labels: request.labels,
        version: if request.version.trim().is_empty() {
            env!("CARGO_PKG_VERSION").to_string()
        } else {
            request.version.trim().to_string()
        },
        last_heartbeat_ms: now,
        reserved_headroom_percent: request.reserved_headroom_percent.min(100),
    };
    if host.address.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "host address is required"));
    }
    let pool = state.conn.clone();
    let token_hash = credentials.token_hash;
    let enrollment_hash = credentials.enrollment_hash;
    let host_id = credentials.host_id;
    let host_for_db = host.clone();
    spawn_db("host register", move || {
        let store = botscale_pg::placement::PgPlacementStore::new(pool);
        store.register_host_authenticated(
            &host_for_db,
            &token_hash,
            enrollment_hash.as_deref(),
            now,
        )
    })
    .await?;
    Ok(Json(json!({
        "status": "registered",
        "host_id": host_id,
        "state": "ready",
    })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct HostHeartbeatRequest {
    #[serde(default)]
    cpu_millicores_used: u32,
    #[serde(default)]
    memory_mb_used: u64,
    #[serde(default)]
    active_vms: u32,
}

#[cfg(feature = "security")]
async fn host_heartbeat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<HostHeartbeatRequest>,
) -> ApiResult {
    let credentials = host_credentials(&headers)?;
    let now = now_ms();
    let pool = state.conn.clone();
    let host_id = credentials.host_id.clone();
    let token_hash = credentials.token_hash;
    let host = spawn_db("host heartbeat", move || {
        let store = botscale_pg::placement::PgPlacementStore::new(pool);
        let host = store.authenticate_host(&host_id, &token_hash)?;
        store.heartbeat(
            &host_id,
            request.cpu_millicores_used,
            request.memory_mb_used,
            request.active_vms,
            now,
        )?;
        Ok(host)
    })
    .await?;
    let state_name = match host.state {
        botcontracts::placement::HostState::Draining => "draining",
        botcontracts::placement::HostState::Maintenance => "maintenance",
        botcontracts::placement::HostState::Revoked => "revoked",
        botcontracts::placement::HostState::Unreachable => "unreachable",
        botcontracts::placement::HostState::Ready => "ready",
    };
    Ok(Json(json!({
        "status": "ok",
        "host_id": host.host_id,
        "state": state_name,
        "draining": matches!(
            host.state,
            botcontracts::placement::HostState::Draining | botcontracts::placement::HostState::Maintenance
        ),
    })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct HostClaimRequest {
    worker_id: String,
    #[serde(default)]
    lease_ms: Option<i64>,
}

#[cfg(feature = "security")]
async fn host_claim(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<HostClaimRequest>,
) -> ApiResult {
    let credentials = host_credentials(&headers)?;
    if request.worker_id.trim().is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "worker_id is required"));
    }
    let now = now_ms();
    let lease_ms = request.lease_ms.unwrap_or(30_000).clamp(1_000, 120_000);
    let pool = state.conn.clone();
    let host_id = credentials.host_id.clone();
    let token_hash = credentials.token_hash;
    let owner = format!("{}:{}", host_id, request.worker_id.trim());
    let owner_for_db = owner.clone();
    let claimed = spawn_db("host claim", move || {
        let placement = botscale_pg::placement::PgPlacementStore::new(pool.clone());
        let host = placement.authenticate_host(&host_id, &token_hash)?;
        if host.state == botcontracts::placement::HostState::Draining
            || host.state == botcontracts::placement::HostState::Maintenance
        {
            return Ok(None);
        }
        let scheduler = botscale_pg::scheduler::PgSchedulerStore::new(pool);
        scheduler.claim_for_host(&owner_for_db, "vibe-host", &host_id, now, lease_ms)
    })
    .await?;
    let job = match claimed {
        Some(claimed) => json!({
            "job_id": claimed.job.job_id,
            "tenant_id": claimed.job.tenant_id,
            "role": claimed.job.role,
            "occurrence_key": claimed.job.occurrence_key,
            "generation": claimed.job.generation,
            "idempotency_key": claimed.job.idempotency_key,
            "payload": claimed.payload,
            "lease_owner": owner,
        }),
        None => Value::Null,
    };
    Ok(Json(json!({ "status": "ok", "job": job })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct HostCompleteRequest {
    worker_id: String,
    generation: u64,
    result_ref: String,
}

#[cfg(feature = "security")]
async fn host_complete(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<HostCompleteRequest>,
) -> ApiResult {
    let credentials = host_credentials(&headers)?;
    let worker_id = request.worker_id.trim().to_string();
    if worker_id.is_empty() || request.result_ref.trim().is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "worker_id and result_ref are required",
        ));
    }
    let now = now_ms();
    let pool = state.conn.clone();
    let host_id = credentials.host_id;
    let token_hash = credentials.token_hash;
    let owner = format!("{}:{}", host_id, worker_id);
    let generation = request.generation;
    let result_ref = request.result_ref;
    let job_id_for_db = job_id.clone();
    spawn_db("host complete", move || {
        let placement = botscale_pg::placement::PgPlacementStore::new(pool.clone());
        placement.authenticate_host(&host_id, &token_hash)?;
        let scheduler = botscale_pg::scheduler::PgSchedulerStore::new(pool);
        scheduler.complete(
            &job_id_for_db,
            &owner,
            generation,
            Some(result_ref.clone()),
        )?;
        let output = json!({
            "role": "vibe-host",
            "job_id": job_id_for_db,
            "result_ref": result_ref,
            "worker_id": worker_id,
            "generation": generation,
        });
        scheduler.record_result(&job_id_for_db, "vibe-host", &result_ref, &output, now)
    })
    .await?;
    Ok(Json(json!({ "status": "completed", "job_id": job_id })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct HostFailRequest {
    worker_id: String,
    generation: u64,
    #[serde(default)]
    ambiguous: bool,
    #[serde(default)]
    error: String,
}

#[cfg(feature = "security")]
async fn host_fail(
    State(state): State<Arc<AppState>>,
    Path(job_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<HostFailRequest>,
) -> ApiResult {
    let credentials = host_credentials(&headers)?;
    if request.worker_id.trim().is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "worker_id is required"));
    }
    let now = now_ms();
    let pool = state.conn.clone();
    let host_id = credentials.host_id;
    let token_hash = credentials.token_hash;
    let owner = format!("{}:{}", host_id, request.worker_id.trim());
    let generation = request.generation;
    let ambiguous = request.ambiguous;
    let error_message = if request.error.trim().is_empty() {
        "host command failed".to_string()
    } else {
        request.error
    };
    let job_id_for_db = job_id.clone();
    spawn_db("host fail", move || {
        let placement = botscale_pg::placement::PgPlacementStore::new(pool.clone());
        placement.authenticate_host(&host_id, &token_hash)?;
        let scheduler = botscale_pg::scheduler::PgSchedulerStore::new(pool);
        if ambiguous {
            scheduler.mark_outcome_unknown(
                &job_id_for_db,
                &owner,
                generation,
                &error_message,
                now,
            )
        } else {
            scheduler.fail(&job_id_for_db, &owner, generation, true, now, 5_000)
        }
    })
    .await?;
    Ok(Json(json!({
        "status": if ambiguous { "outcome_unknown" } else { "failed" },
        "job_id": job_id,
    })))
}

#[cfg(feature = "security")]
async fn edge_ready() -> (StatusCode, Json<Value>) {
    let draining = crate::scale_runtime::is_draining();
    let status = if draining {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };
    let role = crate::scale_runtime::role();
    (
        status,
        Json(json!({
            "status": if draining { "draining" } else { "ready" },
            "draining": draining,
            "role": role.as_str(),
            "serves_public_http": role.serves_public_http(),
            "replica_id": std::env::var("GB_REPLICA_ID").ok(),
        })),
    )
}

#[cfg(feature = "security")]
async fn edge_caddyfile(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> ApiResult {
    let actor = actor_for(&user);
    if !actor.can_manage_infrastructure() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access required",
        ));
    }
    let pool = state.conn.clone();
    let machines = spawn_db("edge topology", move || cluster_store(pool).machines()).await?;
    let topology = botscale::edge::EdgeTopology::from_machines(
        &machines,
        env!("CARGO_PKG_VERSION"),
        now_ms(),
        heartbeat_ttl_ms(),
    );
    let domain = query
        .get("domain")
        .cloned()
        .or_else(|| std::env::var("GB_SCALE_DOMAIN").ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "example.com".to_string());
    let caddyfile = botscale::edge::render_scale_caddyfile(&topology, &domain)
        .map_err(|error| api_error(StatusCode::CONFLICT, error))?;
    Ok(Json(json!({
        "status": "ok",
        "domain": domain,
        "routes": topology.routes().map_err(|error| api_error(StatusCode::CONFLICT, error))?,
        "failover_headroom": topology.failover_headroom(),
        "topology": topology,
        "caddyfile": caddyfile,
    })))
}

#[cfg(feature = "security")]
async fn placements_handler(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
) -> ApiResult {
    let actor = actor_for(&user);
    if !actor.can_manage_infrastructure() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access required",
        ));
    }
    let pool = state.conn.clone();
    let placements = spawn_db("placement list", move || {
        botscale_pg::placement::PgPlacementStore::new(pool).placements()
    })
    .await?;
    Ok(Json(json!({
        "status": "ok",
        "placements": placements,
    })))
}

#[cfg(feature = "security")]
#[derive(Deserialize)]
struct PlacementDispatchRequest {
    #[serde(default)]
    operation: Option<String>,
    #[serde(default)]
    workload_kind: Option<String>,
    #[serde(default)]
    owner_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    environment: Option<String>,
    #[serde(default)]
    vm_id: Option<String>,
    #[serde(default)]
    preferred_host: Option<String>,
    #[serde(default)]
    new_host: Option<String>,
    #[serde(default)]
    required_labels: Vec<String>,
    #[serde(default)]
    storage_reference: Option<String>,
    #[serde(default)]
    image_version: Option<String>,
    #[serde(default)]
    tier: Option<String>,
    #[serde(default)]
    runner_enabled: Option<bool>,
}

#[cfg(feature = "security")]
async fn placement_dispatch(
    State(state): State<Arc<AppState>>,
    axum::Extension(user): axum::Extension<crate::security::auth_api::types::AuthenticatedUser>,
    Json(request): Json<PlacementDispatchRequest>,
) -> ApiResult {
    let actor = actor_for(&user);
    if !actor.can_mutate_assignment() {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "administrator access required",
        ));
    }
    let owner_id = request
        .project_id
        .or(request.owner_id)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "owner_id or project_id is required"))?;
    let kind = match request.workload_kind.as_deref().unwrap_or("project") {
        "agent" | "agent_home" => botcontracts::placement::WorkloadKind::AgentHome,
        "project" | "project_environment" => botcontracts::placement::WorkloadKind::ProjectEnvironment,
        other => {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                format!("invalid workload_kind '{other}'"),
            ))
        }
    };
    let environment = request
        .environment
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            if kind == botcontracts::placement::WorkloadKind::AgentHome {
                "home".to_string()
            } else {
                "development".to_string()
            }
        });
    let storage_reference = request
        .storage_reference
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("gbdrive://vibe/{owner_id}/{environment}"));
    let command = botscale_pg::placement_control::PlacementCommand {
        tenant_id: actor.tenant_id.clone(),
        operation: request.operation.unwrap_or_else(|| "ensure".to_string()),
        workload: botcontracts::placement::WorkloadId {
            kind,
            owner_id,
            environment,
        },
        vm_id: request.vm_id,
        preferred_host: request.preferred_host,
        new_host: request.new_host,
        required_labels: request.required_labels,
        storage_reference,
        image_version: request
            .image_version
            .unwrap_or_else(|| "incus:default".to_string()),
        tier: request.tier.unwrap_or_else(|| "small".to_string()),
        runner_enabled: request.runner_enabled.unwrap_or(false),
    };
    let pool = state.conn.clone();
    let dispatch = spawn_db("placement dispatch", move || {
        botscale_pg::placement_control::PlacementController::new(pool).dispatch(&command)
    })
    .await?;
    Ok(Json(json!({
        "status": "queued",
        "job_id": dispatch.job_id,
        "placement": dispatch.placement,
    })))
}
