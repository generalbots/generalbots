//! Install/start hooks and the idempotent writer for the generated LiveKit
//! configuration (#3110).
//!
//! [`ensure_meet_config`] runs before the component is installed and before
//! every start, so a restart repairs a deleted or stale file. Container installs
//! share no filesystem with the host, so [`push_container_meet_config`] renders
//! on the host and places the same bytes (plus the certificate pair) inside the
//! component container.

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::infra_defaults::InfraDefaults;

use super::secrets::{ensure_certificate_pair, resolve_keys, resolve_turn};
use super::validate::validate_rendered;
use super::{
    key_source_label, render_meet_config, set_mode, MeetConfigInputs, MeetConfigOutcome, MeetKeys,
    CONTAINER_STACK_PATH,
};

fn backup_path(config: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let name = config
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config.yaml".to_string());
    let mut candidate = config.with_file_name(format!("{name}.prev-{stamp}"));
    let mut counter = 1_u32;
    while candidate.exists() && counter < 1000 {
        candidate = config.with_file_name(format!("{name}.prev-{stamp}-{counter}"));
        counter = counter.saturating_add(1);
    }
    candidate
}

/// Write `rendered` at `target`, idempotently and `0600`.
///
/// * identical bytes -> no write at all;
/// * missing file -> created;
/// * differing file -> copied to `<name>.prev-<epoch>` first;
/// * a file that fails [`validate_rendered`] is refused before anything is
///   replaced.
pub fn write_meet_config(target: &Path, rendered: &str) -> std::io::Result<MeetConfigOutcome> {
    validate_rendered(rendered)
        .map_err(|reason| std::io::Error::new(std::io::ErrorKind::InvalidData, reason))?;

    let existing = match fs::read_to_string(target) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if existing.as_deref() == Some(rendered) {
        log::info!("LiveKit config {} already up to date", target.display());
        return Ok(MeetConfigOutcome::Unchanged);
    }

    let backup = match existing.as_deref() {
        Some(text) if !text.is_empty() => {
            let backup = backup_path(target);
            fs::write(&backup, text)?;
            set_mode(&backup, 0o600)?;
            Some(backup)
        }
        _ => None,
    };

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, rendered)?;
    set_mode(target, 0o600)?;

    match &backup {
        Some(path) => {
            log::info!(
                "Wrote LiveKit config to {} (previous file backed up to {})",
                target.display(),
                path.display()
            );
            Ok(MeetConfigOutcome::WrittenWithBackup(path.clone()))
        }
        None => {
            log::info!("Wrote LiveKit config to {}", target.display());
            Ok(MeetConfigOutcome::Written)
        }
    }
}

/// Probe inputs used before the key pair is resolved: same paths, empty keys.
fn probe_inputs(defaults: &InfraDefaults) -> MeetConfigInputs {
    MeetConfigInputs::from_defaults(
        defaults,
        MeetKeys {
            app_id: String::new(),
            app_secret: String::new(),
        },
        None,
    )
}

/// Ensure `<stack>/conf/meet/config.yaml`, its key pair and its certificate.
///
/// Called before the component is installed and before every start, so a restart
/// repairs a deleted or stale file. Returns the written path.
pub fn ensure_meet_config(stack_root: &Path) -> Result<PathBuf> {
    let defaults = InfraDefaults::from_stack(stack_root);
    let turn = resolve_turn();
    let probe = probe_inputs(&defaults);

    let (keys, source) = resolve_keys(&probe.secrets_path())?;
    let certificates = ensure_certificate_pair(&probe.certificate_dir(), &probe.meet_host())?;

    let inputs = MeetConfigInputs::from_defaults(&defaults, keys, turn);
    let rendered = render_meet_config(&inputs);
    let target = inputs.config_path();
    let outcome = write_meet_config(&target, &rendered)
        .with_context(|| format!("write {}", target.display()))?;

    log::info!(
        "LiveKit configuration ready at {} ({outcome}; keys from {}; certificate {certificates})",
        target.display(),
        key_source_label(source)
    );
    Ok(target)
}

fn push_file(container: &str, source: &Path, target: &str, mode: &str) -> Result<()> {
    let mode_arg = format!("--mode={mode}");
    let source_arg = source.to_string_lossy().into_owned();
    let args: [&str; 5] = ["file", "push", &mode_arg, &source_arg, target];
    let output = botlib::security::SafeCommand::new("incus")
        .and_then(|command| command.args(&args))
        .and_then(|command| command.execute())
        .map_err(|error| anyhow::anyhow!("incus file push for {container} failed: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow::anyhow!(
            "incus file push to {target} failed: {}",
            stderr.trim()
        ));
    }
    Ok(())
}

/// Push the rendered configuration and certificate pair into a component
/// container.
///
/// A container has no shared filesystem with the host, so the files are rendered
/// (and a missing pair generated) on the host and pushed with the container's
/// `/opt/gbo` paths. The meet component's pre-install commands create the two
/// target directories first.
pub fn push_container_meet_config(container: &str, host_stack_root: &Path) -> Result<()> {
    let turn = resolve_turn();
    let host_defaults = InfraDefaults::from_stack(host_stack_root);
    let host_probe = probe_inputs(&host_defaults);
    let (keys, source) = resolve_keys(&host_probe.secrets_path())?;
    let certificates =
        ensure_certificate_pair(&host_probe.certificate_dir(), &host_probe.meet_host())?;

    // #3245 — tenant facts from the host topology, paths from the container.
    let container_defaults = host_defaults.clone().with_stack_path(CONTAINER_STACK_PATH);
    let inputs = MeetConfigInputs::from_defaults(&container_defaults, keys, turn);
    let rendered = render_meet_config(&inputs);
    validate_rendered(&rendered)
        .map_err(|reason| anyhow::anyhow!("invalid LiveKit configuration: {reason}"))?;

    let staged_dir = std::env::temp_dir().join(format!("gbo-meet-{container}"));
    fs::create_dir_all(&staged_dir).with_context(|| format!("create {}", staged_dir.display()))?;
    let staged_config = staged_dir.join("config.yaml");
    fs::write(&staged_config, &rendered)
        .with_context(|| format!("stage {}", staged_config.display()))?;
    set_mode(&staged_config, 0o600)
        .with_context(|| format!("restrict {}", staged_config.display()))?;

    let result = (|| -> Result<()> {
        let conf = format!("{container}{CONTAINER_STACK_PATH}/conf");
        push_file(
            container,
            &staged_config,
            &format!("{conf}/meet/config.yaml"),
            "0600",
        )?;
        push_file(
            container,
            &host_probe.certificate_path(),
            &format!("{conf}/system/certificates/meet/server.crt"),
            "0644",
        )?;
        push_file(
            container,
            &host_probe.private_key_path(),
            &format!("{conf}/system/certificates/meet/server.key"),
            "0600",
        )?;
        Ok(())
    })();
    if let Err(error) = fs::remove_dir_all(&staged_dir) {
        log::debug!("Could not remove {}: {error}", staged_dir.display());
    }
    result?;
    log::info!(
        "Wrote LiveKit config into {container} (keys from {}; certificate {certificates})",
        key_source_label(source)
    );
    Ok(())
}
