//! PostgreSQL-backed role worker loop (#4567/#4570).
//!
//! Role binaries parse the same contract flags as `botserver`, connect to the
//! shared PostgreSQL authority, register a worker heartbeat and claim/complete
//! fenced jobs for their role. Draining stops new claims and lets the current
//! job finish before exit.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text};
use serde_json::{json, Value};

use botcontracts::jobs::{JobRecord, JobState};
use botcontracts::placement::{HostRecord, HostState};
use botcontracts::roles::{ExecutionRole, RuntimeConfig};
use botscale::runtime::{help_text, parse_role_args, role_spec};

use crate::placement::PgPlacementStore;
use crate::scheduler::{ClaimedJob, PgSchedulerStore};
use crate::{pool_get, PgPool};

mod sheet_report;
pub use sheet_report::{run_scheduled_report_cli, scheduled_report_occurrence_key};

pub type JobExecutor = dyn Fn(ExecutionRole, &JobRecord, &Value, &PgPool) -> Result<String, String>
    + Send
    + Sync;

static JOB_EXECUTOR: OnceLock<Box<JobExecutor>> = OnceLock::new();

/// Install the concrete application engine dispatcher for role workers
/// (#4546). Worker binaries with an engine adapter register it once at startup;
/// the validation-only fallback remains for contract/process tests and
/// single-machine roles that have no external engine.
pub fn install_job_executor(executor: Box<JobExecutor>) -> Result<(), String> {
    JOB_EXECUTOR
        .set(executor)
        .map_err(|_| "job executor already installed".to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn draining() -> bool {
    std::env::var("GB_DRAINING")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn heartbeat(
    pool: &PgPool,
    worker_id: &str,
    role: ExecutionRole,
    replica_id: &str,
    active_jobs: u32,
    state: &str,
) -> Result<(), String> {
    let mut conn = pool_get(pool)?;
    let capabilities = serde_json::to_string(
        &role
            .capabilities()
            .iter()
            .map(|capability| capability.as_str().to_string())
            .collect::<Vec<_>>(),
    )
    .map_err(|error| format!("worker capabilities json: {error}"))?;
    diesel::sql_query(
        "INSERT INTO scale_workers \
         (worker_id, role, replica_id, capabilities, active_jobs, version, state, last_heartbeat_ms) \
         VALUES ($1, $2, $3, $4::jsonb, $5, $6, $7, $8) \
         ON CONFLICT (worker_id) DO UPDATE SET \
           role = EXCLUDED.role, replica_id = EXCLUDED.replica_id, \
           capabilities = EXCLUDED.capabilities, active_jobs = EXCLUDED.active_jobs, \
           version = EXCLUDED.version, state = EXCLUDED.state, \
           last_heartbeat_ms = EXCLUDED.last_heartbeat_ms",
    )
    .bind::<Text, _>(worker_id)
    .bind::<Text, _>(role.as_str())
    .bind::<Text, _>(replica_id)
    .bind::<Text, _>(capabilities)
    .bind::<Integer, _>(i32::try_from(active_jobs).unwrap_or(0))
    .bind::<Text, _>(env!("CARGO_PKG_VERSION"))
    .bind::<Text, _>(state)
    .bind::<BigInt, _>(now_ms())
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|error| format!("scale worker heartbeat failed: {error}"))
}

fn env_u32(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(default)
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(default)
}

fn host_id(config: &RuntimeConfig) -> String {
    std::env::var("GB_HOST_ID")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| config.replica_id.clone())
}

fn host_auth_token_hash() -> Option<String> {
    use sha2::Digest as _;
    std::env::var("GB_HOST_AUTH_TOKEN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(|token| hex::encode(sha2::Sha256::digest(token.as_bytes())))
}

fn build_host_record(role: ExecutionRole, config: &RuntimeConfig, host_id: &str) -> HostRecord {
    let address = std::env::var("GB_HOST_ADDRESS")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            format!(
                "{}:{}",
                config.bind_host.clone().unwrap_or_else(|| "127.0.0.1".to_string()),
                env_u32("GB_HOST_PORT", 0)
            )
        });
    let labels = std::env::var("GB_HOST_LABELS")
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let host = HostRecord {
        host_id: host_id.to_string(),
        address,
        state: HostState::Ready,
        cpu_millicores_total: env_u32("GB_HOST_CPU_MILLICORES", 4_000),
        cpu_millicores_used: 0,
        memory_mb_total: env_u64("GB_HOST_MEMORY_MB", 8_192),
        memory_mb_used: 0,
        disk_mb_total: env_u64("GB_HOST_DISK_MB", 100_000),
        disk_mb_used: 0,
        active_vms: 0,
        max_vms: env_u32("GB_HOST_MAX_VMS", 128),
        labels,
        version: env!("CARGO_PKG_VERSION").to_string(),
        last_heartbeat_ms: now_ms(),
        reserved_headroom_percent: u8::try_from(env_u32("GB_HOST_RESERVED_HEADROOM", 10))
            .unwrap_or(10)
            .min(100),
    };
    let _ = role;
    host
}

fn register_host(
    store: &PgPlacementStore,
    role: ExecutionRole,
    config: &RuntimeConfig,
    host_id: &str,
) -> Result<(), String> {
    let host = build_host_record(role, config, host_id);
    store.register_host(&host)?;
    if let Some(token_hash) = host_auth_token_hash() {
        store.set_host_auth_token(host_id, &token_hash)?;
    }
    Ok(())
}

fn execute_job_with_placement(
    role: ExecutionRole,
    job: &JobRecord,
    payload: &Value,
    placement: Option<&(PgPlacementStore, String)>,
    pool: &PgPool,
) -> Result<String, String> {
    if let Some((store, host_id)) = placement {
        if let Some(workload_key) = payload.get("workload_key").and_then(Value::as_str) {
            let requested_host = payload
                .get("host_id")
                .and_then(Value::as_str)
                .ok_or_else(|| "vibe-host job missing host_id".to_string())?;
            if requested_host != host_id.as_str() {
                return Err("forbidden: host id does not match this host agent".to_string());
            }
            let generation = payload
                .get("placement_generation")
                .or_else(|| payload.get("generation"))
                .and_then(Value::as_u64)
                .ok_or_else(|| "vibe-host job missing placement generation".to_string())?;
            let token_hash = host_auth_token_hash().unwrap_or_default();
            store.authorize_authenticated_command(
                workload_key,
                host_id,
                generation,
                &token_hash,
                now_ms(),
            )?;
            if let Some(executor) = JOB_EXECUTOR.get() {
                return executor(role, job, payload, pool);
            }
            return Ok(payload
                .get("output_ref")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("vibe-host://{workload_key}/{}/{}", job.job_id, generation)));
        }
    }
    if let Some(executor) = JOB_EXECUTOR.get() {
        return executor(role, job, payload, pool);
    }
    execute_job(role, job, payload)
}

/// Execute the job handler for a role. Handlers validate the typed payload
/// shape and return a stable versioned output reference; external side-effect
/// adapters can replace this function behind the same dispatch contract.
pub fn execute_job(role: ExecutionRole, job: &JobRecord, payload: &Value) -> Result<String, String> {
    if job.job_id.trim().is_empty()
        || job.tenant_id.trim().is_empty()
        || job.idempotency_key.trim().is_empty()
    {
        return Err("job id, tenant and idempotency key are required".to_string());
    }
    if payload
        .get("ambiguous")
        .and_then(Value::as_bool)
        .is_some_and(|ambiguous| ambiguous)
    {
        return Err(
            "ambiguous: non-idempotent external effect requires reconciliation".to_string(),
        );
    }
    for key in ["input_ref", "prompt_ref", "program_ref", "output_ref"] {
        if let Some(value) = payload.get(key).and_then(Value::as_str) {
            if value.trim().is_empty() || value.starts_with('/') || value.contains("Bearer ") {
                return Err(format!(
                    "invalid {key}: local paths, empty values and credentials are forbidden"
                ));
            }
        }
    }
    match role {
        ExecutionRole::Office => {
            let input = payload
                .get("input_ref")
                .and_then(Value::as_str)
                .ok_or_else(|| "office job missing input_ref".to_string())?;
            if input.trim().is_empty() {
                return Err("office job input_ref is empty".to_string());
            }
            Ok(payload
                .get("output_ref")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "gbdrive://converted/{}/{}/{}",
                        job.tenant_id, job.job_id, job.idempotency_key
                    )
                }))
        }
        ExecutionRole::Inference => {
            if payload.get("prompt_ref").and_then(Value::as_str).is_none() {
                return Err("inference job missing prompt_ref".to_string());
            }
            Ok(format!("inference://result/{}/{}", job.tenant_id, job.job_id))
        }
        ExecutionRole::Agents => {
            if payload.get("program_ref").and_then(Value::as_str).is_none()
                && payload.get("goal").and_then(Value::as_str).is_none()
            {
                return Err("agent job missing program_ref or goal".to_string());
            }
            Ok(format!("agent-run://{}/result/{}", job.tenant_id, job.job_id))
        }
        ExecutionRole::Mail => {
            if payload.get("account_id").and_then(Value::as_str).is_none() {
                return Err("mail job missing account_id".to_string());
            }
            Ok(format!("mail://sync/{}/{}", job.tenant_id, job.job_id))
        }
        ExecutionRole::Integrations => {
            if payload.get("provider").and_then(Value::as_str).is_none() {
                return Err("integration job missing provider".to_string());
            }
            Ok(format!(
                "integration://{}/result/{}",
                job.tenant_id, job.job_id
            ))
        }
        ExecutionRole::VibeHost => Ok(format!(
            "vibe-host://op/{}/{}",
            job.tenant_id, job.job_id
        )),
        ExecutionRole::Scheduler => {
            if sheet_report::matches(payload) {
                sheet_report::execute(job, payload)
            } else {
                Ok(format!(
                    "scheduler://tick/{}/{}",
                    job.tenant_id, job.job_id
                ))
            }
        }
        ExecutionRole::Gateway | ExecutionRole::Realtime | ExecutionRole::Vibe | ExecutionRole::All => {
            Ok(format!(
                "scale://{}/job/{}/{}",
                role.as_str(),
                job.tenant_id,
                job.job_id
            ))
        }
    }
}

fn parse_max_polls(args: &[String]) -> Option<u64> {
    let mut index = 0;
    while index < args.len() {
        if let Some(value) = args[index].strip_prefix("--max-polls=") {
            return value.parse::<u64>().ok();
        }
        if args[index] == "--max-polls" {
            return args.get(index + 1).and_then(|value| value.parse::<u64>().ok());
        }
        index += 1;
    }
    None
}

fn network_worker_loop(
    role: ExecutionRole,
    config: RuntimeConfig,
    pool: PgPool,
    worker_index: u32,
    stop: Arc<AtomicBool>,
    max_polls: Option<u64>,
    client: crate::host_channel::HostChannelClient,
    host: String,
    placement_store: PgPlacementStore,
) -> Result<(), String> {
    let host_record = build_host_record(role, &config, &host);
    client.register(&host_record)?;
    let worker_id = format!("worker-{worker_index}");
    let placement = (placement_store, host.clone());
    let mut polls = 0_u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let health = client.heartbeat(0, 0, 0)?;
        if health.draining || draining() {
            return Ok(());
        }
        let claimed = client.claim(&worker_id, 30_000)?;
        if let Some(command) = claimed {
            let mut job = JobRecord::queued(
                command.job_id.clone(),
                command.tenant_id.clone(),
                command.role.clone(),
                command.occurrence_key.clone(),
                command.idempotency_key.clone(),
            );
            job.state = JobState::Running;
            job.generation = command.generation;
            let result = execute_job_with_placement(
                role,
                &job,
                &command.payload,
                Some(&placement),
                &pool,
            );
            match result {
                Ok(output_ref) => {
                    client.complete(&worker_id, &command.job_id, command.generation, &output_ref)?;
                }
                Err(error) => {
                    let ambiguous = error.starts_with("ambiguous:");
                    client.fail(
                        &worker_id,
                        &command.job_id,
                        command.generation,
                        ambiguous,
                        &error,
                    )?;
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(400));
        }
        polls = polls.saturating_add(1);
        if max_polls.is_some_and(|limit| polls >= limit) {
            return Ok(());
        }
    }
}

fn worker_loop(
    role: ExecutionRole,
    config: RuntimeConfig,
    pool: PgPool,
    worker_index: u32,
    stop: Arc<AtomicBool>,
    max_polls: Option<u64>,
) -> Result<(), String> {
    let owner = format!("{}-{}-{}", config.replica_id, role.as_str(), worker_index);
    let store = PgSchedulerStore::new(pool.clone());
    let placement = if role == ExecutionRole::VibeHost {
        let placement_store = PgPlacementStore::new(pool.clone());
        let host = host_id(&config);
        if let Some(client) = crate::host_channel::HostChannelClient::from_env(&host) {
            return network_worker_loop(
                role,
                config,
                pool,
                worker_index,
                stop,
                max_polls,
                client,
                host,
                placement_store,
            );
        }
        register_host(&placement_store, role, &config, &host)?;
        Some((placement_store, host))
    } else {
        None
    };
    let mut polls = 0_u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = heartbeat(&pool, &owner, role, &config.replica_id, 0, "stopped");
            return Ok(());
        }
        if let Some((placement_store, host)) = &placement {
            if let Err(error) = placement_store.heartbeat(host, 0, 0, 0, now_ms()) {
                log::warn!("vibe-host heartbeat failed ({error}); re-registering host");
                register_host(placement_store, role, &config, host)?;
            }
        }
        if draining() {
            let _ = heartbeat(&pool, &owner, role, &config.replica_id, 0, "draining");
            return Ok(());
        }
        let claimed = store.claim(&owner, role.as_str(), now_ms(), 30_000)?;
        if let Some(ClaimedJob { job, payload }) = claimed {
            heartbeat(&pool, &owner, role, &config.replica_id, 1, "busy")?;
            if let Some((placement_store, host)) = &placement {
                let _ = placement_store.heartbeat(host, 0, 0, 1, now_ms());
            }
            let result =
                execute_job_with_placement(role, &job, &payload, placement.as_ref(), &pool);
            match result {
                Ok(output_ref) => {
                    store.complete(
                        &job.job_id,
                        &owner,
                        job.generation,
                        Some(output_ref.clone()),
                    )?;
                    let output = json!({
                        "role": role.as_str(),
                        "job_id": job.job_id.as_str(),
                        "result_ref": output_ref.as_str(),
                        "payload_keys": payload
                            .as_object()
                            .map(|object| object.keys().cloned().collect::<Vec<_>>())
                            .unwrap_or_default(),
                    });
                    store.record_result(
                        &job.job_id,
                        role.as_str(),
                        &output_ref,
                        &output,
                        now_ms(),
                    )?;
                }
                Err(error) => {
                    if error.starts_with("ambiguous:") {
                        store.mark_outcome_unknown(
                            &job.job_id,
                            &owner,
                            job.generation,
                            &error,
                            now_ms(),
                        )?;
                    } else {
                        store.fail(
                            &job.job_id,
                            &owner,
                            job.generation,
                            true,
                            now_ms(),
                            5_000,
                        )?;
                    }
                }
            }
            heartbeat(&pool, &owner, role, &config.replica_id, 0, "ready")?;
        } else {
            heartbeat(&pool, &owner, role, &config.replica_id, 0, "ready")?;
            std::thread::sleep(Duration::from_millis(400));
        }
        polls = polls.saturating_add(1);
        if max_polls.is_some_and(|limit| polls >= limit) {
            let _ = heartbeat(&pool, &owner, role, &config.replica_id, 0, "stopped");
            return Ok(());
        }
    }
}

pub fn connect(database_url: &str, max_size: u32) -> Result<PgPool, String> {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(database_url);
    diesel::r2d2::Pool::builder()
        .max_size(max_size.clamp(1, 32))
        .build(manager)
        .map_err(|error| format!("scale worker database pool: {error}"))
}

/// Validate a fixed HTTP role before any boot side effects. Preserve the
/// original inspection commands and explicit PostgreSQL worker operation.
pub fn run_http_role(
    role: ExecutionRole,
    args: &[String],
    serve: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    parse_role_args(role, args)?;
    if args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--help" | "-h" | "--version" | "-v" | "--print-role-spec"
                | "--once" | "--queue-worker" | "--max-polls"
        ) || arg.starts_with("--max-polls=")
    }) {
        return run_role_process(role, args);
    }
    serve()
}

/// Run a role executable against PostgreSQL. `--help`, `--version`,
/// `--print-role-spec`, `--once` and invalid argument validation match the
/// compatibility launcher; a real run requires DATABASE_URL /
/// BOTSERVER_DATABASE_URL and loops until drained or terminated.
pub fn run_role_process(role: ExecutionRole, args: &[String]) -> Result<(), String> {
    let binary = role.default_binary();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", help_text(binary, role));
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-v") {
        println!("{binary} {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let config = parse_role_args(role, args)?;
    let spec = role_spec(role, &config);
    if args
        .iter()
        .any(|arg| arg == "--print-role-spec" || arg == "--once")
    {
        println!("{spec}");
        return Ok(());
    }
    let database_url = std::env::var("DATABASE_URL")
        .or_else(|_| std::env::var("BOTSERVER_DATABASE_URL"))
        .map_err(|_| {
            "DATABASE_URL or BOTSERVER_DATABASE_URL is required for a distributed role worker"
                .to_string()
        })?;
    let pool = connect(&database_url, config.workers.min(16).max(1))?;
    println!("{spec}");
    let stop = Arc::new(AtomicBool::new(false));
    if std::env::var_os("GB_WORKER_PARENT_PIPE").is_some() {
        // Only a supervised worker has a private stdin pipe. EOF means the
        // gateway stopped or died. Finish the current claim and leave the loop.
        let stopping = stop.clone();
        std::thread::Builder::new()
            .name("gateway-watch".to_owned())
            .spawn(move || {
                let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
                stopping.store(true, Ordering::Relaxed);
            })
            .map_err(|error| format!("gateway watch: {error}"))?;
    }
    let max_polls = parse_max_polls(args);
    let mut handles = Vec::new();
    for worker_index in 0..config.workers {
        let pool = pool.clone();
        let config = config.clone();
        let stop = stop.clone();
        let handle = std::thread::Builder::new()
            .name(format!("{}-{worker_index}", role.as_str()))
            .spawn(move || {
                worker_loop(role, config, pool, worker_index, stop, max_polls)
            })
            .map_err(|error| format!("worker thread spawn failed: {error}"))?;
        handles.push(handle);
    }
    let mut first_error: Option<String> = None;
    for handle in handles {
        match handle.join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                stop.store(true, Ordering::Relaxed);
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                if first_error.is_none() {
                    first_error = Some("worker thread panicked".to_string());
                }
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execute_job_rejects_local_paths_and_credentials() {
        let job = JobRecord::queued("j1", "t1", "office", "occ", "idem");
        let local = json!({"input_ref": "/etc/passwd"});
        assert!(execute_job(ExecutionRole::Office, &job, &local).is_err());
        let secret = json!({"input_ref": "Bearer token"});
        assert!(execute_job(ExecutionRole::Office, &job, &secret).is_err());
        let ok = json!({"input_ref": "gbdrive://bucket/in.docx@v1"});
        assert!(execute_job(ExecutionRole::Office, &job, &ok).is_ok());
    }

    #[test]
    fn ambiguous_and_missing_identity_jobs_are_rejected() {
        let job = JobRecord::queued("j1", "t1", "mail", "occ", "idem");
        let payload = json!({"account_id": "acct-1", "ambiguous": true});
        match execute_job(ExecutionRole::Mail, &job, &payload) {
            Ok(value) => panic!("expected ambiguous error, got {value}"),
            Err(error) => assert!(error.starts_with("ambiguous:")),
        }
        let missing = JobRecord::queued("", "t1", "office", "occ", "idem");
        assert!(execute_job(
            ExecutionRole::Office,
            &missing,
            &json!({"input_ref": "gbdrive://bucket/in.docx"})
        )
        .is_err());
        let routed = execute_job(
            ExecutionRole::Gateway,
            &job,
            &json!({"request_ref": "route-1"}),
        )
        .unwrap_or_else(|error| panic!("gateway job failed: {error}"));
        assert!(routed.contains("scale://gateway/job/t1/j1"));
    }

    #[test]
    fn max_polls_parses_both_forms() {
        assert_eq!(
            parse_max_polls(&["--max-polls=3".to_string()]),
            Some(3)
        );
        assert_eq!(
            parse_max_polls(&["--max-polls".to_string(), "2".to_string()]),
            Some(2)
        );
        assert_eq!(parse_max_polls(&[]), None);
    }
}
