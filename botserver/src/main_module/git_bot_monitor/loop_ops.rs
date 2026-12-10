//! Reform #1502/#1504 — git monitor loop, hooks dispatch and Drive import.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use botcore::shared::state::AppState;
use botcore::shared::utils::{get_work_path, DbPool};
use botlib::security::redact::redact_url_userinfo;
use diesel::prelude::*;
use uuid::Uuid;

use botcoresecrets::hooks as vibe_hooks;

use super::core::{
    alm_repo, copy_dir_recursive, ensure_checkout_with_heal, materialize_checkout, run_git,
    MonitoredBot,
};

const DEFAULT_MONITOR_SECS: u64 = 15;

/// The monitor cadence is an application policy, not deployment configuration.
/// Keep it in code so a production process cannot be silently retuned by an
/// unvalidated `GB_VIBE_*` environment variable (#3246).
fn monitor_interval_secs() -> u64 {
    DEFAULT_MONITOR_SECS
}

pub(crate) fn list_monitored_bots(pool: &DbPool) -> Vec<MonitoredBot> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        branch_slug: Option<String>,
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            log::error!("[git_monitor] pool: {e}");
            return Vec::new();
        }
    };
    diesel::sql_query(
        "SELECT vp.id, vp.name, br.slug AS branch_slug \
         FROM vibe_projects vp \
         LEFT JOIN branches br ON br.id = vp.branch_id \
         WHERE vp.project_type = 'bot' AND vp.source_control = 'git'",
    )
    .load::<Row>(&mut conn)
    .map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    )
    .into_iter()
    .map(|row| MonitoredBot {
        repo_slug: alm_repo(&row.name),
        project_id: row.id,
        branch_slug: row.branch_slug,
        name: row.name,
    })
    .collect()
}

pub(crate) fn resolve_branch_id(pool: &DbPool, branch_slug: &str) -> Uuid {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(_) => return Uuid::nil(),
    };
    diesel::sql_query("SELECT id FROM branches WHERE slug = $1 LIMIT 1")
        .bind::<diesel::sql_types::Text, _>(branch_slug)
        .get_result::<Row>(&mut conn)
        .map(|r| r.id)
        .unwrap_or_else(|_| Uuid::nil())
}

/// #1475 — queue the materialized `.bas` paths for compilation.
///
/// These used to be queued by bumping `drive_files.etag` with the git commit
/// sha, which was wrong twice over: `drive_files` is the *Drive* inventory (the
/// DriveMonitor legitimately owns its `etag` as an S3 ETag, and the git monitor
/// was clobbering it), and the compiler only recorded a version after a
/// successful compile, so a broken script was re-queued on every tick. Scripts
/// now go to `bot_scripts`, which separates the version being compiled from the
/// version that last compiled and backs off on failure.
///
/// `bot_name` is derived from the object key rather than threaded through the
/// five call sites: a materialized path looks like
/// `{branch}.gbai/{bot}.gbdialog/tools/foo.bas`.
pub(crate) fn mark_for_compile(pool: &DbPool, branch_id: Uuid, paths: &[String], etag: &str) {
    let repo = botdrive::BotScriptsRepository::new(pool.clone());
    let mut queued = 0usize;
    for fp in paths {
        if !botdrive::BotScriptsRepository::is_compilable_path(fp) {
            continue;
        }
        let bot_name = bot_name_from_path(fp);
        match repo.enqueue(branch_id, &bot_name, fp, botdrive::SourceKind::Git, etag) {
            Ok(true) => queued += 1,
            Ok(false) => {}
            Err(e) => log::warn!("[git_monitor] bot_scripts enqueue {fp}: {e}"),
        }
    }
    if queued > 0 {
        botlog::safe_info!("[git_monitor] queued {queued} script(s) for compile (commit {etag})");
    }
}

/// `{branch}.gbai/{bot}.gbdialog/...` -> `{bot}`.
fn bot_name_from_path(path: &str) -> String {
    path.split('/')
        .nth(1)
        .map(|s| s.trim_end_matches(".gbdialog").to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".to_string())
}

fn sync_one(pool: &DbPool, project: &MonitoredBot, work_root: &Path) {
    let branch_slug = match project
        .branch_slug
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        Some(slug) => slug.trim().to_string(),
        None => {
            log::debug!(
                "[git_monitor] project {} has no branch slug — skipped",
                project.name
            );
            return;
        }
    };
    let branch_id = resolve_branch_id(pool, &branch_slug);
    let org = if branch_id.is_nil() {
        botvibe::bootstrap::alm_org_from_slug(&branch_slug)
    } else {
        botvibe::vm_lifecycle::VmLifecycle::alm_org(branch_id)
    };
    // Self-healing checkout: a missing Forgejo repo is provisioned from the
    // deployed PROD sources (#1503 backfill) instead of warn-looping forever.
    let checkout = match ensure_checkout_with_heal(pool, project, &org) {
        Ok(c) => c,
        Err(e) => {
            // #2860: a clone/checkout error may echo a legacy token-bearing
            // remote URL — strip it before the warning reaches the log.
            log::warn!(
                "[git_monitor] checkout {}/{}: {}",
                org,
                project.repo_slug,
                redact_url_userinfo(&e)
            );
            return;
        }
    };
    // Fetch and compare without touching the working tree on no-op ticks.
    if let Err(e) = run_git(&checkout, &["fetch", "origin", "main"]) {
        log::debug!(
            "[git_monitor] fetch {}/{}: {}",
            org,
            project.repo_slug,
            redact_url_userinfo(&e)
        );
        return;
    }
    let local = run_git(&checkout, &["rev-parse", "HEAD"]).map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    );
    let remote = run_git(&checkout, &["rev-parse", "origin/main"]).map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    );
    let remote = remote.trim().to_string();
    if remote.is_empty() {
        return; // empty remote (new repo) — nothing to pull yet
    }
    if local.trim() == remote {
        return; // already in sync
    }
    if let Err(e) = run_git(&checkout, &["reset", "--hard", "origin/main"]) {
        log::warn!(
            "[git_monitor] reset {}/{}: {}",
            org,
            project.repo_slug,
            redact_url_userinfo(&e)
        );
        return;
    }
    log::info!(
        "[git_monitor] {} pulled to {}",
        project.name,
        checkout.display()
    );

    // PROD layout follows main (git is the deployable truth); the TEST twin
    // mirrors the same content — Run re-materializes from the workspace.
    let branch_id = resolve_branch_id(pool, &branch_slug);
    match materialize_checkout(&checkout, work_root, &branch_slug, &project.name) {
        Ok(paths) => mark_for_compile(pool, branch_id, &paths, &remote),
        Err(e) => log::error!("[git_monitor] materialize {}: {e}", project.name),
    }
    let test_bot = format!("{}-test", project.name);
    match materialize_checkout(&checkout, work_root, &branch_slug, &test_bot) {
        Ok(paths) => mark_for_compile(pool, branch_id, &paths, &remote),
        Err(e) => log::error!("[git_monitor] materialize {test_bot}: {e}"),
    }
}

/// Copy the TEST materialization over the PROD layout and queue recompiles —
/// the #1504 "deploy copies all to the default bot" step.
fn promote_test_to_prod(
    pool: &DbPool,
    branch_slug: &str,
    bot_name: &str,
    etag: &str,
) -> Result<(), String> {
    let work_root = PathBuf::from(get_work_path());
    let base = work_root.join(format!("{branch_slug}.gborg/{branch_slug}.gbai"));
    let src = base.join(format!("{}-test.gbdialog", bot_name));
    let dst = base.join(format!("{bot_name}.gbdialog"));
    if !src.is_dir() {
        return Err(format!(
            "no TEST materialization for {bot_name} — run the project first"
        ));
    }
    // Replace PROD content with the TEST release (mirrors site promote).
    if dst.is_dir() {
        std::fs::remove_dir_all(&dst).map_err(|e| format!("clear prod layout: {e}"))?;
    }
    copy_dir_recursive(&src, &dst).map_err(|e| format!("promote: {e}"))?;

    let mut paths = Vec::new();
    for entry in std::fs::read_dir(&dst).map_err(|e| format!("read prod layout: {e}"))? {
        let entry = entry.map_err(|e| format!("entry: {e}"))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".bas") {
            let tool = name.trim_end_matches(".bas").to_string();
            paths.push(format!("{branch_slug}.gbai/{bot_name}.gbdialog/{tool}.bas"));
        }
    }
    let branch_id = resolve_branch_id(pool, branch_slug);
    mark_for_compile(pool, branch_id, &paths, etag);
    log::info!("[git_monitor] {bot_name}: TEST → PROD promotion queued");
    Ok(())
}

fn find_project(pool: &DbPool, project_id: Uuid) -> Result<MonitoredBot, String> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        branch_slug: Option<String>,
    }
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "SELECT vp.id, vp.name, br.slug AS branch_slug \
         FROM vibe_projects vp \
         LEFT JOIN branches br ON br.id = vp.branch_id \
         WHERE vp.id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(project_id)
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(|e| format!("project lookup: {e}"))?
    .map(|row| MonitoredBot {
        repo_slug: alm_repo(&row.name),
        project_id: row.id,
        branch_slug: row.branch_slug,
        name: row.name,
    })
    .ok_or_else(|| format!("project {project_id} not found"))
}

/// Re-materialize the TEST twin from the agent workspace right now (#1504
/// Run): the workspace IS the dev state; the checkout only provides history.
fn run_test_from_workspace(pool: &DbPool, project: &MonitoredBot) -> Result<(), String> {
    let branch_slug = project
        .branch_slug
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "project has no branch slug".to_string())?;
    let workspace = botvibe::harness::workspace_root().join(&project.repo_slug);
    if !workspace.is_dir() {
        return Err(format!(
            "workspace '{}' missing — open the project in Vibe first",
            workspace.display()
        ));
    }
    let work_root = PathBuf::from(get_work_path());
    let test_bot = format!("{}-test", project.name);
    let commit = run_git(&workspace, &["rev-parse", "HEAD"]).unwrap_or_else(|_| "work".to_string());
    let paths = materialize_checkout(&workspace, &work_root, branch_slug.trim(), &test_bot)?;
    mark_for_compile(
        pool,
        resolve_branch_id(pool, &branch_slug),
        &paths,
        commit.trim(),
    );
    log::info!("[git_monitor] {} RUN → TEST twin recompiled", project.name);
    Ok(())
}

/// Dispatch table for the #1504 hooks ("run-test" | "deploy-prod").
fn dispatch_bot_op(pool: &DbPool, op: &str, project_id: Uuid) -> Result<(), String> {
    let project = find_project(pool, project_id)?;
    match op {
        "run-test" => run_test_from_workspace(pool, &project),
        "deploy-prod" => {
            let branch_slug = project
                .branch_slug
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "project has no branch slug".to_string())?;
            // A deploy always ships the committed state: push any uncommitted
            // workspace edits first so PROD == git HEAD.
            let workspace = botvibe::harness::workspace_root().join(&project.repo_slug);
            if let Err(e) = run_git(&workspace, &["add", "-A"]) {
                log::warn!(
                    "[git_monitor] deploy {}: git add failed: {}",
                    project.name,
                    redact_url_userinfo(&e)
                );
            }
            if let Err(e) = run_git(
                &workspace,
                &[
                    "-c",
                    "user.name=Vibe Agent",
                    "-c",
                    "user.email=vibe@gbo.local",
                    "commit",
                    "-m",
                    &format!("Deploy {}", project.name),
                ],
            ) {
                log::warn!(
                    "[git_monitor] deploy {}: git commit failed: {}",
                    project.name,
                    redact_url_userinfo(&e)
                );
            }
            if let Err(e) = run_git(&workspace, &["push", "origin", "HEAD:main"]) {
                log::warn!(
                    "[git_monitor] deploy {}: git push failed: {}",
                    project.name,
                    redact_url_userinfo(&e)
                );
            }
            let etag = run_git(&workspace, &["rev-parse", "HEAD"])
                .unwrap_or_else(|_| "deploy".to_string());
            promote_test_to_prod(pool, branch_slug.trim(), &project.name, etag.trim())
        }
        other => Err(format!("unknown bot project op '{other}'")),
    }
}

/// Background loop: every tick syncs every monitored project.
pub async fn start(app_state: Arc<AppState>, pool: DbPool) {
    let secs = monitor_interval_secs();

    // The monitor is only useful when the ALM (Forgejo) it pulls from is
    // actually reachable. In local dev the ALM container is usually absent,
    // so attempting the clone/provision loop every tick only spams the log
    // with "repository not found" warnings and never succeeds.
    let (alm_base, alm_token, _) = botcoresecrets::alm_config();
    if alm_base.is_empty() || alm_token.is_empty() {
        log::info!("[git_monitor] ALM not configured (secret/gbo/alm) — monitor disabled");
        return;
    }
    let health_url = format!("{}/api/v1/version", alm_base.trim_end_matches('/'));
    let reachable = if let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
    {
        client
            .get(&health_url)
            .send()
            .await
            .map(|resp| resp.status().is_success() || resp.status().as_u16() < 500)
            .unwrap_or(false)
    } else {
        false
    };
    if !reachable {
        log::info!(
            "[git_monitor] ALM at {} is not reachable — monitor disabled",
            alm_base
        );
        return;
    }

    register_hooks(pool.clone(), app_state.clone());
    tokio::spawn(async move {
        log::info!(
            "[git_monitor] started (interval {secs}s) — bot sources come from git, not Drive"
        );
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
            let work_root = PathBuf::from(get_work_path());
            let projects = list_monitored_bots(&pool);
            let mut synced: HashSet<Uuid> = HashSet::new();
            for project in &projects {
                if !synced.insert(project.project_id) {
                    continue;
                }
                let pool_for_task = pool.clone();
                let work_root_for_task = work_root.clone();
                let project_for_task = project.clone();
                if let Err(e) = tokio::task::spawn_blocking(move || {
                    sync_one(&pool_for_task, &project_for_task, &work_root_for_task)
                })
                .await
                {
                    log::warn!("[git_monitor] sync task for {} panicked: {e}", project.name);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{monitor_interval_secs, DEFAULT_MONITOR_SECS};

    #[test]
    fn monitor_interval_uses_the_code_default() {
        std::env::set_var("GB_VIBE_GIT_MONITOR_SECS", "5");
        assert_eq!(monitor_interval_secs(), DEFAULT_MONITOR_SECS);
        std::env::remove_var("GB_VIBE_GIT_MONITOR_SECS");
    }
}

/// Register the #1504/#1500 hooks on the main binary.
fn register_hooks(pool: DbPool, _state: Arc<AppState>) {
    let ops_pool = pool.clone();
    let ops: vibe_hooks::BotProjectOpsHook =
        Arc::new(move |op, project_id| dispatch_bot_op(&ops_pool, op, project_id));
    vibe_hooks::register_bot_project_ops_hook(ops);
    log::info!("[git_monitor] hooks registered (run-test / deploy-prod)");
}
