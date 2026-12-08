use super::*;

impl BootstrapManager {
    pub fn system_status(&self) -> BootstrapProgress {
        BootstrapProgress::StartingComponent("System".to_string())
    }

    /// Run the bootstrap process
    pub async fn bootstrap(&mut self) -> anyhow::Result<()> {
        info!("Starting bootstrap process...");
        // Kill any existing processes
        self.kill_stack_processes().await?;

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
                info!("{} already installed; skipping", component);
            } else {
                info!("Installing {}...", component);
                match pm.install(component).await {
                    Ok(Some(_)) => info!("{} installed successfully", component),
                    Ok(None) => info!("{} installation returned no result", component),
                    Err(e) => warn!("Failed to install {}: {}", component, e),
                }
            }
            // Local PostgreSQL needs the Vault-generated password at initdb.
            // Prepare Vault before installing the database on a fresh dev stack.
            if *component == "vault"
                && std::env::var("GB_ROOTLESS_WEB").as_deref() == Ok("1")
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

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
