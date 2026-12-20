use super::*;
use crate::package_manager::ContainerSettings;

impl PackageManager {
    /// Launch the instance named by the contract (#3112). Image order,
    /// isolation profile, resource ceilings and the root-disk quota all come
    /// from `ContainerSettings`; nothing is decided here. Shared by the full
    /// install and by `--container-only`.
    pub(super) fn launch_container(&self, settings: &ContainerSettings) -> Result<()> {
        let container_name = settings.container_name.as_str();
        let launch_config = settings.incus_launch_config();

        drop(safe_incus_admin(&["init", "--auto"]));
        anyhow::ensure!(
            !botcorepkg::facade_container::container_exists(container_name),
            "Incus instance {container_name} already exists"
        );

        let images = [
            "ubuntu:24.04",
            "ubuntu:22.04",
            "images:debian/12",
            "images:debian/11",
        ];

        let mut last_error = String::new();
        let mut success = false;

        for image in &images {
            info!("Attempting to create container with image: {}", image);
            let mut args: Vec<String> = vec![
                "launch".to_string(),
                (*image).to_string(),
                container_name.to_string(),
            ];
            for entry in &launch_config {
                args.push("-c".to_string());
                args.push(entry.clone());
            }
            let argv: Vec<&str> = args.iter().map(String::as_str).collect();
            let output = safe_incus(&argv);

            let output = match output {
                Some(o) => o,
                None => continue,
            };

            if output.status.success() {
                info!("Successfully created container with image: {}", image);
                success = true;
                break;
            }
            last_error = String::from_utf8_lossy(&output.stderr).to_string();
            warn!("Failed to create container with {}: {}", image, last_error);

            if botcorepkg::facade_container::container_exists(container_name) {
                break;
            }
        }

        if !success {
            return Err(anyhow::anyhow!(
                "Could not launch Incus instance {container_name}: {}",
                last_error
            ));
        }
        // A root-disk ceiling is a device property, so it is applied once the
        // container exists. No component declares one today (the default is
        // unlimited); the pool may still refuse the quota, hence the warning.
        if let Some(size) = settings.resources.root_disk.as_deref() {
            let size_arg = format!("size={size}");
            if let Some(output) = safe_incus(&[
                "config",
                "device",
                "set",
                container_name,
                "root",
                &size_arg,
            ]) {
                if !output.status.success() {
                    warn!(
                        "Could not apply the {size} root disk ceiling to {container_name}: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    );
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
        Ok(())
    }

    pub fn install_container(&self, component: &ComponentConfig) -> Result<InstallResult> {
        // #3112 — the run contract is declared, not improvised here: container
        // name, isolation profile, resource ceilings, resolvers and published
        // ports all come from the component's `ContainerSettings`. A component
        // that declared none gets the documented defaults, which reproduce the
        // pre-#3112 install exactly.
        let settings = component.container_settings(&self.tenant);
        let container_name = settings.container_name.clone();
        self.launch_container(&settings)?;
        self.exec_in_container(
            &container_name,
            &format!(
                "mkdir -p {root}/bin {root}/data {root}/conf {root}/logs",
                root = botcorepkg::container::DEFAULT_CONTAINER_ROOT
            ),
        )?;
        // Attach the persistent paths before installers populate them.
        self.mount_container_directories(&container_name, &component.name)?;

        // The resolver list comes from the network contract; an empty list
        // leaves the image's own `/etc/resolv.conf` untouched.
        let resolv_conf = settings.network.resolv_conf();
        if !resolv_conf.is_empty() {
            self.exec_in_container(
                &container_name,
                &format!("printf '%s' '{resolv_conf}' > /etc/resolv.conf"),
            )?;
        }

        self.exec_in_container(&container_name, "apt-get update -qq")?;
        self.exec_in_container(
            &container_name,
            "DEBIAN_FRONTEND=noninteractive apt-get install -y -qq wget unzip curl ca-certificates",
        )?;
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
        self.run_commands(pre_cmds, &container_name, &component.name)?;
        // #3111 — a container has no shared filesystem with the host, so the
        // pipeline config is rendered on the host and pushed before the binary
        // is downloaded and the service starts.
        if component.name == "observability" {
            botcorepkg::observability_config::push_container_vector_config(
                &container_name,
                &self.base_path,
            )
            .map_err(|error| {
                    anyhow::anyhow!(
                        "cannot write the Vector pipeline config into {container_name}: {error}"
                    )
                })?;
        }
        // #3105 — the mail service reads `conf/email/config.toml`; render it on
        // the host and push it (0600) before the binary is downloaded.
        if component.name == "email" {
            botcorepkg::stalwart_config::push_container_stalwart_config(
                &container_name,
                &self.base_path,
            )
            .map_err(|error| {
                anyhow::anyhow!(
                    "cannot write the Stalwart config into {container_name}: {error:#}"
                )
            })?;
        }
        // #3110 — the media service needs its generated config and certificate
        // pair inside its own container; render on the host and push them (0600).
        if component.name == "meet" {
            botcorepkg::meet_config::push_container_meet_config(
                &container_name,
                &self.base_path,
            )
            .map_err(|error| {
                anyhow::anyhow!(
                    "cannot write the LiveKit config into {container_name}: {error:#}"
                )
            })?;
        }
        let packages = match self.os_type {
            OsType::Linux => &component.linux_packages,
            OsType::MacOS => &component.macos_packages,
            OsType::Windows => &component.windows_packages,
        };
        if !packages.is_empty() {
            let pkg_list = packages.join(" ");
            self.exec_in_container(&container_name, "apt-get update -qq")?;
            self.exec_in_container(
                &container_name,
                &format!(
                    "DEBIAN_FRONTEND=noninteractive apt-get install -y -qq {}",
                    pkg_list
                ),
            )?;
        }
        if let Some(url) = &component.download_url {
            self.download_in_container(
                &container_name,
                url,
                &component.name,
                component.binary_name.as_deref(),
            )?;
        }
        self.run_commands(post_cmds, &container_name, &component.name)?;
        self.exec_in_container(
            &container_name,
            &format!(
                "useradd --system --no-create-home --shell /bin/false {}",
                settings.user
            ),
        )?;
        let exec_cmd = if component.name == "vault" {
            botcorepkg::installer_vault::container_env::SERVICE_COMMAND
        } else {
            &component.exec_cmd
        };
        if !exec_cmd.is_empty() {
            self.create_container_service(
                &container_name,
                &component.name,
                exec_cmd,
                &component.env_vars,
            )?;
        }
        // #3112 — publish exactly the contract's `published_ports`; internal
        // listeners never get a proxy device.
        self.setup_port_forwarding(&settings)?;

        let container_ip = Self::get_container_ip(&container_name, &resolv_conf)?;

        if component.name == "vault" {
            Self::initialize_vault(&container_name, &container_ip)?;
        }

        let (connection_info, env_vars) =
            self.generate_connection_info(&component.name, &container_ip, &settings.internal_ports);

        trace!(
            "Container installation of '{}' completed in {}",
            component.name,
            container_name
        );

        Ok(InstallResult {
            component: component.name.clone(),
            container_name,
            container_ip,
            ports: settings.internal_ports,
            env_vars,
            connection_info,
        })
    }

    /// Poll for the container address, falling back to a static one. The
    /// resolver body is the network contract's, so the DHCP-failure path writes
    /// the same nameservers as the normal one (#3112).
    pub(super) fn get_container_ip(container_name: &str, resolv_conf: &str) -> Result<String> {
        // Poll up to 30s for DHCP to assign an IPv4
        for _ in 0..15 {
            std::thread::sleep(std::time::Duration::from_secs(2));

            if let Some(o) = safe_incus(&["list", container_name, "-c", "4", "--format", "csv"]) {
                if o.status.success() {
                    let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    let ip = out.split([' ', '(']).next().unwrap_or("").trim();
                    if !ip.is_empty() && ip.contains('.') {
                        return Ok(ip.to_string());
                    }
                }
            }

            if let Some(o) = safe_incus(&["exec", container_name, "--", "hostname", "-I"]) {
                if o.status.success() {
                    let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if let Some(ip) = out.split_whitespace().find(|s| s.contains('.')) {
                        return Ok(ip.to_string());
                    }
                }
            }
        }

        // DHCP failed (common in privileged containers where systemd-networkd can't run).
        // Assign a static IP on the lxdbr0 bridge (10.43.228.0/24).
        warn!("DHCP timeout for '{}', assigning static IP via lxdbr0", container_name);
        let static_ip = Self::assign_static_ip(container_name, resolv_conf)?;
        Ok(static_ip)
    }

    pub(super) fn assign_static_ip(container_name: &str, resolv_conf: &str) -> Result<String> {
        // Discover the host bridge gateway and subnet dynamically from the container's default route.
        // The container already has IPv6 + a link on eth0, so we can read the bridge from the host.
        let bridge_info = SafeCommand::new("ip")
            .and_then(|c| c.args(&["-4", "addr", "show", "lxdbr0"]))
            .ok()
            .and_then(|cmd| cmd.execute().ok())
            .and_then(|o| {
                let out = String::from_utf8_lossy(&o.stdout).to_string();
                // Extract "10.x.x.x/prefix" from "inet 10.x.x.x/24 ..."
                out.lines()
                    .find(|l| l.contains("inet "))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .map(|s| s.to_string())
            });

        let (gateway, prefix) = match bridge_info.as_deref().and_then(|cidr| {
            let (ip, pfx_str) = cidr.split_once('/')?;
            let parts: Vec<&str> = ip.split('.').collect();
            let base = format!("{}.{}.{}.", parts[0], parts[1], parts[2]);
            let pfx = pfx_str.parse::<u8>().ok()?;
            Some((ip.to_string(), format!("{base}{{octet}}/{pfx}")))
        }) {
            Some(pair) => pair,
            None => return Err(anyhow::anyhow!("Cannot determine lxdbr0 subnet")),
        };

        // Derive last octet from MAC to avoid collisions (range 100-249).
        let mac_out = safe_incus(&["exec", container_name, "--", "cat", "/sys/class/net/eth0/address"]);
        let octet = mac_out
            .and_then(|o| o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string()))
            .and_then(|mac| {
                let parts: Vec<&str> = mac.split(':').collect();
                let a = u8::from_str_radix(parts.get(4)?, 16).ok()?;
                let b = u8::from_str_radix(parts.get(5)?, 16).ok()?;
                Some(100u16 + (u16::from(a) * 256 + u16::from(b)) % 150)
            })
            .unwrap_or(100);

        let cidr = prefix.replace("{octet}", &octet.to_string());
        let ip = cidr.split('/').next().unwrap_or("").to_string();

        safe_incus(&["exec", container_name, "--", "ip", "addr", "add", &cidr, "dev", "eth0"]);
        safe_incus(&["exec", container_name, "--", "ip", "route", "add", "default", "via", &gateway]);
        let resolv_step = if resolv_conf.is_empty() {
            String::new()
        } else {
            format!("printf '{resolv_conf}' > /etc/resolv.conf && ")
        };
        safe_incus(&["exec", container_name, "--", "bash", "-c",
            &format!("{resolv_step}printf '#!/bin/sh\\nip addr add {cidr} dev eth0 2>/dev/null||true\\nip route add default via {gateway} 2>/dev/null||true\\nexit 0\\n' > /etc/rc.local && \
                      chmod +x /etc/rc.local && systemctl enable rc-local 2>/dev/null||true")]);

        info!("Assigned static IP {} to container '{}'", ip, container_name);
        Ok(ip)
    }
}
