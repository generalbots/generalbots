//! Resolve the container contract (issue #3112) from the component registry.
//!
//! Split from `configure_iptables_nat` to keep that file under the 450-line
//! budget. A component that declared `container: None` still gets a complete
//! contract: `ComponentConfig::container_settings` derives the documented
//! defaults, so the NAT and service paths never see "settings not found".

use super::*;
use crate::package_manager::component::ComponentConfig;

impl PackageManager {
    /// The registration behind a container name: either the component name
    /// itself (`cache`) or the tenant-prefixed container (`acme-cache`).
    pub(super) fn component_for_container(&self, container: &str) -> Result<&ComponentConfig> {
        if let Some(component) = self.components.get(container) {
            return Ok(component);
        }
        let prefix = format!("{}-", self.tenant);
        if let Some(name) = container.strip_prefix(&prefix) {
            if let Some(component) = self.components.get(name) {
                return Ok(component);
            }
        }
        Err(anyhow::anyhow!(
            "no component registration for container '{container}'"
        ))
    }

    /// Read the container's current IPv4 address without assigning one; the NAT
    /// destination must come from the live container, never from a literal.
    pub(super) fn live_container_ip(&self, container: &str) -> Result<String> {
        let output = SafeCommand::new("incus")?
            .arg("list")?
            .arg(container)?
            .arg("-c")?
            .arg("4")?
            .arg("--format")?
            .arg("csv")?
            .execute()?;
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let ip = stdout.trim().split([' ', '(']).next().unwrap_or("").trim();
            if !ip.is_empty() && ip.contains('.') {
                return Ok(ip.to_string());
            }
        }
        Err(anyhow::anyhow!(
            "container '{container}' has no IPv4 address yet; cannot derive its NAT destination"
        ))
    }

    /// The declared contract, or the documented defaults, always named after the
    /// container that actually exists.
    pub(super) fn resolve_container_settings(&self, container: &str) -> Result<ContainerSettings> {
        let component = self.component_for_container(container)?;
        let mut settings = component.container_settings(&self.tenant);
        if settings.container_name != container {
            settings.container_name = container.to_string();
        }
        Ok(settings)
    }
}
