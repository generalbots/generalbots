use super::*;

/// How often a starting service's health check is repeated.
const READY_POLL: Duration = Duration::from_millis(500);
/// How long a wave waits for the services it depends on before starting anyway.
const DEPENDENCY_WAIT: Duration = Duration::from_secs(60);

/// Whether the `llm` component's boot engines answer. On Windows the package
/// manager starts only the embedding engine (8082); the chat engine (8081)
/// belongs to the stored-model check, so the chat port says nothing here.
fn llm_engines_health_check() -> bool {
    if cfg!(target_os = "windows") {
        std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], 8082)),
            Duration::from_millis(300),
        )
        .is_ok()
    } else {
        llm_health_check()
    }
}

impl BootstrapManager {
    pub fn new(mode: InstallMode, tenant: Option<String>) -> Self {
        let stack_path = PathBuf::from(get_stack_path());

        Self {
            install_mode: mode,
            tenant,
            stack_path,
        }
    }

    pub fn stack_dir(&self, subpath: &str) -> PathBuf {
        self.stack_path.join(subpath)
    }

    pub fn vault_bin(&self) -> String {
        botcorepkg::secrets_engine::cli_path(&self.stack_path)
            .to_str()
            .unwrap_or(&get_stack_path())
            .to_string()
    }

    pub async fn kill_stack_processes(&self) -> anyhow::Result<()> {
        info!("Killing any existing stack processes...");

        #[cfg(windows)]
        {
            crate::bootstrap::bootstrap_utils::kill_stack_processes_windows();
        }

        #[cfg(not(windows))]
        {
            let processes = crate::bootstrap::bootstrap_utils::get_processes_to_kill();
            for (name, args) in processes {
                crate::bootstrap::bootstrap_utils::safe_pkill(&[name.as_str()], &args);
            }
        }

        // Give processes time to terminate
        sleep(Duration::from_millis(500)).await;

        info!("Stack processes terminated");
        Ok(())
    }

    pub async fn start_all(&mut self) -> anyhow::Result<()> {
        // If VAULT_ADDR points to a remote server, skip local service startup
        let vault_addr = match std::env::var("VAULT_ADDR") {
            Ok(addr) => addr,
            Err(_) => String::new(),
        };
        let is_remote_vault = !vault_addr.is_empty()
            && !vault_addr.contains("localhost")
            && !vault_addr.contains("127.0.0.1");

        if is_remote_vault {
            info!(
                "Remote Vault detected ({}), skipping local service startup",
                vault_addr
            );
            info!("All services are assumed to be running in separate containers");
            return Ok(());
        }
        // The container install pass starts each instance in dependency order.
        // Its systemd units own services, including any restarts.
        if matches!(self.install_mode, InstallMode::Container) {
            return Ok(());
        }

        // Stop leftover processes of services that the product file switches
        // off. An older version may have left Redis, Qdrant, Zitadel or the
        // embedding llama-server running from this stack; they hold ports and
        // memory until the first normal close.
        let leftover_count = crate::bootstrap::bootstrap_utils::stop_switched_off_leftovers(
            crate::product::is_service_off,
        );
        if leftover_count > 0 {
            info!("Stopped {leftover_count} leftover process(es) of switched-off services");
        }

        let pm = PackageManager::new(self.install_mode.clone(), self.tenant.clone())?;
        let skip_local_directory =
            cfg!(windows) && botlib::dev_env_truthy!("GBO_SKIP_LOCAL_DIRECTORY");

        info!("Starting bootstrap process (parallel services)...");

        // Phase 1: Start vault first (blocking, ensures credentials available for other services).
        // Vault init includes unseal + seeding credentials - must finish before services that
        // need those credentials (drive, cache) can start.
        if pm.is_installed("vault") {
            if vault_health_check() {
                info!("vault is already running");
            } else {
                info!("Starting vault...");
                let vault_pm = PackageManager::new(self.install_mode.clone(), self.tenant.clone())?;
                if let Err(e) = tokio::task::spawn_blocking(move || match vault_pm.start("vault") {
                    Ok(_) => info!("vault started and initialized"),
                    Err(e) => warn!("Failed to start vault: {}", e),
                })
                .await
                {
                    log::debug!("vault start task failed: {e}");
                }
            }
        }

        // Phase 2: Start all other services IN PARALLEL (vault credentials now available).
        // Start them all first (fast nohup launches), then wait for readiness concurrently.
        type ServiceConfig = (&'static str, fn() -> bool, u32, bool);
        // desktop-local: skip alm (not needed for chat+drive); Zitadel stays
        // because the desktop edition still has local accounts and admin login.
        let other_services: Vec<ServiceConfig> = if cfg!(feature = "desktop-local") {
            vec![
                ("vector_db", vector_db_health_check, 45, true),
                ("tables", tables_health_check, 0, false),
                ("cache", cache_health_check, 30, true),
                ("drive", drive_health_check, 0, false),
                ("directory", zitadel_health_check, 60, true),
                // The wizard installs and starts the local model once; without
                // this a restart left chat without any model (llama.cpp was
                // never relaunched) and every answer waited for a dead port.
                ("llm", llm_engines_health_check, 60, false),
            ]
        } else {
            vec![
                ("vector_db", vector_db_health_check, 45, true),
                ("tables", tables_health_check, 0, false),
                ("cache", cache_health_check, 30, true),
                ("drive", drive_health_check, 0, false),
                ("directory", zitadel_health_check, 60, true),
                ("alm", alm_health_check, 0, false),
            ]
        };

        // Services the product file switches off are never started or awaited;
        // their binaries and data stay on disk for when they are switched on.
        let other_services =
            crate::product::services_on(other_services, |service| service.0, crate::product::is_service_off);

        let pm = std::sync::Arc::new(pm);
        let planned: Vec<ServiceConfig> = other_services
            .into_iter()
            .filter(|(name, ..)| {
                if skip_local_directory && *name == "directory" {
                    info!("Skipping local directory service for this Windows development run");
                    return false;
                }
                pm.is_installed(name)
            })
            .collect();
        let names: Vec<&'static str> = planned.iter().map(|(name, ..)| *name).collect();

        type WaitService = (&'static str, fn() -> bool, u32);
        let mut wait_services: Vec<WaitService> = Vec::new();

        // Independent services start together; a service that needs another
        // one (Zitadel needs PostgreSQL) starts in a later wave, once that
        // dependency answers its health check.
        for wave in start_plan::start_waves(&names) {
            for dep in wave.iter().flat_map(|name| start_plan::depends_on(name)) {
                if let Some((dep, check_fn, ..)) = planned.iter().copied().find(|(n, ..)| n == dep) {
                    let ready = tokio::task::spawn_blocking(move || {
                        start_plan::wait_ready(check_fn, DEPENDENCY_WAIT, READY_POLL)
                    })
                    .await
                    .ok()
                    .flatten();
                    if ready.is_none() {
                        warn!("{} is not answering yet; starting its dependents anyway", dep);
                    }
                }
            }
            let mut starts = Vec::new();
            for (name, check_fn, max_wait, need_wait) in
                planned.iter().copied().filter(|(n, ..)| wave.contains(n))
            {
                let pm = std::sync::Arc::clone(&pm);
                starts.push(tokio::task::spawn_blocking(move || {
                    if check_fn() {
                        info!("{} is already running", name);
                        return None;
                    }
                    info!("Starting {}...", name);
                    match pm.start(name) {
                        Ok(_) => {
                            info!("{} started", name);
                            need_wait.then_some((name, check_fn, max_wait))
                        }
                        Err(e) => {
                            warn!("Failed to start {}: {}", name, e);
                            None
                        }
                    }
                }));
            }
            for start in starts {
                match start.await {
                    Ok(Some(wait)) => wait_services.push(wait),
                    Ok(None) => {}
                    Err(e) => warn!("service start task failed: {}", e),
                }
            }
        }

        // Phase 2: Wait for all started services CONCURRENTLY using spawn_blocking
        // Total wait = max of all waits, not sum (since they run in parallel)
        if !wait_services.is_empty() {
            info!(
                "Waiting for {} services to become ready (parallel)...",
                wait_services.len()
            );
            let mut handles = Vec::new();
            for (name, check_fn, max_wait) in &wait_services {
                let name = *name;
                let check_fn = *check_fn;
                let max_wait = *max_wait;
                let handle = tokio::task::spawn_blocking(move || {
                    let limit = Duration::from_secs(u64::from(max_wait));
                    match start_plan::wait_ready(check_fn, limit, READY_POLL) {
                        Some(took) => {
                            info!("{} is responding after {:.1}s", name, took.as_secs_f32());
                            true
                        }
                        None => {
                            warn!(
                                "{} did not respond after {} seconds, continuing anyway",
                                name, max_wait
                            );
                            false
                        }
                    }
                });
                handles.push((name, max_wait, handle));
            }
            let mut unreachable: Vec<(&'static str, u32)> = Vec::new();
            for (name, max_wait, handle) in handles {
                match handle.await {
                    Ok(true) => {}
                    Ok(false) => unreachable.push((name, max_wait)),
                    Err(e) => {
                        warn!("{} readiness wait failed: {}", name, e);
                        unreachable.push((name, max_wait));
                    }
                }
            }

            // #2022 — the cache's own process check can report "already
            // running" while the process no longer serves port 6379 (an
            // orphaned Windows child keeps its image name). `pm.start` then
            // skips the start and the readiness window expires for nothing.
            // Only the cache is recovered here: it answers in under a second
            // when healthy, so a full failed window proves the process is
            // stale rather than merely slow.
            for (name, max_wait) in unreachable {
                if name != "cache" || !pm.is_running(name) {
                    continue;
                }
                if !kill_component_processes(name) {
                    continue;
                }
                warn!(
                    "{} reported a running process that never answered; restarting it once",
                    name
                );
                sleep(Duration::from_millis(700)).await;
                match pm.start(name) {
                    Ok(_) => {
                        let mut ready = false;
                        for _ in 0..max_wait {
                            if cache_health_check() {
                                ready = true;
                                break;
                            }
                            sleep(Duration::from_secs(1)).await;
                        }
                        if ready {
                            info!("{} recovered after the stale process was replaced", name);
                        } else {
                            warn!("{} still does not answer after the restart", name);
                        }
                    }
                    Err(e) => warn!("could not restart {}: {}", name, e),
                }
            }
        }

        // Phase 3: Post-startup setup tasks (depends on services being ready)

        // Directory OAuth setup (needs Zitadel running). The desktop edition
        // keeps Zitadel for local accounts/admin login.
        if !skip_local_directory
            && !crate::product::is_service_off("directory")
            && pm.is_installed("directory")
        {
            let config_path = self.stack_dir("conf/system/directory_config.json");
            if !config_path.exists() {
                info!("Creating OAuth client for Directory service...");
                #[cfg(feature = "directory")]
                {
                    // On a cold start Zitadel accepts connections before it
                    // finishes initialising its default project. A single
                    // attempt left `directory_config.json` unwritten, so the
                    // auth service built afterwards had an empty API URL and
                    // the first boot could only sign in after a restart.
                    // Retry until the config exists (bounded) instead.
                    let mut created = false;
                    for attempt in 1..=12u32 {
                        match crate::package_manager::setup_directory().await {
                            Ok(_) => {
                                info!("OAuth client created successfully");
                                created = true;
                                break;
                            }
                            Err(e) => {
                                if attempt == 12 {
                                    warn!(
                                        "Failed to create OAuth client in Directory service (Zitadel) after {attempt} attempts: {e}. Make sure Zitadel is running on the configured port."
                                    );
                                } else {
                                    info!(
                                        "Directory is not ready for OAuth setup yet (attempt {attempt}/12): {e}"
                                    );
                                    tokio::time::sleep(Duration::from_secs(5)).await;
                                }
                            }
                        }
                    }
                    if !created {
                        warn!("Directory OAuth setup did not complete; the local administrator login remains available");
                    }
                }
                #[cfg(not(feature = "directory"))]
                info!("Directory feature not enabled, skipping OAuth setup");
            } else {
                info!("Directory config already exists, skipping OAuth setup");
            }
        }

        // ALM setup (needs Forgejo running) — skipped in desktop-local.
        if !cfg!(feature = "desktop-local") && pm.is_installed("alm") {
            let already_running = alm_health_check();
            if !already_running {
                info!("Waiting for ALM (Forgejo) to be ready...");
                let mut alm_ready = false;
                for _ in 0..30 {
                    sleep(Duration::from_secs(1)).await;
                    if alm_health_check() {
                        alm_ready = true;
                        break;
                    }
                }
                if alm_ready {
                    match crate::package_manager::setup_alm().await {
                        Ok(_) => info!("ALM setup and runner generation successful"),
                        Err(e) => warn!("ALM setup failed: {}", e),
                    }
                }
            } else {
                match crate::package_manager::setup_alm().await {
                    Ok(_) => info!("ALM setup and runner generation successful"),
                    Err(e) => warn!("ALM setup failed: {}", e),
                }
            }
        }

        // Caddy configuration validation (#3108): the generated file lives at
        // `conf/Caddyfile` and the stack's own binary validates it. Skip when
        // the proxy is not installed on this host.
        let caddyfile = self.stack_dir("conf/Caddyfile");
        let caddy_bin = self.stack_path.join("bin").join("proxy").join("caddy");
        if caddyfile.is_file() && caddy_bin.is_file() {
            match botcorepkg::proxy_config::validate_caddyfile(&caddy_bin, &caddyfile) {
                Ok(()) => info!("Caddy configuration is valid"),
                Err(e) => warn!("Caddy configuration is not valid: {e}"),
            }
        } else {
            info!(
                "Caddy validation skipped: {} or {} is missing",
                caddyfile.display(),
                caddy_bin.display()
            );
        }

        info!("Bootstrap process completed!");
        Ok(())
    }
}
