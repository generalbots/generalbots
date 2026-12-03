use super::*;
use crate::package_manager::ContainerSettings;

impl PackageManager {
    /// Publish exactly the ports the container contract declares (#3112): a
    /// proxy device exists only for `published_ports`. An internal listener
    /// (database, cache, vault, admin API) has no device because the component
    /// keeps it out of that list. Bind address and forward target are contract
    /// fields, never literals here.
    pub fn setup_port_forwarding(&self, settings: &ContainerSettings) -> Result<()> {
        let container = settings.container_name.as_str();
        for port in &settings.published_ports {
            let device_name = format!("port-{}", port);
            drop(safe_incus(&["config", "device", "remove", container, &device_name]));
            let listen_arg = format!("listen=tcp:{}:{}", settings.published_bind, port);
            let connect_arg = format!("connect=tcp:{}:{}", settings.publish_target, port);
            let output = safe_incus(&[
                "config",
                "device",
                "add",
                container,
                &device_name,
                "proxy",
                &listen_arg,
                &connect_arg,
            ])
            .ok_or_else(|| anyhow::anyhow!("Failed to execute lxc port forward command"))?;
            if !output.status.success() {
                warn!("Failed to setup port forwarding for port {}", port);
            }
            trace!(
                "Port forwarding configured: {} -> container {}",
                port,
                container
            );
        }
        Ok(())
    }
}
