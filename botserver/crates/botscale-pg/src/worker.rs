//! PostgreSQL-backed role worker loop (#4567/#4570).
//!
//! Role binaries parse the same contract flags as `botserver`, connect to the
//! shared PostgreSQL authority, register a worker heartbeat and claim/complete
//! fenced jobs for their role. Draining stops new claims and lets the current
//! job finish before exit.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text};
use serde_json::{json, Value};

use botcontracts::jobs::JobRecord;
use botcontracts::roles::{ExecutionRole, RuntimeConfig};
use botscale::runtime::{help_text, parse_role_args, role_spec};

use crate::scheduler::{ClaimedJob, PgSchedulerStore};
use crate::{pool_get, PgPool};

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

/// Execute the job handler for a role. Handlers validate the typed payload
/// shape and return a stable versioned output reference; external side-effect
/// adapters can replace this function behind the same dispatch contract.
pub fn execute_job(role: ExecutionRole, job: &JobRecord, payload: &Value) -> Result<String, String> {
    if let Some(input_ref) = payload.get("input_ref").and_then(Value::as_str) {
        if input_ref.starts_with('/') || input_ref.contains("Bearer ") {
            return Err("invalid input reference: local paths and credentials are forbidden".to_string());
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
                .unwrap_or_else(|| format!("gbdrive://converted/{}/{}", job.job_id, job.idempotency_key)))
        }
        ExecutionRole::Inference => {
            if payload.get("prompt_ref").and_then(Value::as_str).is_none() {
                return Err("inference job missing prompt_ref".to_string());
            }
            Ok(format!("inference://result/{}", job.job_id))
        }
        ExecutionRole::Agents => {
            if payload.get("program_ref").and_then(Value::as_str).is_none()
                && payload.get("goal").and_then(Value::as_str).is_none()
            {
                return Err("agent job missing program_ref or goal".to_string());
            }
            Ok(format!("agent-run://result/{}", job.job_id))
        }
        ExecutionRole::Mail => {
            if payload.get("account_id").and_then(Value::as_str).is_none() {
                return Err("mail job missing account_id".to_string());
            }
            Ok(format!("mail://sync/{}", job.job_id))
        }
        ExecutionRole::Integrations => {
            if payload.get("provider").and_then(Value::as_str).is_none() {
                return Err("integration job missing provider".to_string());
            }
            Ok(format!("integration://result/{}", job.job_id))
        }
        ExecutionRole::VibeHost => Ok(format!("vibe-host://op/{}", job.job_id)),
        ExecutionRole::Scheduler => Ok(format!("scheduler://tick/{}", job.job_id)),
        ExecutionRole::Gateway | ExecutionRole::Realtime | ExecutionRole::Vibe | ExecutionRole::All => {
            Ok(format!("scale://noop/{}", job.job_id))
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
    let mut polls = 0_u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if draining() {
            let _ = heartbeat(&pool, &owner, role, &config.replica_id, 0, "draining");
            return Ok(());
        }
        let claimed = store.claim(&owner, role.as_str(), now_ms(), 30_000)?;
        if let Some(ClaimedJob { job, payload }) = claimed {
            heartbeat(&pool, &owner, role, &config.replica_id, 1, "busy")?;
            let result = execute_job(role, &job, &payload);
            match result {
                Ok(output_ref) => {
                    store.complete(&job.job_id, &owner, job.generation, Some(output_ref))?;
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
