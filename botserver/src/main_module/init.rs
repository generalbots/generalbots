//! Bootstrap and application initialization logic

use super::migrations::run_diesel_migrations;
use super::BootstrapProgress;
use crate::core::config::AppConfig;
use crate::core::i18n;
use crate::core::package_manager::InstallMode;
use botcore::shared::utils::{create_conn, get_stack_path};
use botlib::security::SafeCommand;
#[cfg(feature = "saas")]
use diesel::RunQueryDsl;
use log::{error, info, trace, warn};
use std::path::Path;

pub fn init_logging_and_i18n(no_console: bool, no_ui: bool) {
    if no_console || no_ui {
        botlib::logging::init_compact_logger_with_style("info");
        println!(
            r#"
  ╔═══════════════════════════════════════╗
  ║         General Bots v{}          ║
  ╚═══════════════════════════════════════╝
"#,
            env!("CARGO_PKG_VERSION")
        );
    }

    let locales_path = i18n::default_locales_path();
    if let Err(e) = i18n::init_i18n(locales_path) {
        warn!(
            "Failed to initialize i18n from {}: {}. Translations will show keys.",
            locales_path, e
        );
    } else {
        info!(
            "i18n initialized from {} with locales: {:?}",
            locales_path,
            i18n::available_locales()
        );
    }
}
pub fn parse_cli_args(args: &[String]) -> (InstallMode, Option<String>) {
    let install_mode = if args.contains(&"--container".to_string()) {
        InstallMode::Container
    } else {
        InstallMode::Local
    };

    let tenant = if let Some(idx) = args.iter().position(|a| a == "--tenant") {
        args.get(idx + 1).cloned()
    } else {
        None
    };

    (install_mode, tenant)
}
pub async fn run_bootstrap(
    install_mode: InstallMode,
    tenant: Option<String>,
    progress_tx: &tokio::sync::mpsc::UnboundedSender<BootstrapProgress>,
) -> Result<AppConfig, std::io::Error> {
    use crate::core::bootstrap::BootstrapManager;

    trace!("Starting bootstrap process...");
    let progress_tx_clone = progress_tx.clone();
    let cfg = {
        if let Err(e) = progress_tx_clone.send(BootstrapProgress::StartingBootstrap) {
            warn!("Failed to report bootstrap start progress: {e}");
        }

        trace!("Creating BootstrapManager...");
        let local_install = matches!(install_mode, InstallMode::Local);
        let mut bootstrap = BootstrapManager::new(install_mode, tenant);

        let stack_path = get_stack_path();
        let env_path = std::path::Path::new("./.env");
        let stack_env_path_str = format!("{}/.env", stack_path);
        let vault_init_path_str = format!("{}/conf/vault/init.json", stack_path);
        let stack_env_path = std::path::Path::new(&stack_env_path_str);
        let vault_init_path = std::path::Path::new(&vault_init_path_str);
        let env_exists = env_path.exists();
        let stack_env_exists = stack_env_path.exists();
        let vault_init_exists = vault_init_path.exists();

        // If VAULT_ADDR points to a remote server, treat bootstrap as completed
        // All services are assumed to be running in separate containers
        let vault_addr = std::env::var("VAULT_ADDR").unwrap_or(Default::default());
        let is_remote_vault = !vault_addr.is_empty()
            && !vault_addr.contains("localhost")
            && !vault_addr.contains("127.0.0.1");

        let bootstrap_completed = is_remote_vault
            || (local_install && (env_exists || stack_env_exists) && vault_init_exists);

        info!(
            "Bootstrap check: .env exists={}, stack/.env exists={}, init.json exists={}, remote_vault={}, bootstrap_completed={}",
            env_exists, stack_env_exists, vault_init_exists, is_remote_vault, bootstrap_completed
        );

        let cfg = if bootstrap_completed {
            info!(">>> BRANCH: bootstrap_completed=TRUE - starting services only");
            trace!("Services already configured, ensuring all are running...");
            info!("Ensuring database and drive services are running...");
            if let Err(e) = progress_tx_clone.send(BootstrapProgress::StartingComponent(
                "all services".to_string(),
            )) {
                warn!("Failed to report service start progress: {e}");
            }
            trace!("Calling bootstrap.start_all()...");
            bootstrap.start_all().await.map_err(std::io::Error::other)?;
            trace!("bootstrap.start_all() completed");

            trace!("Connecting to database...");
            if let Err(e) = progress_tx_clone.send(BootstrapProgress::ConnectingDatabase) {
                warn!("Failed to report database connection progress: {e}");
            }

            trace!("Creating database connection...");
            match create_conn() {
                Ok(pool) => {
                    trace!("Database connection successful, loading config from database");
                    AppConfig::from_database(&pool).unwrap_or_else(|e| {
                        warn!("Failed to load config from database: {}, trying env", e);
                        AppConfig::from_env().unwrap_or_else(|env_e| {
                            error!("Failed to load config from env: {}", env_e);
                            AppConfig::default()
                        })
                    })
                }
                Err(e) => {
                    trace!(
                        "Database connection failed: {:?}, loading config from env",
                        e
                    );
                    AppConfig::from_env().unwrap_or_else(|e| {
                        error!("Failed to load config from env: {}", e);
                        AppConfig::default()
                    })
                }
            }
        } else {
            info!(">>> BRANCH: bootstrap_completed=FALSE - running full bootstrap");
            info!("Bootstrap not complete - running full bootstrap...");
            trace!(".env file not found, running bootstrap.bootstrap()...");
            if let Err(e) = bootstrap.bootstrap().await {
                error!("Bootstrap failed: {}", e);
                return Err(std::io::Error::other(format!("Bootstrap failed: {e}")));
            }
            trace!("bootstrap.bootstrap() completed");
            if let Err(e) = progress_tx_clone.send(BootstrapProgress::StartingComponent(
                "all services".to_string(),
            )) {
                warn!("Failed to report service start progress after bootstrap: {e}");
            }
            bootstrap.start_all().await.map_err(std::io::Error::other)?;

            match create_conn() {
                Ok(pool) => AppConfig::from_database(&pool).unwrap_or_else(|e| {
                    warn!("Failed to load config from database: {}, trying env", e);
                    AppConfig::from_env().unwrap_or_else(|env_e| {
                        error!("Failed to load config from env: {}", env_e);
                        AppConfig::default()
                    })
                }),
                Err(_) => AppConfig::from_env().unwrap_or_else(|e| {
                    error!("Failed to load config from env: {}", e);
                    AppConfig::default()
                }),
            }
        };

        // Edition builds (gbgov) embed their own templates; skip the network
        // clone and extract from the binary instead.  Other builds keep the
        // upstream git flow.
        if super::edition_templates::has_edition_templates() {
            trace!("Extracting edition-specific bot templates...");
            super::edition_templates::extract_edition_templates();
        } else {
            trace!("Ensuring bot templates repository is up to date...");
            ensure_templates_repo().await;
        }

        trace!("Config loaded, syncing templates to database...");
        if let Err(e) = progress_tx_clone.send(BootstrapProgress::UploadingTemplates) {
            warn!("Failed to report template upload progress: {e}");
        }

        // #1942 — `app_templates` is created on demand by the templates
        // handlers. Bootstrap used to run the sync before the table existed,
        // logging `relation "app_templates" does not exist` on every start.
        // Without the `templates` feature nothing creates or reads the table,
        // so the sync is skipped instead of failing on every start.
        #[cfg(feature = "templates")]
        {
            if let Err((_, message)) = bottemplates::storage::ensure_schema_sync() {
                warn!("Failed to ensure app_templates schema: {}", message);
            }

            if let Err(e) = bootstrap.sync_templates_to_database() {
                warn!("Failed to sync templates to database: {}", e);
            } else {
                trace!("Templates synced to database");
            }
        }

        match tokio::time::timeout(
            std::time::Duration::from_secs(30),
            bootstrap.upload_templates_to_drive(&cfg),
        )
        .await
        {
            Ok(Ok(_)) => {
                trace!("Templates uploaded to drive successfully");
            }
            Ok(Err(e)) => {
                warn!("Template drive upload error (non-blocking): {}", e);
            }
            Err(_) => {
                warn!("Template drive upload timed out after 30s, continuing startup...");
            }
        }

        Ok::<AppConfig, std::io::Error>(cfg)
    };

    trace!("Bootstrap config phase complete");
    cfg
}
pub async fn init_database(
    progress_tx: &tokio::sync::mpsc::UnboundedSender<BootstrapProgress>,
) -> Result<botcore::shared::utils::DbPool, std::io::Error> {
    trace!("Creating database pool again...");
    if let Err(e) = progress_tx.send(BootstrapProgress::ConnectingDatabase) {
        warn!("Failed to report database connection progress: {e}");
    }

    // Get database URL from Vault. A sealed Vault cannot answer, and the
    // resulting pool error is the one operators misread as "PostgreSQL is
    // down" (#3162): keep the real cause and name it in the boot error.
    let mut vault_cause: Option<String> = None;
    if let Ok(secrets) = crate::core::secrets::SecretsManager::get() {
        if let Ok(db_url) = secrets.get_database_url().await {
            std::env::set_var("DATABASE_URL", &db_url);
            info!("Database URL obtained from Vault");
        } else {
            let health =
                botcoresecrets::vault_status::probe(super::readiness::DEPENDENCY_TIMEOUT).await;
            if health.state.blocks_service() {
                vault_cause = Some(health.reason());
                error!(
                    "Database URL unavailable: {} — unseal Vault before the pool can be built",
                    health.reason()
                );
            } else {
                warn!("Failed to get database URL from Vault, trying DATABASE_URL env var");
            }
        }
    } else {
        info!("SecretsManager not available, trying DATABASE_URL env var");
    }

    let pool = match create_conn() {
        Ok(pool) => {
            trace!("Running database migrations...");
            info!("Running database migrations...");
            if let Err(e) = {
                let mut conn = pool
                    .get()
                    .map_err(|e| std::io::Error::other(format!("Pool error: {e}")))?;
                run_diesel_migrations(&mut conn)
            } {
                error!("Failed to run migrations: {}", e);
                return Err(std::io::Error::other(format!(
                    "database migrations failed; refusing to start with a partial schema: {e}"
                )));
            } else {
                info!("Database migrations completed successfully");
            }

            #[cfg(feature = "sampledata")]
            {
                // PRODUCTION GUARD: demo data is a debug-build switch only
                // (`GB_ALLOW_SAMPLEDATA=1`); a release build never reads it.
                if botlib::dev_env_present!("GB_ALLOW_SAMPLEDATA") {
                    botsampledata::seed_all(&pool);

                    // #4790 — the Workspace MVP fixture lives with the
                    // Workspace domain so its schema contract stays close to
                    // the handlers. Run it after the common sample seed has
                    // established the deterministic tenant rows. Builds that
                    // omit the Workspace app retain the common Home/Roadmap
                    // seed above and do not pull this domain in.
                    #[cfg(feature = "workspaces")]
                    if let Ok(mut conn) = pool.get() {
                        let sample = botsampledata::sample::SampleScope::build();
                        let scope = botworkspaces::WorkspaceSeedScope {
                            org_id: sample.org_id,
                            branch_id: sample.branch_id,
                            bot_id: sample.bot_id,
                            user_id: sample.user_id,
                        };
                        if let Err(e) = botworkspaces::seed_sample_workspace(&mut conn, &scope) {
                            warn!("botsampledata: Workspace MVP fixture seeding failed: {e}");
                        } else {
                            info!("botsampledata: Workspace MVP fixture seeded");
                        }

                    }

                    // #4784 — Vault metadata, shares and audit history belong
                    // to the same deterministic sample tenant. Secret values
                    // remain in Vault KV and are only written by the explicit
                    // admin fixture endpoint.
                    if let Ok(mut conn) = pool.get() {
                        match crate::vault::fixture::seed_sample_tenant(&mut conn) {
                            Ok(Some(outcome)) => info!(
                                "botsampledata: Vault MVP fixture seeded ({} items, {} shares, {} events)",
                                outcome.items_inserted,
                                outcome.shares_inserted,
                                outcome.events_inserted
                            ),
                            Ok(None) => warn!("botsampledata: Vault MVP fixture skipped (sample tenant unavailable)"),
                            Err(e) => warn!("botsampledata: Vault MVP fixture seeding failed: {e}"),
                        }
                    }
                } else {
                    info!("botsampledata: DB demo seeding skipped (GB_ALLOW_SAMPLEDATA not set)");
                }
            }

            #[cfg(feature = "saas")]
            {
                if let Ok(mut conn) = pool.get() {
                    if let Err(e) = diesel::sql_query(
                        "INSERT INTO tenants (id, name, slug, is_active, created_at, updated_at) \
                         VALUES ('00000000-0000-0000-0000-000000000000', 'System', 'system', true, NOW(), NOW()) \
                         ON CONFLICT (id) DO NOTHING",
                    )
                    .execute(&mut conn)
                    {
                        warn!("Failed to seed system tenant: {e}");
                    }
                    if let Err(e) = diesel::sql_query(
                        "INSERT INTO organizations (org_id, name, slug, domain, created_at, updated_at) \
                         VALUES ('00000000-0000-0000-0000-000000000000', 'System', 'system', NULL, NOW(), NOW()) \
                         ON CONFLICT (org_id) DO NOTHING",
                    )
                    .execute(&mut conn)
                    {
                        warn!("Failed to seed system organization: {e}");
                    }
                    if let Err(e) = diesel::sql_query(
                        "INSERT INTO branches (id, org_id, tenant_id, slug, name, is_active, created_at, updated_at) \
                         VALUES ('00000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-000000000000', 'system', 'System', true, NOW(), NOW()) \
                         ON CONFLICT (id) DO NOTHING",
                    )
                    .execute(&mut conn)
                    {
                        warn!("Failed to seed system branch: {e}");
                    }

                    // Default cloud catalog products are scoped to the dedicated
                    // sample tenant (not the nil/global scope) so the seeded
                    // products never pollute a real tenant.
                    #[cfg(feature = "sampledata")]
                    {
                        if botlib::dev_env_present!("GB_ALLOW_SAMPLEDATA") {
                            botproducts::seed::seed_default_products(
                                &mut conn,
                                botsampledata::sample::SAMPLE_BRANCH_ID,
                            );
                            // A suite session token carries no SaaS branch, so
                            // the Products/Store apps read the global (nil)
                            // catalog. Seed it in demo environments as well,
                            // otherwise the UAT grids render "No products yet"
                            // over an existing catalogue (#2204). Still gated by
                            // GB_ALLOW_SAMPLEDATA, so production never seeds.
                            botproducts::seed::seed_default_products(&mut conn, uuid::Uuid::nil());
                        } else {
                            info!("botsampledata: product sample-catalog seeding skipped (GB_ALLOW_SAMPLEDATA not set)");
                        }
                    }
                    #[cfg(not(feature = "sampledata"))]
                    {
                        // Without the sampledata feature there is no dedicated
                        // sample tenant to scope the catalog to. Never degrade
                        // to the nil/global scope; skip product seeding instead.
                        warn!("Product seeding skipped: sample data feature is disabled");
                    }
                }
            }

            pool
        }
        Err(e) => {
            // Prefix the real cause when it is known: `vault: sealed` sends the
            // operator to the unseal procedure instead of at PostgreSQL.
            let detail = match vault_cause {
                Some(cause) => format!("{cause} ({e})"),
                None => e.to_string(),
            };
            error!("Failed to create database pool: {}", detail);
            if let Err(send_error) = progress_tx.send(BootstrapProgress::BootstrapError(format!(
                "Database pool creation failed: {detail}"
            ))) {
                warn!("Failed to report database bootstrap error progress: {send_error}");
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                format!("Database pool creation failed: {detail}"),
            ));
        }
    };

    Ok(pool)
}
pub async fn load_config(
    pool: &botcore::shared::utils::DbPool,
) -> Result<AppConfig, std::io::Error> {
    info!("Loading config from database after template sync...");
    let mut refreshed_cfg = AppConfig::from_database(pool).unwrap_or_else(|e| {
        warn!(
            "Failed to load config from database: {}, falling back to env",
            e
        );
        AppConfig::from_env().unwrap_or_else(|e| {
            error!("Failed to load config from env: {}", e);
            AppConfig::default()
        })
    });
    refreshed_cfg.server.host =
        super::bind_policy::effective_bind_ip(super::bind_policy::product_no_security())
            .to_string();
    let config = std::sync::Arc::new(refreshed_cfg.clone());
    info!(
        "Server configured to listen on {}:{}",
        config.server.host, config.server.port
    );

    Ok(refreshed_cfg)
}

/// Ensures the bot templates repository is cloned to `work/templates/`
/// and pulls latest changes (never rebase).
/// Falls back to default templates directory if git fails.
async fn ensure_templates_repo() {
    let repo_url = std::env::var("BOT_TEMPLATES_REPO")
        .unwrap_or_else(|_| "https://github.com/generalbots/templates.git".to_string());
    let work_dir = Path::new("work/templates");

    if work_dir.exists() {
        // git pull — never rebase
        let pull = SafeCommand::new("git")
            .and_then(|c| c.args(&["-C", "work/templates", "pull", "--ff-only"]))
            .map_err(|e| e.to_string())
            .and_then(|c| c.execute().map_err(|e| e.to_string()));
        match pull {
            Ok(out) if out.status.success() => {
                info!("Templates repo updated via git pull");
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                warn!("git pull failed (non-blocking): {}", stderr);
            }
            Err(e) => {
                warn!("git pull could not run (non-blocking): {}", e);
            }
        }
    } else {
        // Clone fresh
        if let Some(parent) = work_dir.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                warn!("Failed to create templates parent directory (non-blocking): {e}");
            }
        }
        let clone = SafeCommand::new("git")
            .and_then(|c| c.args(&["clone"]))
            .and_then(|c| c.arg(&repo_url))
            .and_then(|c| c.arg("work/templates"))
            .map_err(|e| e.to_string())
            .and_then(|c| c.execute().map_err(|e| e.to_string()));
        match clone {
            Ok(out) if out.status.success() => {
                info!("Templates repo cloned to work/templates");
            }
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                warn!("git clone failed (non-blocking): {}", stderr);
                if let Err(e) = std::fs::remove_dir_all("work/templates") {
                    warn!("Failed to clean up partial templates clone (non-blocking): {e}");
                }
            }
            Err(e) => {
                warn!("git clone could not run (non-blocking): {}", e);
            }
        }
    }
}
