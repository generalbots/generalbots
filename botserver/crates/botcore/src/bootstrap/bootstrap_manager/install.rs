use super::*;

impl BootstrapManager {
    pub fn system_status(&self) -> BootstrapProgress {
        BootstrapProgress::StartingComponent("System".to_string())
    }

    /// Run the bootstrap process
    pub async fn bootstrap(&mut self) -> anyhow::Result<()> {
        info!("Starting bootstrap process...");
        // Incus owns its processes. Never signal unrelated host services when
        // installing or restarting a container-backed stack.
        if matches!(self.install_mode, InstallMode::Local) {
            self.kill_stack_processes().await?;
        }

        // Install all required components
        self.install_all().await?;

        Ok(())
    }

    /// Install all required components
    pub async fn install_all(&mut self) -> anyhow::Result<()> {
        // If VAULT_ADDR is set and points to a remote server, skip local installation
        // All services are assumed to be running in separate containers
        let vault_addr = match std::env::var("VAULT_ADDR") {
            Ok(addr) => addr,
            Err(_) => String::new(),
        };
        let is_remote_vault = !vault_addr.is_empty()
            && !vault_addr.contains("localhost")
            && !vault_addr.contains("127.0.0.1");

        if is_remote_vault {
            info!(
                "Remote Vault detected ({}), skipping local service installation",
                vault_addr
            );
            info!("All services are assumed to be running in separate containers");
            return Ok(());
        }

        let pm = PackageManager::new(self.install_mode.clone(), self.tenant.clone())?;

        // #3113 — a fresh server installs the infrastructure defaults of a new
        // tenant: every component of the default plan (vault, data services,
        // directory, the local model, DNS, mail, reverse proxy, media, ALM and
        // its runner, the metrics pipeline), in the dependency order the
        // registrations declare. The desktop editions keep a reduced plan.
        //
        // Installing is idempotent: `is_installed` skips a component whose
        // binary is already on disk, and the renderers own their configuration
        // files, so a second run neither re-downloads nor rewrites them.
        let plan = botcorepkg::install_plan::plan(&pm.components, cfg!(feature = "desktop-local"));
        // A component a product file switches off is never installed; its
        // binaries and data on disk are left untouched.
        let plan = crate::product::services_on(plan, |name| *name, crate::product::is_service_off);

        for component in &plan {
            if pm.is_installed(component) {
                if matches!(self.install_mode, InstallMode::Container) {
                    let instance = format!("{}-{component}", pm.tenant);
                    ensure_container_running(&instance)?;
                    if *component == "vault" {
                        botcorepkg::installer_vault::container_env::resume_vault(&instance)?;
                    }
                }
                info!("{} already installed; skipping", component);
            } else {
                info!("Installing {}...", component);
                pm.install(component)
                    .await
                    .with_context(|| format!("Failed to install required component {component}"))?;
                info!("{} installed successfully", component);
            }
            // Local PostgreSQL needs the Vault-generated password at initdb.
            // Prepare Vault before installing the database on a fresh local stack.
            if *component == "vault"
                && matches!(self.install_mode, InstallMode::Local)
                && plan.contains(&"tables")
                && !pm.is_installed("tables")
            {
                let vault_pm = PackageManager::new(self.install_mode.clone(), self.tenant.clone())?;
                tokio::task::spawn_blocking(move || vault_pm.start("vault").map(|_| ())).await??;
                if crate::shared::utils::bootstrap_db_password().is_none() {
                    anyhow::bail!("Vault did not provide the local PostgreSQL bootstrap password");
                }
            }
        }

        Ok(())
    }
}

fn ensure_container_running(instance: &str) -> anyhow::Result<()> {
    use botlib::security::SafeCommand;

    let listed = SafeCommand::new("incus")?
        .args(&["list", instance, "--format", "json"])?
        .execute()?;
    anyhow::ensure!(listed.status.success(), "Could not inspect Incus instance {instance}");
    let instances: Vec<serde_json::Value> = serde_json::from_slice(&listed.stdout)?;
    let state = instances
        .iter()
        .find(|entry| entry["name"].as_str() == Some(instance))
        .and_then(|entry| entry["status"].as_str())
        .with_context(|| format!("Missing state for Incus instance {instance}"))?;
    if state != "Running" {
        let started = SafeCommand::new("incus")?.args(&["start", instance])?.execute()?;
        anyhow::ensure!(started.status.success(), "Could not start Incus instance {instance}");
    }
    Ok(())
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
