use super::*;

#[tokio::main]
pub(super) async fn boot(args: Vec<String>) -> std::io::Result<()> {
    use main_module::{
        init_database, init_logging_and_i18n, load_config, parse_cli_args, run_axum_server,
        run_bootstrap, start_background_services, BootstrapProgress,
    };
    #[cfg(not(feature = "security"))]
    pub(super) fn set_global_panic_hook() {}

    set_global_panic_hook();

    // The provisioner also makes TLS requests during the first install.
    if let Err(e) = rustls::crypto::ring::default_provider().install_default() {
        warn!("rustls provider install failed: {e:?}");
    }

    if let Err(error) = crate::scale_runtime::init_from_args(&args) {
        eprintln!("botserver: {error}");
        return Err(std::io::Error::other(error));
    }
    let no_ui = args.contains(&"--noui".to_string());

    // #2094 — the CLI language comes from `--lang`/`LANG`; log lines stay
    // English, only the text printed for the operator is translated.
    main_module::cli_locale::init_from_args(&args);

    crate::main_module::handle_security_command(&args).await;

    // First-run wizard (desktop-local): provision the bundled components in
    // dependency order and exit. The wizard then starts the normal sidecar.
    // Rootless Unix installs need a stable credential directory: the old
    // per-process temp fallback made the provisioner write Vault credentials
    // that the subsequent botserver process could not read.
    if args.iter().any(|arg| arg == "--provision-stack") {
        if std::env::var_os("GB_SECRET_DIR").is_none() {
            let stack = std::env::var_os("BOTSERVER_STACK_PATH")
                .or_else(|| std::env::var_os("GBO_STACK_PATH"))
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(botcore::shared::utils::get_stack_path())
                });
            std::env::set_var("GB_SECRET_DIR", stack.join("conf/vault/credentials"));
        }
        return crate::main_module::wizard_provision::run().await;
    }

    #[cfg(feature = "console")]
    let no_console = args.contains(&"--noconsole".to_string());

    #[cfg(not(feature = "console"))]
    let no_console = true;

    if std::env::var("GBO_NO_DOTENV").as_deref() != Ok("1") {
        if let Ok(stack) = std::env::var("BOTSERVER_STACK_PATH") {
            let path = std::path::PathBuf::from(stack).join(".env");
            if let Err(e) = dotenvy::from_path(path) {
                warn!("stack .env load failed: {e}");
            }
        } else if let Err(e) = dotenvy::dotenv() {
            warn!("local .env load failed: {e}");
        }
    }
    // A stack still on the former HashiCorp Vault storage is moved to OpenBao
    // here, before any secrets client exists: a client made earlier would
    // keep the former token and read defaults instead of the real secrets.
    let openbao_notes = botcore::package_manager::openbao_boot::prepare(std::path::Path::new(
        &botcore::shared::utils::get_stack_path(),
    ))
    .await;
    // Windows desktop: the server's own limited Vault token, before any reader
    // of VAULT_TOKEN runs (it is no longer kept in `.env`).
    #[cfg(windows)]
    botcore::package_manager::server_token::load_early(std::path::Path::new(
        &botcore::shared::utils::get_stack_path(),
    ));
    // The scoped token the first-run provisioner stored (#2498); a token
    // already in the environment wins.
    if let Err(e) = botcorepkg::installer_vault::secret_store::load_token_into_env() {
        warn!("Could not load the scoped Vault token: {e}");
    }

    let stack = botcore::shared::utils::get_stack_path();
    let vault_init_path_early = std::path::PathBuf::from(format!("{}/conf/vault/init.json", stack));
    let vault_addr = std::env::var("VAULT_ADDR").unwrap_or(Default::default());
    let is_remote_vault = !vault_addr.is_empty()
        && !vault_addr.contains("localhost")
        && !vault_addr.contains("127.0.0.1");

    let bootstrap_ready = is_remote_vault
        || (vault_init_path_early.is_file() && botcoresecrets::vault_token().is_some());

    if bootstrap_ready {
        if let Err(e) = botcore::shared::utils::init_secrets_manager().await {
            warn!(
                "Failed to initialize SecretsManager: {}. Falling back to env vars.",
                e
            );
        } else {
            info!("Secrets loaded from Vault");
        }
    } else {
        trace!("Bootstrap not complete - skipping early SecretsManager init");
    }

    // #1968 — resolve the peer-node configuration once, after the secrets
    // manager is ready, so Vault `secret/gbo/peer` is read before the first
    // request. Only the source of each key is logged, never a value.
    crate::core::peer_network::log_startup_configuration();

    let noise_filters = crate::main_module::get_noise_filters();

    let rust_log = match std::env::var("RUST_LOG") {
        Ok(existing) if !existing.is_empty() => format!("{},{}", existing, noise_filters),
        _ => format!("info,{}", noise_filters),
    };
    // Test mold+incremental build

    std::env::set_var("RUST_LOG", &rust_log);

    init_logging_and_i18n(no_console, no_ui);
    openbao_notes.emit();

    let (progress_tx, _progress_rx) = tokio::sync::mpsc::unbounded_channel::<BootstrapProgress>();
    let (state_tx, _state_rx) =
        tokio::sync::mpsc::channel::<Arc<botcore::shared::state::AppState>>(1);

    if args.len() > 1 {
        let command = &args[1];
        match command.as_str() {
            "install" | "remove" | "list" | "status" | "start" | "stop" | "restart"
            | "rotate-secret" | "rotate-secrets" | "vault" | "audit" | "--version" | "-v"
            | "--help" | "-h" => match crate::core::package_manager::cli::run().await {
                Ok(_) => return Ok(()),
                Err(e) => {
                    eprintln!("CLI error: {e}");
                    return Err(std::io::Error::other(format!("CLI command failed: {e}")));
                }
            },
            _ => {}
        }
    }

    let ui_handle: Option<std::thread::JoinHandle<()>> = if !no_console && !no_ui {
        #[cfg(feature = "console")]
        {
            let progress_rx = Arc::new(tokio::sync::Mutex::new(_progress_rx));
            let state_rx = Arc::new(tokio::sync::Mutex::new(_state_rx));

            Some(
                std::thread::Builder::new()
                    .name("ui-thread".to_string())
                    .spawn(move || {
                        let mut ui = crate::console::XtreeUI::new();
                        ui.set_progress_channel(progress_rx);
                        ui.set_state_channel(state_rx);

                        if let Err(e) = ui.start_ui() {
                            eprintln!("UI error: {e}");
                        }
                    })
                    .map_err(|e| {
                        std::io::Error::other(format!("Failed to spawn UI thread: {}", e))
                    })?,
            )
        }
        #[cfg(not(feature = "console"))]
        {
            if !no_console {
                eprintln!("Console feature not compiled. Rebuild with --features console or use --noconsole to suppress this message");
            }
            None
        }
    } else {
        None
    };

    let (install_mode, tenant) = parse_cli_args(&args);

    if let Some(idx) = args.iter().position(|a| a == "--stack-path") {
        if let Some(path) = args.get(idx + 1) {
            std::env::set_var("BOTSERVER_STACK_PATH", path);
            std::env::set_var("GBO_STACK_PATH", path);
            info!("Using custom stack path: {}", path);
        }
    }

    // #2590 — Initialize internal service mTLS before any internal HTTP client
    // is built; desktop-local / localhost installs stay on plain loopback.
    #[cfg(feature = "security")]
    main_module::init_tls::init_internal_tls(&install_mode, is_remote_vault);

    let _cfg = run_bootstrap(install_mode, tenant, &progress_tx).await?;
    #[cfg(windows)]
    {
        let stack = std::path::PathBuf::from(botcore::shared::utils::get_stack_path());
        if let Err(e) = tokio::task::spawn_blocking(move || {
            botcore::package_manager::server_token::ensure_scoped_token(&stack)
        })
        .await
        {
            log::debug!("scoped token background task failed: {e}");
        }
    }

    trace!("Bootstrap config phase complete");
    trace!("Reloading dotenv...");
    if std::env::var("GBO_NO_DOTENV").as_deref() != Ok("1") {
        if let Ok(stack) = std::env::var("BOTSERVER_STACK_PATH") {
            let path = std::path::PathBuf::from(stack).join(".env");
            if let Err(e) = dotenvy::from_path(path) {
                warn!("stack .env reload failed: {e}");
            }
        } else if let Err(e) = dotenvy::dotenv() {
            warn!("local .env reload failed: {e}");
        }
    }

    let pool = init_database(&progress_tx).await?;
    info!("Database initialized - PostgreSQL connected");

    let refreshed_cfg = load_config(&pool).await?;
    // #3382 — the operator command only needs the database and Drive.
    // Keep it ahead of the web boot so it never initializes other integrations.
    #[cfg(feature = "sampledata")]
    if args.get(1).map(String::as_str) == Some("sampledata") {
        #[cfg(feature = "drive")]
        let drive = if args.get(2).map(String::as_str) == Some("enable")
            && refreshed_cfg.drive.is_valid()
        {
            let cfg = &refreshed_cfg.drive;
            match crate::drive::s3_repository::S3Repository::new(
                &cfg.endpoint,
                &cfg.access_key,
                &cfg.secret_key,
                &cfg.bucket,
            ) {
                Ok(repo) => Some(repo),
                Err(_) => {
                    warn!("Could not initialize Drive for sampledata");
                    None
                }
            }
        } else {
            None
        };
        #[cfg(feature = "drive")]
        let drive = drive.as_ref().map(|repo| repo as &dyn botlib::traits::DriveRepository);
        #[cfg(not(feature = "drive"))]
        let drive = None;

        let code = botsampledata::branch::cli::run(&args[2..], &pool, drive).await;
        std::process::exit(code);
    }

    let config = std::sync::Arc::new(refreshed_cfg.clone());

    #[cfg(feature = "cache")]
    let redis_client = main_module::init_redis().await;

    #[cfg(not(feature = "cache"))]
    let redis_client: Option<Arc<redis::Client>> = None;

    // #2461 — use the config reloaded AFTER bootstrap/Vault are available.
    // The bootstrap-time `cfg` has no Drive credentials, which made AppState
    // fall back to NoopDrive and broke every Docs write.
    let app_state = main_module::create_app_state(refreshed_cfg, pool, &redis_client).await?;

    #[cfg(feature = "security")]
    crate::scale_wiring::install_shared_auth_hooks(&app_state);

    // #1674 — model-authored UI is served from a separate origin. On desktop
    // this is loopback port 8081; cloud deployments set GB_SANDBOX_PORT and
    // proxy the sandbox hostname to it.
    crate::core::bot::sandbox::routes::spawn_listener(app_state.clone());

    // #2541 — reconcile runs left `running`/`pending` by a previous process
    // before any request is served. Synchronous and best-effort: a pool error
    // is logged and boot continues.
    crate::core::bot::runs::observability::reconcile_on_boot(&app_state.conn);
    // #2541 — sandbox previews from a previous process are never live.
    crate::core::bot::sandbox::store::reconcile_previews();

    // #1665 — run event retention. Frames expire; the run summary in
    // `agent_runs` does not. Runs in the background so a slow delete never
    // delays boot.
    {
        let retention_pool = app_state.conn.clone();
        tokio::spawn(async move {
            loop {
                match crate::core::bot::runs::store::cleanup_expired(&retention_pool) {
                    Ok(removed) if removed > 0 => {
                        log::info!("run_events retention removed {removed} expired frames");
                    }
                    Ok(_) => {}
                    Err(error) => log::warn!("run_events retention failed: {error}"),
                }
                tokio::time::sleep(std::time::Duration::from_secs(6 * 60 * 60)).await;
            }
        });
    }

    // Seed the fiscal Drive objects (invoice folder + cash-flow spreadsheets,
    // issues #722/#723/#724) once the drive client is available.
    // PRODUCTION GUARD: demo seeding is a debug-build switch only
    // (`GB_ALLOW_SAMPLEDATA=1`); a release build never reads it (#3244).
    #[cfg(feature = "sampledata")]
    if botlib::dev_env_present!("GB_ALLOW_SAMPLEDATA") {
        if let Some(drive) = app_state.drive.clone() {
            let seed_pool = app_state.conn.clone();
            #[cfg(feature = "paper")]
            let paper_bucket = app_state.bucket_name.clone();
            tokio::spawn(async move {
                botsampledata::seed_drive_fiscal(&seed_pool, drive.as_ref()).await;
                #[cfg(feature = "vision")]
                {
                    // #4788 — Vision's deterministic two-image/PDF fixture
                    // must be present in the same user-scoped Drive tree that
                    // `/suite/vision` lists (`scope=user`).
                    if let Err(error) =
                        botvision::sample::seed_drive_documents(&seed_pool, drive.as_ref()).await
                    {
                        log::warn!("botsampledata: Vision fixture seeding skipped: {error}");
                    }
                }
                #[cfg(feature = "slides")]
                {
                    // #4776 — fresh sample tenants get the deterministic four-slide
                    // MVP deck (idempotent: reruns leave the stored deck untouched).
                    let adapter =
                        crate::slides::drive_adapter::DriveOpsAdapter(drive.clone());
                    let owner = botsampledata::sample::SAMPLE_USER_ID.to_string();
                    let branch = botsampledata::sample::SAMPLE_BRANCH_ID.to_string();
                    if let Err(error) =
                        crate::slides::mvp_fixture::seed_sample_deck(&adapter, &owner, &branch, "en")
                            .await
                    {
                        log::warn!("botsampledata: Slides sample deck seeding skipped: {error}");
                    }
                }
                #[cfg(feature = "sheet")]
                {
                    // #4774 — fresh sample tenants get the deterministic Q3 Sales
                    // workbook (idempotent: reruns leave the stored workbook untouched).
                    let adapter = std::sync::Arc::new(
                        crate::sheet::drive_adapter::DriveOpsAdapter(drive.clone()),
                    ) as std::sync::Arc<dyn crate::sheet::state::DriveOps>;
                    let sheet_state = crate::sheet::state::SheetState::new(Some(adapter));
                    let owner = botsampledata::sample::SAMPLE_USER_ID.to_string();
                    if let Err(error) =
                        crate::sheet::fixture::ensure_q3_sales_fixture(&sheet_state, &owner, "en")
                            .await
                    {
                        log::warn!(
                            "botsampledata: Sheet Q3 Sales sample seeding skipped: {error}"
                        );
                    }
                }
                #[cfg(feature = "paper")]
                {
                    // #4761 — fresh sample tenants get deterministic Paper
                    // documents and version history under the sample user's
                    // owner prefix. Reruns are no-ops and preserve edits.
                    let owner = botsampledata::sample::SAMPLE_USER_ID.to_string();
                    let tenant = botsampledata::sample::SAMPLE_TENANT_ID.to_string();
                    let branch = botsampledata::sample::SAMPLE_BRANCH_ID.to_string();
                    let scope = crate::paper::PaperSeedScope {
                        tenant_id: &tenant,
                        branch_id: &branch,
                        owner_id: &owner,
                        locale: "en",
                    };
                    match crate::paper::seed_paper_fixture_drive(
                        drive.clone(),
                        &paper_bucket,
                        &scope,
                    )
                    .await
                    {
                        Ok(summary) => log::info!(
                            "botsampledata: Paper sample documents seeded ({} created)",
                            summary.created
                        ),
                        Err(error) => log::warn!(
                            "botsampledata: Paper sample documents seeding skipped: {error}"
                        ),
                    }
                }
            });
        }
    } else {
        log::info!("botsampledata: skipped (set GB_ALLOW_SAMPLEDATA=1 to enable demo seeding)");
    }

    // Wire SESSION_CACHE into auth middleware so gb_xxx tokens resolve
    // to their stored roles (e.g. "admin") instead of falling back to Role::User.
    // When the in-memory cache misses (e.g. after a restart), sessions are
    // rehydrated from the login_sessions table so users keep their login.
    #[cfg(all(feature = "security", feature = "directory"))]
    {
        // Wire the DB pool so suite sessions persist across restarts.
        botcoredirectory::auth_routes::set_session_pool(app_state.conn.clone());
        // Desktop edition: password recovery from this computer (loopback only).
        crate::main_module::local_recovery::spawn(app_state.clone());
        // #1364 — teach /api/auth/me about cloud management JWTs so signed-in
        // cloud users are not reported anonymous by the suite sidebar.
        botcoredirectory::auth_routes::set_external_token_verifier(
            crate::main_module::routes::anonymous_auth::cloud_jwt_session_user,
        );
        let session_pool = app_state.conn.clone();
        botsecurity_core::set_session_cache_lookup(Box::new(move |token: &str| {
            if !botcoredirectory::auth_routes::device_login_token_active(token) {
                return None;
            }
            let cache = botcoredirectory::auth_routes::SESSION_CACHE
                .try_read()
                .ok()?;
            match cache.get(token) {
                Some(u) => Some(botsecurity_core::SessionCacheEntry {
                    user_id: u.user_id.clone(),
                    email: u.email.clone(),
                    roles: u.roles.clone(),
                    organization_id: u
                        .organization_id
                        .as_ref()
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    is_api_key: false,
                }),
                None => {
                    // Rehydrate from the persisted login_sessions table.
                    use diesel::RunQueryDsl;
                    let mut conn = session_pool.get().ok()?;
                    #[derive(diesel::QueryableByName)]
                    struct Row {
                        #[diesel(sql_type = diesel::sql_types::Text)]
                        user_data: String,
                    }
                    // `user_data` is JSONB. Diesel reads every column in the
                    // server's binary format, and PostgreSQL prefixes binary
                    // JSONB with a one-byte version marker that only the
                    // `Jsonb` decoder strips. Selecting the column as `Text`
                    // keeps that marker, so `serde_json::from_str` below always
                    // failed and every `gb_` session token silently degraded to
                    // the anonymous "session-user" identity (no email -> drive
                    // tenant isolation denied the caller's OWN org bucket).
                    // Cast to `text` so the value arrives as plain JSON text.
                    let row: Row = match diesel::sql_query(
                        "SELECT user_data::text FROM login_sessions WHERE token = $1 LIMIT 1",
                    )
                    .bind::<diesel::sql_types::Text, _>(token)
                    .get_result(&mut conn)
                    {
                        Ok(r) => r,
                        Err(_) => {
                            if let Some(user) =
                                botcoredirectory::auth_routes::session_from_shared(token)
                            {
                                return Some(botsecurity_core::SessionCacheEntry {
                                    user_id: user.user_id.clone(),
                                    email: user.email.clone(),
                                    roles: user.roles.clone(),
                                    organization_id: user
                                        .organization_id
                                        .as_ref()
                                        .and_then(|s| Uuid::parse_str(s).ok()),
                                    is_api_key: false,
                                });
                            }
                            // Fall back to persisted API keys (issue #889): a
                            // `gb_` secret created via the settings UI resolves
                            // to its owning user, so keys work against the API
                            // without a login session. The resolver also returns
                            // the stored scopes; they are discarded here on
                            // purpose (see the SECURITY note below).
                            if let Some((user_id, _)) =
                                botsettings::settings_credentials::resolve_api_key(
                                    &session_pool,
                                    token,
                                )
                            {
                                // SECURITY (GHSA-9rfj-5v5f-43xh): a personal
                                // API key is low-privilege. Its stored scope text
                                // must never become an interactive `admin` role;
                                // elevated work requires a real login session
                                // whose roles are derived from membership.
                                let roles = vec!["user".to_string()];
                                return Some(botsecurity_core::SessionCacheEntry {
                                    user_id: user_id.to_string(),
                                    email: String::new(),
                                    roles,
                                    organization_id: None,
                                    is_api_key: true,
                                });
                            }
                            return None;
                        }
                    };
                    let user: botcoredirectory::auth_routes::SessionUserData =
                        serde_json::from_str(&row.user_data).ok()?;
                    // The persisted row outlives the process that created it, so
                    // the same TTL `resolve_token_user` applies must be enforced
                    // here; otherwise an old token would authenticate forever.
                    if botcoredirectory::auth_routes::session_expired(&user) {
                        return None;
                    }
                    Some(botsecurity_core::SessionCacheEntry {
                        user_id: user.user_id.clone(),
                        email: user.email.clone(),
                        roles: user.roles.clone(),
                        organization_id: user
                            .organization_id
                            .as_ref()
                            .and_then(|s| Uuid::parse_str(s).ok()),
                        is_api_key: false,
                    })
                }
            }
        }));
    }

    // Resume workflows after server restart
    if let Err(e) = crate::basic::keywords::orchestration::resume_workflows_on_startup(Arc::new(
        crate::basic::AppStateBasicRuntime(app_state.clone()),
    ))
    .await
    {
        log::warn!("Failed to resume workflows on startup: {}", e);
    }

    crate::main_module::init_task_scheduler(&app_state);
    crate::main_module::routes::pairing_maintenance::spawn_cleanup_task(app_state.clone());
    crate::main_module::init_tasks::init_drive_sync_scheduler();
    crate::main_module::init_tasks::init_social_post_drainer(&app_state);

    #[cfg(any(feature = "research", feature = "llm"))]
    if let Err(e) = crate::core::kb::ensure_crawler_service_running(app_state.clone()).await {
        log::warn!("Failed to start website crawler service: {}", e);
    }

    // Start memory monitoring - check every 30 seconds, warn if growth > 50MB
    use botcore::shared::memory_monitor::{log_process_memory, start_memory_monitor};
    start_memory_monitor(30, 50);
    info!("Memory monitor started");
    log_process_memory();

    if let Err(e) = state_tx.try_send(app_state.clone()) {
        warn!("initial app state publish failed: {e}");
    }
    if let Err(e) = progress_tx.send(BootstrapProgress::BootstrapComplete) {
        warn!("bootstrap completion report failed: {e}");
    }

    info!(
        "Starting HTTP server on {}:{}",
        config.server.host, config.server.port
    );

    let worker_count = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let bot_orchestrator = crate::core::bot::BotOrchestrator::new(app_state.clone());
    if let Err(e) = bot_orchestrator.mount_all_bots() {
        error!("Failed to mount bots: {}", e);
    }

    // On the Lite edition (Windows) the chat engine lifecycle belongs to
    // runtime control, not the legacy launcher.  Set the flag before the
    // first `ensure_llama_servers_running` call so neither the main-body
    // invocation nor the background-services one touches port 8081.
    #[cfg(all(windows, feature = "gblite"))]
    crate::llm::local::set_chat_engine_managed_elsewhere(true);

    #[cfg(feature = "llm")]
    {
        let app_state_for_llm = app_state.clone();
        trace!("ensure_llama_servers_running starting...");
        if let Err(e) = crate::llm::local::ensure_llama_servers_running(app_state_for_llm).await {
            error!("Failed to start LLM servers: {}", e);
        }
        trace!("ensure_llama_servers_running completed");
    }

    // After the legacy launcher has had a chance to start the runtime (or
    // discover an orphan on the port), enforce the stored model choice.
    // An orphan from a previous session that loaded a different model is
    // replaced.  This is edition-gated because runtime_ctl lives in
    // botsettings::on_device_ai which is gblite-only.
    #[cfg(feature = "gblite")]
    {
        let state_for_ctl = app_state.clone();
        tokio::spawn(async move {
            crate::boot_runtime_ctl::enforce_stored_model(state_for_ctl).await;
        });
    }

    // Prompt-cache warm-up: after any engine (re)start, send a throw-away
    // request so the first real turn does not pay the full prompt evaluation.
    // Off unless GB_LLM_CACHE_WARM=1: measured on the installed app, the
    // warm-up prompt shares only the first 61% with a real first turn, and
    // the engine cannot reuse a partial prefix for models with a sliding
    // window or recurrent state (it re-evaluates everything), so today it
    // costs two seconds of the card after every start and saves nothing.
    // It needs to be an exact prefix of the real prompt before it is turned on.
    #[cfg(feature = "gblite")]
    if std::env::var("GB_LLM_CACHE_WARM").is_ok_and(|v| v == "1") {
        let state_for_warm = app_state.clone();
        tokio::spawn(async move {
            loop {
                botsettings::on_device_ai::launch_plan::engine_loaded().await;
                if let Err(reason) =
                    crate::core::bot::pipeline::llm::cache_warm::warm(&state_for_warm).await
                {
                    log::info!("[cache_warm] skipped: {reason}");
                }
            }
        });
    }

    // On one machine the gateway also owns the original in-process jobs.
    // Distributed gateways leave these to the dedicated workers.
    let local_services = crate::scale_runtime::role() == botcontracts::roles::ExecutionRole::Gateway
        && args.iter().any(|arg| arg == "--local-services");
    if local_services || crate::scale_runtime::role().runs_background_loops() {
        start_background_services(app_state.clone(), &app_state.conn).await;
    }
    if crate::scale_runtime::role().runs_background_loops()
        || crate::scale_runtime::role().serves_public_http()
    {
        crate::scale_wiring::spawn_outbox_relay(app_state.clone());
    }

    if local_services || crate::scale_runtime::role().runs_schedulers() {
        crate::main_module::start_automation_service(app_state.clone());
    }

    if !crate::scale_runtime::role().serves_public_http() {
        info!(
            "Role {} started without a public HTTP listener; waiting for shutdown",
            crate::scale_runtime::role().as_str()
        );
        crate::scale_runtime::wait_for_shutdown().await;
        return Ok(());
    }

    trace!("Initial data setup task spawned");
    trace!("All system threads started, starting HTTP server...");

    // Watchdog thread: logs diagnostics every 10s, independent of tokio runtime.
    // If the tokio runtime freezes, this thread continues writing logs.
    {
        use std::time::Duration;
        let pool = app_state.conn.clone();
        let server_port = config.server.port;
        if let Err(e) = std::thread::Builder::new()
            .name("watchdog".to_string())
            .spawn(move || {
                info!("[watchdog] started on std::thread, monitoring tokio runtime");
                loop {
                    std::thread::sleep(Duration::from_secs(10));
                    let state = pool.state();
                    let http_ok = match (format!("127.0.0.1:{}", server_port))
                        .parse::<std::net::SocketAddr>()
                    {
                        Ok(addr) => {
                            std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(1))
                                .is_ok()
                        }
                        Err(_) => false,
                    };
                    info!(
                        "[watchdog] alive | pool: {} conns, {} idle, {} in_use | http: {}",
                        state.connections,
                        state.idle_connections,
                        state.connections.saturating_sub(state.idle_connections),
                        if http_ok { "OK" } else { "DOWN" },
                    );
                }
            })
        {
            warn!("watchdog thread spawn failed: {e}");
        }
    }

    info!("Server started on port {}", config.server.port);
    let http = run_axum_server(app_state, config.server.port, worker_count);
    if local_services {
        crate::local_workers::serve(http).await?;
    } else {
        http.await?;
    }
    trace!("run_axum_server returned (should not happen normally)");

    if let Some(handle) = ui_handle {
        if let Err(e) = handle.join() {
            warn!("console UI thread join failed: {e:?}");
        }
    }

    Ok(())
}
