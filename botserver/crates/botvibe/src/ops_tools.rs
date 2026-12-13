//! #771/#772/#773 — Ops tools: health probes (`vm/probe`, `vm/restart`),
//! deploy history + rollback (`publish/history`, `publish/rollback`), and
//! backups (`backup/snapshot`, `backup/export`, `backup/list`,
//! `backup/restore`). All follow the `Box::pin` with an owned `DbPool`
//! pattern so the returned future is `'static` (no borrowed state).

use std::sync::Arc;

use serde_json::{json, Value};
use uuid::Uuid;

use botlib::security::{CommandGuardError, SafeCommand};

use crate::ops::VmOps;
use crate::projects::ProjectRegistry;
use crate::tool_executor::{ToolHandler, ToolSchema, ToolSchemaExt};
use crate::types::{DbPool, VibeState, VibeToolResult, VibeUseCase};

fn handler<F>(f: F) -> ToolHandler
where
    F: Fn(DbPool, Value) -> futures::future::BoxFuture<'static, Result<Value, String>> + Send + Sync + Clone + 'static,
{
    Arc::new(move |args: Value, state: &dyn VibeState| {
        let pool = state.db_pool().clone();
        let args = args.clone();
        let f = f.clone();
        Box::pin(async move {
            let started = std::time::Instant::now();
            match f(pool, args).await {
                Ok(data) => VibeToolResult { success: true, data, error: None, latency_ms: started.elapsed().as_millis() as u64 },
                Err(e) => VibeToolResult { success: false, data: Value::Null, error: Some(e), latency_ms: started.elapsed().as_millis() as u64 },
            }
        })
    })
}

fn str_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .ok_or_else(|| format!("missing '{key}'"))
}

async fn do_probe(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let env = str_arg(&args, "env").unwrap_or_else(|_| "production".to_string());
    let report = VmOps::new(pool).probe_and_recover(pid, &env, false).await?;
    Ok(json!({ "probe": report }))
}

async fn do_restart(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let env = str_arg(&args, "env").unwrap_or_else(|_| "production".to_string());
    let report = VmOps::new(pool).probe_and_recover(pid, &env, true).await?;
    if !report.ok {
        return Err(format!("app unhealthy after restart: {report:?}"));
    }
    Ok(json!({ "restarted": true, "probe": report }))
}

async fn do_history(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let env = args.get("env").and_then(|v| v.as_str());
    let rows = ProjectRegistry::new(pool).list_deployments(pid, env)?;
    // #3588 — the request→deploy→rollback trace is validated offline against
    // the same records the rollback reads, so a broken chain is visible before
    // anyone rolls a production env back.
    let provenance = crate::change_trace::validate_trace(&rows);
    Ok(json!({ "deployments": rows, "provenance": provenance }))
}

async fn do_rollback(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let env = str_arg(&args, "env").unwrap_or_else(|_| "production".to_string());
    let index = args.get("index").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    let registry = ProjectRegistry::new(pool.clone());
    let rows = registry.list_deployments(pid, Some(&env))?;
    let target = rows
        .get(index)
        .ok_or_else(|| format!("deployment index {index} not found (have {})", rows.len()))?;
    // #3588 — only a recorded deploy can be restored; a rollback record names
    // an unknown revision and would break the provenance chain.
    crate::change_trace::validate_rollback_target(target, &env)?;
    let domain = target.get("domain").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let _redeploy = crate::publish::do_publish(
        json!({ "project_id": pid.to_string(), "env": env.clone(), "domain": domain }),
        pool.clone(),
    )
    .await?;
    let note = crate::change_trace::rollback_record(&env, target, index);
    registry.append_deployment(pid, &note).map_err(|e| format!("record rollback: {e}"))?;
    Ok(json!({
        "rolled_back": true,
        "to_index": index,
        "from": target,
        "redeployed": true,
        "rollback": note,
    }))
}

async fn do_backup_snapshot(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let env = str_arg(&args, "env").unwrap_or_else(|_| "production".to_string());
    let rec = crate::backups::Backups::new(pool).create_snapshot(pid, &env)?;
    Ok(json!({ "backup": rec }))
}

/// #2680 — fail-closed tenant check shared by `backup/export` and
/// `backup/restore`. A backup may only be exported or restored by the project
/// that owns it. The HTTP path enforces the same rule at `ops_api.rs:335`;
/// the tool path previously accepted a bare `backup_id` with no ownership
/// check, letting any caller read or overwrite another tenant's VM backup.
fn backup_access_allowed(backup_project_id: Uuid, caller_project_id: Uuid) -> bool {
    backup_project_id == caller_project_id
}

/// Fetch `backup_id` and deny access unless it belongs to `caller_project_id`.
/// Returns the record so both tools can carry an already-authorized backup.
fn scoped_backup(
    backups: &crate::backups::Backups,
    backup_id: Uuid,
    caller_project_id: Uuid,
) -> Result<crate::backups::BackupRecord, String> {
    let record = backups.get(backup_id)?;
    if backup_access_allowed(record.project_id, caller_project_id) {
        Ok(record)
    } else {
        Err(format!(
            "backup {backup_id} does not belong to project {caller_project_id}"
        ))
    }
}

async fn do_backup_export(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let bid = Uuid::parse_str(&str_arg(&args, "backup_id")?).map_err(|e| format!("invalid backup_id: {e}"))?;
    let backups = crate::backups::Backups::new(pool);
    // #2680 — authorize before any export/copy happens; fail closed.
    scoped_backup(&backups, bid, pid)?;
    let rec = backups.export_snapshot(bid)?;
    Ok(json!({ "backup": rec, "exported": true }))
}

async fn do_backup_list(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let rows = crate::backups::Backups::new(pool).list(pid)?;
    Ok(json!({ "backups": rows }))
}

async fn do_backup_restore(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let bid = Uuid::parse_str(&str_arg(&args, "backup_id")?).map_err(|e| format!("invalid backup_id: {e}"))?;
    let backups = crate::backups::Backups::new(pool.clone());
    // #2680 — authorize before any restore/mutation happens; fail closed.
    scoped_backup(&backups, bid, pid)?;
    let ops = VmOps::new(pool);
    let (rec, probe) = backups.restore(bid, &ops).await?;
    Ok(json!({ "backup": rec, "probe_after_restore": probe }))
}

fn params(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}

fn project_env_params() -> Value {
    params(
        json!({
            "project_id": { "type": "string" },
            "env": { "type": "string", "enum": ["development", "staging", "production"], "default": "production" }
        }),
        &["project_id"],
    )
}

/// #2680 — `backup_id` alone is not enough: `project_id` is required so the
/// handler can verify the backup belongs to the caller's tenant before it
/// exports or restores anything (missing key → schema validation fails closed).
fn id_params() -> Value {
    params(
        json!({
            "project_id": { "type": "string" },
            "backup_id": { "type": "string" }
        }),
        &["project_id", "backup_id"],
    )
}

fn history_params() -> Value {
    params(
        json!({
            "project_id": { "type": "string" },
            "env": { "type": "string", "enum": ["development", "staging", "production"] }
        }),
        &["project_id"],
    )
}

fn rollback_params() -> Value {
    params(
        json!({
            "project_id": { "type": "string" },
            "env": { "type": "string", "enum": ["development", "staging", "production"], "default": "production" },
            "index": { "type": "integer", "description": "0 = latest deployment, 1 = previous (default)" }
        }),
        &["project_id"],
    )
}

/// #1504 — bot TEST/PROD ops dispatched through the main binary's
/// git-monitor hook (the compile pipeline lives in the botserver crate).
fn bot_op_params() -> Value {
    params(
        json!({
            "project_id": { "type": "string" }
        }),
        &["project_id"],
    )
}

async fn do_bot_op(op: &str, pool: DbPool, args: Value) -> Result<Value, String> {
    let _ = pool; // the hook resolves its own connections
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?)
        .map_err(|e| format!("invalid project_id: {e}"))?;
    botcoresecrets::hooks::call_bot_project_ops(op, pid)?;
    Ok(json!({ "bot_op": op, "project_id": pid.to_string() }))
}

/// All ops tools: (name, schema, handler) triples for the registry.
pub fn ops_tools() -> Vec<(&'static str, ToolSchema, ToolHandler)> {
    let mut out: Vec<(&'static str, ToolSchema, ToolHandler)> = Vec::new();
    out.push((
        "vm/probe",
        ToolSchema::new("vm/probe", "Probe the health of a project env VM (liveness + HTTP check)")
            .with_parameters(project_env_params())
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_probe(pool, args))),
    ));
    out.push((
        "vm/restart",
        ToolSchema::new("vm/restart", "Restart a project env VM after a failed probe and re-probe")
            .with_parameters(project_env_params())
            .with_approval_if(true)
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_restart(pool, args))),
    ));
    out.push((
        "bot/run-test",
        ToolSchema::new(
            "bot/run-test",
            "Recompile a bot-kind project's TEST twin ({bot}-test) from the current workspace",
        )
        .with_parameters(bot_op_params())
        .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_bot_op("run-test", pool, args))),
    ));
    out.push((
        "bot/deploy-prod",
        ToolSchema::new(
            "bot/deploy-prod",
            "Promote the TEST release of a bot-kind project into the PROD bot layout and queue recompiles",
        )
        .with_parameters(bot_op_params())
        .with_approval_if(true)
        .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_bot_op("deploy-prod", pool, args))),
    ));
    out.push((
        "publish/history",
        ToolSchema::new("publish/history", "List the deployment history of a project env")
            .with_parameters(history_params())
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_history(pool, args))),
    ));
    out.push((
        "publish/rollback",
        ToolSchema::new("publish/rollback", "Roll back a project env to a previous deployment")
            .with_parameters(rollback_params())
            .with_approval_if(true)
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_rollback(pool, args))),
    ));
    out.push((
        "backup/snapshot",
        ToolSchema::new("backup/snapshot", "Create an Incus snapshot backup of the project env VM")
            .with_parameters(project_env_params())
            .with_approval_if(true)
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_backup_snapshot(pool, args))),
    ));
    out.push((
        "backup/export",
        ToolSchema::new("backup/export", "Export a snapshot off-machine into the stack backup directory")
            .with_parameters(id_params())
            .with_approval_if(true)
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_backup_export(pool, args))),
    ));
    out.push((
        "backup/list",
        ToolSchema::new("backup/list", "List backups of a project")
            .with_parameters(params(json!({ "project_id": { "type": "string" } }), &["project_id"]))
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_backup_list(pool, args))),
    ));
    out.push((
        "backup/restore",
        ToolSchema::new("backup/restore", "Restore a snapshot onto the VM and verify via health probe")
            .with_parameters(id_params())
            .with_approval_if(true)
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_backup_restore(pool, args))),
    ));
    out.push((
        "db/refresh-dev",
        ToolSchema::new("db/refresh-dev", "One-way data refresh: copy the project's production database into its _dev twin (DESTROYS all dev data; production is never modified)")
            .with_parameters(params(json!({ "project_id": { "type": "string" } }), &["project_id"]))
            .with_approval_if(true)
            .with_use_cases(vec![VibeUseCase::SoftwareDevelopment]),
        handler(|pool, args| Box::pin(do_refresh_dev(pool, args))),
    ));
    out
}

/// #1386 — one-way prod → dev data refresh via `pg_dump`/`psql` against the
/// project's two databases. The dev twin is wiped and repopulated; the
/// production database is only ever READ. Runs on the main PostgreSQL
/// instance through `psql` with the same credentials as botserver.
async fn do_refresh_dev(pool: DbPool, args: Value) -> Result<Value, String> {
    let pid = Uuid::parse_str(&str_arg(&args, "project_id")?).map_err(|e| format!("invalid project_id: {e}"))?;
    let registry = ProjectRegistry::new(pool.clone());
    let project = registry
        .get(pid)?
        .ok_or_else(|| format!("project {pid} not found"))?;
    let prod_db = crate::project_db::project_database_name(project.branch_id, &project.name, "production");
    let dev_db = crate::project_db::project_database_name(project.branch_id, &project.name, "test");
    // Ensure both exist before dumping.
    crate::project_db::ensure_project_database(&pool, project.branch_id, &project.name, "production")?;
    crate::project_db::ensure_project_database(&pool, project.branch_id, &project.name, "test")?;

    // Connection URLs built via `database_url_for` (rfind('/') segment
    // replacement); never logged.
    let prod_url = crate::project_db::database_url_for(&prod_db);
    let dev_url = crate::project_db::database_url_for(&dev_db);

    tokio::task::spawn_blocking(move || -> Result<Value, String> {
        // Dump production schema+data to a 0600 temp file, then restore into
        // dev. --clean drops objects before recreate so the dev twin is fully
        // replaced. --if-exists avoids errors on a fresh dev database.
        // #1447 S2 — the URLs come from `database_url_for`; a naive
        // `base.replace("botserver", db)` would corrupt a password that
        // contains "botserver". The dump file is pre-created 0600 — a
        // world-readable /tmp dump on a shared host leaks data.
        let dump_file = std::env::temp_dir().join(format!("gb-refresh-dev-{}.sql", uuid::Uuid::new_v4()));
        {
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&dump_file)
                    .map_err(|e| format!("create temp dump: {e}"))?;
            }
            #[cfg(not(unix))]
            {
                std::fs::File::create(&dump_file).map_err(|e| format!("create temp dump: {e}"))?;
            }
        }
        let dump = SafeCommand::new("pg_dump")
            .and_then(|c| c.arg("--dbname"))
            .and_then(|c| c.trusted_arg(&prod_url))
            .and_then(|c| c.arg("--file"))
            .and_then(|c| c.allow_path(dump_file.clone()).path_arg(&dump_file))
            .and_then(|c| c.arg("--no-owner"))
            .and_then(|c| c.arg("--no-privileges"))
            .and_then(|c| c.execute())
            .map_err(|e| match e {
                CommandGuardError::ExecutionFailed(message)
                    if message.contains("No such file") || message.contains("not found") =>
                {
                    "pg_dump not found on this host — install the PostgreSQL client tools"
                        .to_string()
                }
                other => format!("pg_dump spawn: {other}"),
            })?;
        if !dump.status.success() {
            if let Err(e) = std::fs::remove_file(&dump_file) {
                log::warn!("Vibe db/refresh-dev: remove failed dump file: {e}");
            }
            return Err(format!("pg_dump failed: {}", String::from_utf8_lossy(&dump.stderr)));
        }
        let restore = SafeCommand::new("psql")
            .and_then(|c| c.arg("--dbname"))
            .and_then(|c| c.trusted_arg(&dev_url))
            .and_then(|c| c.arg("--file"))
            .and_then(|c| c.allow_path(dump_file.clone()).path_arg(&dump_file))
            .and_then(|c| c.arg("--set"))
            .and_then(|c| c.arg("ON_ERROR_STOP=on"))
            .and_then(|c| c.execute())
            .map_err(|e| match e {
                CommandGuardError::ExecutionFailed(message)
                    if message.contains("No such file") || message.contains("not found") =>
                {
                    "psql not found on this host — install the PostgreSQL client tools"
                        .to_string()
                }
                other => format!("psql spawn: {other}"),
            })?;
        let stderr = String::from_utf8_lossy(&restore.stderr).to_string();
        if let Err(e) = std::fs::remove_file(&dump_file) {
            log::warn!("Vibe db/refresh-dev: remove dump file after restore: {e}");
        }
        if !restore.status.success() {
            return Err(format!("restore into {dev_db} failed: {stderr}"));
        }
        log::info!("Vibe db/refresh-dev {pid}: {prod_db} → {dev_db} complete");
        Ok(json!({
            "refreshed": true,
            "from": prod_db,
            "to": dev_db,
            "direction": "production → dev (one-way)",
            "warning": "all previous dev data was replaced",
        }))
    })
    .await
    .map_err(|e| format!("refresh task: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_access_same_tenant_allowed() {
        let tenant = Uuid::new_v4();
        assert!(backup_access_allowed(tenant, tenant));
    }

    #[test]
    fn backup_access_denies_cross_tenant_for_export_and_restore() {
        let tenant_a = Uuid::new_v4();
        let tenant_b = Uuid::new_v4();
        // export: tenant B must not export tenant A's backup (read/copy out).
        assert!(!backup_access_allowed(tenant_a, tenant_b));
        // restore: tenant A must not restore over tenant B's VM (mutation).
        assert!(!backup_access_allowed(tenant_b, tenant_a));
    }
}
