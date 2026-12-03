use anyhow::{Context, Result};
use tracing::info;

use botsecurity_core::command_guard::SafeCommand;

use super::secure_staging::{verify_pushed, SecureStaging};
use super::targets::ProtectionTargets;

/// Corefile template with ACL (anti-amplification) + errors plugin.
/// Zones are passed in at runtime; the forward/catch-all block is always added.
const COREFILE_ZONE_TEMPLATE: &str = r#"{zone}:53 {{
    file /opt/gbo/data/{zone}.zone
    bind 0.0.0.0
    acl {{
        allow type ANY net 10.0.0.0/8 127.0.0.0/8
        allow type ANY net {server_ip}/32
        allow type A net 0.0.0.0/0
        allow type AAAA net 0.0.0.0/0
        allow type MX net 0.0.0.0/0
        allow type TXT net 0.0.0.0/0
        allow type NS net 0.0.0.0/0
        allow type SOA net 0.0.0.0/0
        allow type SRV net 0.0.0.0/0
        allow type CNAME net 0.0.0.0/0
        allow type HTTPS net 0.0.0.0/0
        block
    }}
    cache
    errors
}}

"#;

const COREFILE_FORWARD: &str = r#". {
    forward . 8.8.8.8 1.1.1.1
    cache
    errors
    log
}
"#;

pub struct DnsHardener;

impl DnsHardener {
    /// Patch the Corefile inside the DNS container:
    /// 1. Add ACL (anti-amplification) to each zone block if missing
    /// 2. Add errors plugin to all blocks
    /// 3. Reload CoreDNS (SIGHUP)
    ///
    /// Container, path, zones and public address come from the installer
    /// settings (`ProtectionTargets`); no reference tenant is named here.
    pub async fn apply(targets: &ProtectionTargets) -> Result<String> {
        if targets.dns_zones.is_empty() {
            return Ok("No DNS zones configured (GB_DNS_ZONES); skipped\n".to_string());
        }
        if targets.public_ip.trim().is_empty() {
            return Ok("No public IP configured (GB_PUBLIC_IP); skipped\n".to_string());
        }

        let mut log = String::new();

        let original = Self::read_config(&targets.dns_container, &targets.dns_config).await?;

        // If already hardened, skip
        if original.contains("acl {") {
            log.push_str("Corefile already hardened\n");
            return Ok(log);
        }

        let mut patched = String::new();
        for zone in &targets.dns_zones {
            patched.push_str(
                &COREFILE_ZONE_TEMPLATE
                    .replace("{zone}", zone)
                    .replace("{server_ip}", targets.public_ip.trim()),
            );
        }
        patched.push_str(COREFILE_FORWARD);

        Self::write_config(&targets.dns_container, &targets.dns_config, &patched).await?;
        Self::reload_coredns(&targets.dns_container, &mut log).await?;

        log.push_str("Corefile hardened (ACL + errors) and CoreDNS reloaded\n");
        info!("CoreDNS hardening applied");
        Ok(log)
    }

    pub async fn status(container: &str) -> Result<String> {
        let out = Self::incus_exec(container, &["coredns", "--version"]).await?;
        Ok(out)
    }

    async fn read_config(container: &str, config_path: &str) -> Result<String> {
        let out = Self::incus_exec(container, &["cat", config_path]).await?;
        Ok(out)
    }

    async fn write_config(container: &str, config_path: &str, content: &str) -> Result<()> {
        // Stage in a random 0700 dir with a 0600 file instead of the old
        // world-predictable /tmp/gb-corefile (#2790).
        let staging = SecureStaging::new()?;
        let host_tmp_path = staging.stage(content.as_bytes())?;
        let host_tmp = host_tmp_path.to_string_lossy().into_owned();

        SafeCommand::new("incus")?
            .arg("file")?
            .arg("push")?
            .arg(&host_tmp)?
            .arg(format!("{container}{config_path}"))?
            .execute()
            .context("incus file push Corefile failed")?;

        verify_pushed(container, config_path, content.as_bytes())?;
        Ok(())
    }

    async fn reload_coredns(container: &str, log: &mut String) -> Result<()> {
        Self::incus_exec(container, &["pkill", "-HUP", "coredns"])
            .await
            .context("CoreDNS SIGHUP failed")?;
        log.push_str("CoreDNS reloaded\n");
        Ok(())
    }

    async fn incus_exec(container: &str, cmd: &[&str]) -> Result<String> {
        let mut c = SafeCommand::new("incus")?
            .arg("exec")?
            .arg(container)?
            .arg("--")?;
        for arg in cmd {
            c = c.arg(arg)?;
        }
        let out = c.execute().context("incus exec failed")?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}
