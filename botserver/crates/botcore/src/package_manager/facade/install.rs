use super::*;
use crate::package_manager::ContainerSettings;

/// #2708 — data files (including inference models) must be verified before
/// they are copied into the stack, with the same policy as component archives.
fn verify_data_file(path: &std::path::Path, url: &str, component: &str) -> Result<()> {
    match botcorepkg::installer::checksum_for_url(url) {
        Some(expected) if !expected.trim().is_empty() => {
            botcorepkg::checksum::verify_download(path, &expected, component)
        }
        _ => {
            if botcorepkg::checksum::require_checksums() {
                Err(anyhow::anyhow!(
                    "no SHA-256 pin for data file '{url}' and GB_REQUIRE_CHECKSUMS is on"
                ))
            } else {
                log::warn!("No SHA-256 pin for data file '{url}'; it is NOT verified");
                Ok(())
            }
        }
    }
}

impl PackageManager {
    #[cfg(windows)]
    pub fn prepare_installed_windows_component(&self, name: &str) -> Result<()> {
        let component = self.components.get(name)
            .context(format!("Component '{name}' not found"))?;
        self.run_commands(&component.pre_install_cmds_windows, "local", name)?;
        self.run_commands(&component.post_install_cmds_windows, "local", name)
    }

    pub async fn install(&self, component_name: &str) -> Result<Option<InstallResult>> {
        let component = self
            .components
            .get(component_name)
            .context(format!("Component '{}' not found", component_name))?;
        trace!(
            "Starting installation of component '{}' in {:?} mode",
            component_name,
            self.mode
        );
        for dep in &component.dependencies {
            if !self.is_installed(dep) {
                warn!("Installing missing dependency: {}", dep);
                Box::pin(self.install(dep)).await?;
            }
        }
        let result = match self.mode {
            InstallMode::Local => {
                self.install_local(component).await?;
                None
            }
            InstallMode::Container => Some(self.install_container(component)?),
        };
        trace!(
            "Component '{}' installation completed successfully",
            component_name
        );
        Ok(result)
    }
    pub async fn install_local(&self, component: &ComponentConfig) -> Result<()> {
        trace!(
            "Installing component '{}' locally to {}",
            component.name,
            self.base_path.display()
        );
        self.create_directories(&component.name)?;
        let (pre_cmds, post_cmds) = match self.os_type {
            OsType::Linux => (
                &component.pre_install_cmds_linux,
                &component.post_install_cmds_linux,
            ),
            OsType::MacOS => (
                &component.pre_install_cmds_macos,
                &component.post_install_cmds_macos,
            ),
            OsType::Windows => (
                &component.pre_install_cmds_windows,
                &component.post_install_cmds_windows,
            ),
        };
        self.run_commands(pre_cmds, "local", &component.name)?;
        // #3245 — the generators below resolve their endpoints from the
        // generated service topology; write it before the first one runs.
        botcorepkg::stack_topology::StackTopology::ensure(
            &self.base_path,
            &self.tenant,
            &self.components,
        )
        .map_err(|error| anyhow::anyhow!("cannot generate the service topology: {error}"))?;
        // #3111 — Vector cannot start without `conf/monitoring/vector.toml`.
        // Render it from the stack paths before the binary is fetched so the
        // post-install `vector validate` step has a file to check.
        if component.name == "observability" {
            botcorepkg::observability_config::ensure_vector_config(&self.base_path).map_err(
                |error| anyhow::anyhow!("cannot render the Vector pipeline config: {error}"),
            )?;
        }
        // #3109 — CoreDNS reads `conf/dns/Corefile`, which nothing else writes.
        // Render the Corefile and the tenant zone before the binary is fetched.
        if component.name == "dns" {
            botcorepkg::dns_config::ensure_defaults(&self.base_path).map_err(|error| {
                anyhow::anyhow!("cannot render the DNS defaults: {error}")
            })?;
        }
        // #3108 — Caddy reads `conf/Caddyfile`, which nothing else writes.
        // Render it before the binary is fetched; the start hook validates it.
        if component.name == "proxy" {
            botcorepkg::proxy_config::write_default_caddyfile(&self.base_path).map_err(
                |error| anyhow::anyhow!("cannot render the default Caddyfile: {error}"),
            )?;
        }
        // #3105 — Stalwart reads `conf/email/config.toml`, which nothing else
        // writes. Render it before the binary is fetched so a fresh install
        // never starts the mail service against a missing file.
        if component.name == "email" {
            botcorepkg::stalwart_config::ensure_stalwart_config(&self.base_path).map_err(
                |error| anyhow::anyhow!("cannot render the Stalwart config: {error:#}"),
            )?;
        }
        // #3110 — LiveKit reads `conf/meet/config.yaml` and the certificate pair
        // the start command names; nothing else writes either. Render them before
        // the binary is fetched so a fresh install can start the media service.
        if component.name == "meet" {
            botcorepkg::meet_config::ensure_meet_config(&self.base_path).map_err(|error| {
                anyhow::anyhow!("cannot render the LiveKit config: {error:#}")
            })?;
        }
        self.install_system_packages(component)?;
        if let Some(url) = &component.download_url {
            let url = url.clone();
            let name = component.name.clone();
            let binary_name = component.effective_binary_name();
            self.download_and_install(&url, &name, binary_name.as_deref())
                .await?;
            if name == "llm" {
                self.finish_llm_install(&url).await?;
            }
        }
        if !component.data_download_list.is_empty() {
            let cache_base = self.base_path.parent().unwrap_or(&self.base_path);
            let cache = match DownloadCache::new(cache_base) {
                Ok(c) => Some(c),
                Err(e) => { log::debug!("cannot initialise download cache: {e}"); None }
            };

            for url in &component.data_download_list {
                let filename = cache
                    .as_ref()
                    .and_then(|c| c.filename_for_url(url))
                    .unwrap_or_else(|| DownloadCache::extract_filename(url));
                let output_path = self
                    .base_path
                    .join("data")
                    .join(&component.name)
                    .join(&filename);
                // #2708 — data files include the GGUF models that llama-server
                // loads. Verify them with the same policy as component archives:
                // the pin follows the URL into `[models]` of 3rdparty.toml, and
                // a mismatch (or a missing pin under GB_REQUIRE_CHECKSUMS) is
                // fatal before the file is copied into data/llm.
                let expected = botcorepkg::checksum::pin_or_empty(
                    cache
                        .as_ref()
                        .and_then(|c| c.checksum_for_url(url))
                        .or_else(|| botcorepkg::installer::checksum_for_url(url)),
                );

                if output_path.exists() {
                    botcorepkg::checksum::verify_download(&output_path, &expected, &filename)?;
                    info!("Data file already exists: {}", output_path.display());
                    continue;
                }

                if let Some(parent) = output_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }

                if let Some(ref c) = cache {
                    if let Some(cached_path) = c.get_cached_path(&filename) {
                        info!("Using cached data file: {}", cached_path.display());
                        botcorepkg::checksum::verify_download(&cached_path, &expected, &filename)?;
                        std::fs::copy(&cached_path, &output_path)?;
                        continue;
                    }
                }

                if cfg!(feature = "desktop-local") && !desktop_download_allowed() {
                    return Err(anyhow::anyhow!(
                        "Offline mode: data file '{}' for '{}' not found in bundled installers. \
                         Desktop-local builds must not download at runtime.",
                        filename, component.name
                    ).into());
                }

                let download_target = if let Some(ref c) = cache {
                    c.get_cache_path(&filename)
                } else {
                    output_path.clone()
                };

                info!("Downloading data file: {}", url);
                println!("Downloading {}", url);
                let target = match download_target.to_str() {
                    Some(target) => target,
                    None => {
                        log::warn!(
                            "Download target path is not valid UTF-8: {}",
                            download_target.display()
                        );
                        ""
                    }
                };
                utils::download_file(url, target).await?;
                botcorepkg::checksum::verify_download(&download_target, &expected, &filename)?;

                if cache.is_some() && download_target != output_path {
                    std::fs::copy(&download_target, &output_path)?;
                    info!("Copied cached file to: {}", output_path.display());
                }
            }
        }
        self.run_commands(post_cmds, "local", &component.name)?;

        Ok(())
    }
    pub fn install_container_only(&self, component_name: &str) -> Result<InstallResult> {
        // #3112 — container creation follows the same declared contract as the
        // full install. A name with no registration keeps the documented
        // defaults: privileged, unlimited and nothing published.
        let settings = match self.components.get(component_name) {
            Some(component) => component.container_settings(&self.tenant),
            None => ContainerSettings::new(
                &format!("{}-{}", self.tenant, component_name),
                "",
                botcorepkg::container::DEFAULT_CONTAINER_USER,
                "",
                "",
            ),
        };
        let container_name = settings.container_name.clone();
        let resolv_conf = settings.network.resolv_conf();

        self.launch_container(&settings)?;

        let container_ip = Self::get_container_ip(&container_name, &resolv_conf)?;

        info!("Container '{}' created successfully at IP: {}", container_name, container_ip);

        Ok(InstallResult {
            component: component_name.to_string(),
            container_name: container_name.clone(),
            container_ip: container_ip.clone(),
            ports: vec![],
            env_vars: std::collections::HashMap::new(),
            connection_info: format!(
                "Container '{}' created successfully at IP: {}\nRun without --container-only to complete installation.",
                container_name, container_ip
            ),
        })
    }
}
