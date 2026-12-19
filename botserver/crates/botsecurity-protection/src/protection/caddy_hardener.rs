use anyhow::{Context, Result};
use tracing::info;

use botsecurity_core::command_guard::SafeCommand;

use super::secure_staging::{random_suffix, verify_pushed, SecureStaging};

/// Security headers and rate_limit snippet to inject into every vhost
/// that uses `import tls_config` in the Caddyfile.
const RATE_LIMIT_SNIPPET: &str = r#"
(rate_limit_config) {
    rate_limit {
        zone dynamic {
            key    {remote_host}
            events 100
            window 1s
        }
    }
}
"#;

const SECURITY_HEADERS_SNIPPET: &str = r#"
(security_headers) {
    header {
        Content-Security-Policy "default-src 'self'; script-src 'self'; object-src 'none'; img-src 'self' data: blob:; media-src 'self' blob:;"
        Strict-Transport-Security "max-age=63072000; includeSubDomains; preload"
        X-Frame-Options "DENY"
        X-Content-Type-Options "nosniff"
        Referrer-Policy "strict-origin-when-cross-origin"
        Permissions-Policy "geolocation=(), microphone=(self), camera=(self)"
        -Server
    }
}
"#;

pub struct CaddyHardener;

impl CaddyHardener {
    /// Patch the Caddyfile inside the proxy container:
    /// 1. Add security_headers and rate_limit snippets if missing
    /// 2. Import them in every vhost block (generated `import common` or the
    ///    legacy `import tls_config`)
    /// 3. Reload Caddy (admin API, then the systemd unit when `admin off`)
    ///
    /// `container` and `config_path` come from the installer settings
    /// (`ProxyTarget`), so no reference tenant or fixed path is named here.
    pub async fn apply(container: &str, config_path: &str) -> Result<String> {
        let mut log = String::new();

        let original = Self::read_config(container, config_path).await?;
        let patched = Self::patch_config(&original);

        if patched == original {
            log.push_str("Caddyfile already up to date\n");
            return Ok(log);
        }

        Self::write_config(container, config_path, &patched).await?;
        Self::reload_caddy(container, config_path, &mut log).await?;

        log.push_str("Caddyfile patched and Caddy reloaded\n");
        info!("Caddy hardening applied");
        Ok(log)
    }

    pub async fn status(container: &str) -> Result<String> {
        let out = Self::incus_exec(container, &["caddy", "version"]).await?;
        Ok(out)
    }

    fn patch_config(original: &str) -> String {
        let mut result = original.to_string();

        // Older installs shipped a Policy that blocked the microphone and the
        // camera outright. The web chat records voice notes and photos from
        // the same origin, so upgrade that line when it is present.
        if result.contains(r#"Permissions-Policy "geolocation=(), microphone=(), camera=()""#) {
            result = result.replace(
                r#"Permissions-Policy "geolocation=(), microphone=(), camera=()""#,
                r#"Permissions-Policy "geolocation=(), microphone=(self), camera=(self)""#,
            );
        }

        // Add snippets after the global block (first `}`) if not already present
        if !result.contains("(security_headers)") {
            if let Some(pos) = result.find("\n\n") {
                result.insert_str(pos + 2, SECURITY_HEADERS_SNIPPET);
            }
        }

        if !result.contains("(rate_limit_config)") {
            if let Some(pos) = result.find("\n\n") {
                result.insert_str(pos + 2, RATE_LIMIT_SNIPPET);
            }
        }

        // Add `import security_headers` and `import rate_limit_config` inside
        // every vhost block (the generated file imports `common`; older
        // hand-written files import `tls_config`).
        let mut out = String::with_capacity(result.len() + 512);
        for line in result.lines() {
            out.push_str(line);
            out.push('\n');
            let marker = line.trim();
            if marker == "import tls_config" || marker == "import common" {
                if !result.contains("import security_headers") {
                    out.push_str("    import security_headers\n");
                }
                if !result.contains("import rate_limit_config") {
                    out.push_str("    import rate_limit_config\n");
                }
            }
        }
        out
    }

    async fn read_config(container: &str, config_path: &str) -> Result<String> {
        let out = Self::incus_exec(container, &["cat", config_path]).await?;
        Ok(out)
    }

    async fn write_config(container: &str, config_path: &str, content: &str) -> Result<()> {
        // Stage the payload in a random 0700 dir with a 0600 file (#2790).
        let staging = SecureStaging::new()?;
        let host_tmp_path = staging.stage(content.as_bytes())?;
        let host_tmp = host_tmp_path.to_string_lossy().into_owned();

        // Use an unguessable path inside the container as well, then move it
        // into place. Never reuse a fixed /tmp name that could be pre-created.
        let tmp = format!("/tmp/gb-caddy-config-{}", random_suffix());

        SafeCommand::new("incus")?
            .arg("file")?
            .arg("push")?
            .arg(&host_tmp)?
            .arg(format!("{container}{tmp}"))?
            .execute()
            .context("incus file push failed")?;

        Self::incus_exec(container, &["mv", tmp.as_str(), config_path]).await?;
        verify_pushed(container, config_path, content.as_bytes())?;
        Ok(())
    }

    /// Reload through the admin API when it is enabled, otherwise restart the
    /// unit. The generated default sets `admin off`, so the restart is the
    /// normal path on a fresh install.
    async fn reload_caddy(container: &str, config_path: &str, log: &mut String) -> Result<()> {
        match Self::incus_exec(
            container,
            &[
                "caddy",
                "reload",
                "--config",
                config_path,
                "--adapter",
                "caddyfile",
            ],
        )
        .await
        {
            Ok(_) => {
                log.push_str("Caddy reloaded through the admin API\n");
                Ok(())
            }
            Err(reload_error) => {
                let unit = format!("{container}.service");
                Self::incus_exec(container, &["systemctl", "restart", unit.as_str()])
                    .await
                    .with_context(|| {
                        format!("caddy reload failed ({reload_error}); the unit restart failed too")
                    })?;
                log.push_str("Caddy restarted through systemd (admin API disabled)\n");
                Ok(())
            }
        }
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
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(anyhow::anyhow!(
                "incus exec {container} failed: {}",
                stderr.trim()
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}
