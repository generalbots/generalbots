//! background - extracted from bootstrap.rs

use crate::core::bot::BotOrchestrator;
#[cfg(feature = "llm")]
use crate::llm::local::ensure_llama_servers_running;
use botcore::shared::state::AppState;
use log::{error, info, trace};
use std::sync::Arc;

use super::drive_monitors::{start_drive_compiler, start_drive_monitors};

#[cfg(all(feature = "drive", feature = "vibe"))]
use super::git_bot_monitor::{run_archive_pass, run_import_pass, start as start_git_bot_monitor};

/// Runs every 5 minutes and promotes trialing `billing_recurring` rows whose
/// trial period has ended to `active` at the plan price, generating the first
/// invoice (issue #778). The signup flow writes trials straight to the DB, so
/// this DB-driven job is the only path that converts them to paid.
fn start_trial_promotion_guard(app_state: Arc<AppState>) {
    #[cfg(feature = "billing")]
    {
        let pool = app_state.conn.clone();
        tokio::spawn(async move {
            info!("Billing trial promotion guard started (every 5 minutes)");
            loop {
                match pool.get() {
                    Ok(mut conn) => {
                        if let Err(e) =
                            botbilling::lifecycle::promote_expired_trials_in_db(&mut conn)
                        {
                            error!("Billing trial promotion failed: {}", e);
                        }
                    }
                    Err(e) => error!("Billing trial promotion pool error: {}", e),
                }
                tokio::time::sleep(tokio::time::Duration::from_secs(300)).await;
            }
        });
    }
    #[cfg(not(feature = "billing"))]
    std::hint::black_box(app_state);
}

/// Runs at boot and every 15 minutes, recomputing plan identity and
/// over-limit usage so grandfathering and plan-review state stay current
/// (#4651). Uses the existing background maintenance path; no admin route is
/// required to keep the audit state fresh.
fn start_entitlement_reconciliation_guard(app_state: Arc<AppState>) {
    #[cfg(feature = "billing")]
    {
        let pool = app_state.conn.clone();
        tokio::spawn(async move {
            info!("Entitlement reconciliation maintenance job started (every 15 minutes)");
            loop {
                let scan_pool = pool.clone();
                match tokio::task::spawn_blocking(move || {
                    botbilling::entitlements::reconcile_entitlements_with_pool(&scan_pool)
                })
                .await
                {
                    Ok(Ok(report)) => info!(
                        "Entitlement reconciliation: orgs={} overages={} plan_reviews={} cleared_overages={} cleared_plan_reviews={}",
                        report.orgs_scanned,
                        report.overages.len(),
                        report.plan_reviews.len(),
                        report.cleared_overages,
                        report.cleared_plan_reviews
                    ),
                    Ok(Err(error)) => error!("Entitlement reconciliation failed: {}", error),
                    Err(error) => error!("Entitlement reconciliation task failed: {}", error),
                }
                tokio::time::sleep(tokio::time::Duration::from_secs(900)).await;
            }
        });
    }
    #[cfg(not(feature = "billing"))]
    std::hint::black_box(app_state);
}

/// Runs every 5 minutes and cleans provisional rows owned by abandoned
/// unverified signup attempts (#4649). Deferred allocation prevents new rows;
/// this sweep drains legacy in-flight attempts.
#[cfg(feature = "saas")]
fn start_signup_cleanup_sweep(app_state: Arc<AppState>) {
    let pool = app_state.conn.clone();
    tokio::spawn(async move {
        info!("Signup provisional cleanup sweep started (every 5 minutes)");
        loop {
            match pool.get() {
                Ok(mut conn) => match botcloud::resume::sweep_provisional_cleanup(
                    &mut conn,
                    chrono::Utc::now(),
                    50,
                ) {
                    Ok(summary) if summary.attempted > 0 => info!(
                        "Signup cleanup sweep: attempted={} cleaned={} failed={}",
                        summary.attempted, summary.cleaned, summary.failed
                    ),
                    Ok(_) => {}
                    Err(e) => error!("Signup cleanup sweep failed: {}", e),
                },
                Err(e) => error!("Signup cleanup sweep pool error: {}", e),
            }
            tokio::time::sleep(tokio::time::Duration::from_secs(300)).await;
        }
    });
}

#[cfg(not(feature = "saas"))]
fn start_signup_cleanup_sweep(app_state: Arc<AppState>) {
    std::hint::black_box(app_state);
}

pub async fn start_background_services(
    app_state: Arc<AppState>,
    _pool: &botcore::shared::utils::DbPool,
) {
    use botcore::shared::memory_monitor::{log_process_memory, start_memory_monitor};

    // Resume workflows after server restart
    if let Err(e) = crate::basic::keywords::orchestration::resume_workflows_on_startup(Arc::new(
        crate::basic::AppStateBasicRuntime(app_state.clone()),
    ))
    .await
    {
        log::warn!("Failed to resume workflows on startup: {}", e);
    }

    #[cfg(feature = "tasks")]
    {
        let tasks_state = Arc::new(crate::tasks::TasksState {
            pool: app_state.conn.clone(),
            run_command: Arc::new(|_cmd: &str, _args: &[&str]| -> Result<String, String> {
                Ok("stub".to_string())
            }),
            call_llm: Arc::new(
                |_sys: &str,
                 _prompt: &str|
                 -> std::pin::Pin<
                    Box<dyn std::future::Future<Output = Result<String, String>> + Send>,
                > { Box::pin(async { Ok("stub".to_string()) }) },
            ),
            get_config: Arc::new(|_key: &str| -> Result<String, String> { Ok("stub".to_string()) }),
            cache_get: Arc::new(
                |_key: String| -> std::pin::Pin<
                    Box<dyn std::future::Future<Output = Result<Option<String>, String>> + Send>,
                > { Box::pin(async { Ok(None) }) },
            ),
            cache_set: Arc::new(
                |_key: String,
                 _value: String,
                 _ttl: Option<u64>|
                 -> std::pin::Pin<
                    Box<dyn std::future::Future<Output = Result<(), String>> + Send>,
                > { Box::pin(async { Ok(()) }) },
            ),
        });
        let task_scheduler = Arc::new(crate::tasks::scheduler::TaskScheduler::new(tasks_state));
        task_scheduler.start();
    }

    #[cfg(any(feature = "research", feature = "llm"))]
    if let Err(e) = crate::core::kb::ensure_crawler_service_running(app_state.clone()).await {
        log::warn!("Failed to start website crawler service: {}", e);
    }

    // Start memory monitoring - check every 30 seconds, warn if growth > 50MB
    start_memory_monitor(30, 50);
    info!("Memory monitor started");
    log_process_memory();

    let bot_orchestrator = BotOrchestrator::new(app_state.clone());
    if let Err(e) = bot_orchestrator.mount_all_bots() {
        error!("Failed to mount bots: {}", e);
    }

    #[cfg(feature = "llm")]
    {
        let app_state_for_llm = app_state.clone();
        trace!("ensure_llama_servers_running starting...");
        if let Err(e) = ensure_llama_servers_running(app_state_for_llm).await {
            error!("Failed to start LLM servers: {}", e);
        }
        trace!("ensure_llama_servers_running completed");
    }

    // Start DriveMonitor for S3/OtterIO file watching and syncing
    #[cfg(feature = "drive")]
    start_drive_monitors(app_state.clone(), _pool).await;

    // Start DriveCompiler to compile .bas files from drive_files table
    #[cfg(feature = "drive")]
    start_drive_compiler(app_state.clone()).await;

    // #1640 — Trash retention: purge rows whose 30-day `expires_at` elapsed.
    #[cfg(feature = "drive")]
    crate::drive::drive_handlers::spawn_trash_purge(app_state.clone());

    // #1645 — terminal audit retention (90 days).
    #[cfg(feature = "chat")]
    crate::main_module::routes::computer_use_routes::spawn_terminal_audit_purge(app_state.clone());

    // Reform #1500/#1501/#1502 — Vibe git bot monitor: bot sources come from
    // Forgejo (one repo per project in the branch org) instead of Drive. The
    // import pass moves legacy Drive sources into git once (idempotent), then
    // the monitor git-pulls into work/ and feeds the existing compile pipeline.
    #[cfg(all(feature = "drive", feature = "vibe"))]
    {
        let pool_for_vibe = _pool.clone();
        let state_for_import = app_state.clone();
        tokio::spawn(async move {
            botvibe::bootstrap_backfill::backfill_default_projects(pool_for_vibe.clone()).await;
            run_import_pass(state_for_import.clone(), pool_for_vibe.clone()).await;
            // #1501 step 3 — once imports are verified, move the legacy Drive
            // source prefixes to the archive prefix (reversible, never deleted).
            run_archive_pass(state_for_import, pool_for_vibe).await;
        });
        start_git_bot_monitor(app_state.clone(), _pool.clone()).await;
        register_vibe_bootstrap_hook(_pool.clone());
    }

    // Start billing trial promotion (trialing -> active + first invoice)
    // Channel event subscriptions (#1507): tools declared with
    // `ON EVENT "…" CALL "…"` run when a channel publishes the event.
    crate::main_module::event_dispatcher::start_event_dispatcher(app_state.clone());

    start_trial_promotion_guard(app_state.clone());
    start_entitlement_reconciliation_guard(app_state.clone());
    start_signup_cleanup_sweep(app_state.clone());

    // #1813 — the weekly notification digest. Without this the `email_digest`
    // checkbox was persisted but never acted on.
    #[cfg(feature = "digest")]
    crate::main_module::settings_digest::spawn(app_state.clone());

    // #3298 — the outbound mail spool had no drain: `delivery::drain_due` was
    // called only by its own tests, so a message accepted while the relay was
    // down stayed in `data/email/outbound-queue/` for good even though the
    // composer answered that it "will be sent automatically". The task retries
    // each due message through the account that produced it, every minute.
    #[cfg(feature = "mail")]
    {
        let spool = botemail::delivery::MailSpool::new(botemail::delivery::spool_dir());
        let _ = botemail::spool_drain::spawn(app_state.conn.clone(), spool);
    }

    // start_config_watcher(app_state.clone()).await;
}

/// Reform #1500 — signup hook: creates the branch's default-bot Vibe project
/// (and its PROD/TEST bot rows) when `create_cloud_workspace_inner` fires in
/// botcloud.botcloud cannot depend on botvibe, so the main binary registers
/// this closure and the signup flow invokes it through the hook registry.
#[cfg(all(feature = "drive", feature = "vibe"))]
fn register_vibe_bootstrap_hook(pool: botcore::shared::utils::DbPool) {
    let hook: botcoresecrets::hooks::WorkspaceBootstrapHook =
        std::sync::Arc::new(move |branch_id, name| {
            botvibe::bootstrap::ensure_branch_default_project(&pool, branch_id, branch_id, &name)
                .map(|_| ())
        });
    botcoresecrets::hooks::register_workspace_bootstrap_hook(hook);
}
