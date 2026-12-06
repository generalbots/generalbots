//! Writing and validating the generated Caddyfile.
//!
//! Split from `proxy_config` (AGENTS.md 450-line rule). The renderer and the
//! tenant defaults stay in the parent module; this file owns the on-disk
//! reconciliation: idempotent bytes, a backup before any replacement, mode
//! 0644 and `caddy validate` before the proxy starts.

use anyhow::{anyhow, Context, Result};
use botlib::security::SafeCommand;
use log::{info, warn};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{
    render_caddyfile, site_routes, tls_name, MailAdminExposure, ProxyUpstreams, CADDYFILE_NAME,
    CONF_DIR,
};
use crate::infra_defaults::{InfraDefaults, TlsMode};

/// Result of reconciling the generated file with the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// The file did not exist and was created.
    Created,
    /// The file already held exactly the rendered bytes.
    Unchanged,
    /// The file differed (operator edit or new defaults) and was replaced
    /// after the previous contents were backed up.
    Replaced,
}

impl WriteOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Unchanged => "unchanged",
            Self::Replaced => "replaced",
        }
    }
}

/// What [`ensure_default_caddyfile`] did.
#[derive(Debug, Clone)]
pub struct CaddyfileWrite {
    pub path: PathBuf,
    pub outcome: WriteOutcome,
    pub backup: Option<PathBuf>,
}

/// Write `conf/Caddyfile` when it is missing or stale.
///
/// Identical bytes are left untouched (no rewrite, no backup). A differing
/// file is copied to `Caddyfile.bak-<epoch>` before it is replaced, so an
/// operator edit is never lost silently.
pub fn ensure_default_caddyfile(
    defaults: &InfraDefaults,
    upstreams: ProxyUpstreams,
    exposure: MailAdminExposure,
) -> Result<CaddyfileWrite> {
    let path = defaults.stack_path.join(CONF_DIR).join(CADDYFILE_NAME);
    let dir = path
        .parent()
        .ok_or_else(|| anyhow!("Caddyfile path has no parent: {}", path.display()))?;
    std::fs::create_dir_all(dir)
        .with_context(|| format!("cannot create config directory {}", dir.display()))?;
    let rendered = render_caddyfile(defaults, upstreams, exposure);

    match std::fs::read(&path) {
        Ok(existing) if existing == rendered.as_bytes() => {
            info!(
                "Caddyfile: {} is already current ({} sites, tls={})",
                path.display(),
                site_routes(defaults, upstreams, exposure).len(),
                tls_name(defaults.tls_mode)
            );
            Ok(CaddyfileWrite {
                path,
                outcome: WriteOutcome::Unchanged,
                backup: None,
            })
        }
        Ok(_) => {
            let backup = backup_path(&path);
            std::fs::copy(&path, &backup).with_context(|| {
                format!(
                    "cannot back up the existing Caddyfile {} to {}",
                    path.display(),
                    backup.display()
                )
            })?;
            info!(
                "Caddyfile: backed up the edited {} to {}",
                path.display(),
                backup.display()
            );
            write_atomic(&path, &rendered)?;
            log_written(defaults, upstreams, exposure, &path, "replaced");
            Ok(CaddyfileWrite {
                path,
                outcome: WriteOutcome::Replaced,
                backup: Some(backup),
            })
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            write_atomic(&path, &rendered)?;
            log_written(defaults, upstreams, exposure, &path, "created");
            Ok(CaddyfileWrite {
                path,
                outcome: WriteOutcome::Created,
                backup: None,
            })
        }
        Err(error) => Err(anyhow!(
            "cannot read the existing Caddyfile {}: {error}",
            path.display()
        )),
    }
}

fn log_written(
    defaults: &InfraDefaults,
    upstreams: ProxyUpstreams,
    exposure: MailAdminExposure,
    path: &Path,
    action: &str,
) {
    let routes: Vec<String> = site_routes(defaults, upstreams, exposure)
        .iter()
        .map(|site| format!("{} -> 127.0.0.1:{}", site.host, site.upstream_port))
        .collect();
    info!(
        "Caddyfile: {action} {} (tls={}; mail-admin={}; {})",
        path.display(),
        tls_name(defaults.tls_mode),
        mail_admin_summary(defaults, exposure),
        routes.join(", ")
    );
}

/// Human-readable exposure state for the install log, with the documented URL
/// when the operator opted in.
fn mail_admin_summary(defaults: &InfraDefaults, exposure: MailAdminExposure) -> String {
    match exposure.site_url(defaults) {
        Some(url) => format!("public at {url}"),
        None => "private (set GB_MAIL_ADMIN_PUBLIC=true to expose)".to_string(),
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    PathBuf::from(format!("{}.bak-{stamp}", path.display()))
}

fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow!("Caddyfile path has no file name: {}", path.display()))?;
    let tmp = path.with_file_name(format!(".{file_name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, content)
        .with_context(|| format!("cannot stage the generated Caddyfile at {}", tmp.display()))?;
    set_config_permissions(&tmp)?;
    replace_file(&tmp, path)?;
    Ok(())
}

#[cfg(unix)]
fn set_config_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644))
        .with_context(|| format!("cannot set mode 0644 on {}", path.display()))
}

#[cfg(not(unix))]
fn set_config_permissions(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn replace_file(tmp: &Path, target: &Path) -> Result<()> {
    std::fs::rename(tmp, target)
        .with_context(|| format!("cannot move the Caddyfile into {}", target.display()))
}

#[cfg(not(unix))]
fn replace_file(tmp: &Path, target: &Path) -> Result<()> {
    if target.exists() {
        std::fs::remove_file(target)
            .with_context(|| format!("cannot replace {}", target.display()))?;
    }
    std::fs::rename(tmp, target)
        .with_context(|| format!("cannot move the Caddyfile into {}", target.display()))
}

/// Validate a generated Caddyfile with the stack's own binary.
///
/// The validation output travels back in the error, so an install fails with
/// Caddy's message instead of starting a broken proxy.
pub fn validate_caddyfile(caddy_bin: &Path, config: &Path) -> Result<()> {
    use botlib::security::command_guard::CommandGuardError;

    fn invalid(error: CommandGuardError) -> anyhow::Error {
        anyhow!("invalid caddy argument: {error}")
    }

    let program = caddy_bin.to_string_lossy();
    let config_arg = config.to_string_lossy();
    let output = SafeCommand::new(&program)
        .map_err(|error| anyhow!("cannot run {}: {error}", caddy_bin.display()))?
        .arg("validate")
        .map_err(invalid)?
        .arg("--adapter")
        .map_err(invalid)?
        .arg("caddyfile")
        .map_err(invalid)?
        .arg("--config")
        .map_err(invalid)?
        .arg(config_arg.as_ref())
        .map_err(invalid)?
        .execute()
        .map_err(|error| anyhow!("caddy validate failed to run: {error}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            stderr.trim().to_string()
        };
        return Err(anyhow!(
            "caddy validate rejected {}: {detail}",
            config.display()
        ));
    }
    Ok(())
}

/// Render and write the default Caddyfile without validating it.
///
/// Used by the install hook, where the proxy binary does not exist yet. The
/// routing comes from the topology the installer generated (#3245): upstream
/// ports, the mail admin exposure and the tenant defaults are read from
/// `conf/topology.json`, so the decision is configuration and never a
/// hand-edited container file or a hand-set environment variable.
pub fn write_default_caddyfile(stack: &Path) -> Result<CaddyfileWrite> {
    let defaults = resolve_defaults(stack);
    ensure_default_caddyfile(
        &defaults,
        ProxyUpstreams::from_stack(stack),
        MailAdminExposure::from_stack(stack),
    )
}

fn resolve_defaults(stack: &Path) -> InfraDefaults {
    let defaults = InfraDefaults::from_stack(stack);
    if defaults.tls_mode == TlsMode::Acme && defaults.platform_domain.ends_with(".local") {
        warn!(
            "Caddyfile: tls=acme with the development domain {}; ACME cannot complete. Set GB_TLS_MODE=internal",
            defaults.platform_domain
        );
    }
    defaults
}

/// Render, write and validate the default Caddyfile before the proxy starts.
///
/// When the proxy binary is not on disk yet (a component that is installed
/// later), validation is skipped with a warning: the start command will fail
/// on its own until the binary exists.
pub fn prepare_proxy(stack: &Path, caddy_bin: &Path) -> Result<CaddyfileWrite> {
    let write = write_default_caddyfile(stack)?;
    if caddy_bin.is_file() {
        validate_caddyfile(caddy_bin, &write.path)?;
        info!("Caddyfile: {} passed caddy validate", write.path.display());
    } else {
        warn!(
            "Caddyfile: caddy binary missing at {}; skipped validation (the proxy cannot start until it is installed)",
            caddy_bin.display()
        );
    }
    Ok(write)
}

/// Binary path of the proxy inside a component directory.
pub fn caddy_binary(bin_dir: &Path) -> PathBuf {
    if cfg!(windows) {
        bin_dir.join("caddy.exe")
    } else {
        bin_dir.join("caddy")
    }
}
