//! Key pair, TURN stanza and certificate pair of the generated LiveKit
//! configuration (#3110).
//!
//! The API key pair is the only secret the server needs, and it is read — never
//! invented — whenever the stack can provide it: Vault `secret/gbo/meet` first,
//! then the process environment, then the `secrets.env` file a previous render
//! left in the stack, and only then a freshly generated pair persisted `0600`.
//! No value is ever logged; the log line names the source only.

use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

use super::{
    set_mode, setting, usable_file, CertificateOutcome, KeySource, MeetKeys, MeetTurn,
    GENERATED_MARKER, TURN_TLS_PORT, TURN_UDP_PORT,
};

/// Read `KEY=value` pairs from a generated secrets file.
pub(super) fn read_secrets_file(path: &Path) -> Option<MeetKeys> {
    let text = fs::read_to_string(path).ok()?;
    let mut app_id = String::new();
    let mut app_secret = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split_once('=') {
            Some((name, value)) if name.trim() == "MEET_APP_ID" => {
                app_id = value.trim().to_string();
            }
            Some((name, value)) if name.trim() == "MEET_APP_SECRET" => {
                app_secret = value.trim().to_string();
            }
            _ => {}
        }
    }
    let keys = MeetKeys { app_id, app_secret };
    keys.is_usable().then_some(keys)
}

/// Persist a generated pair so a restart reuses the same LiveKit key.
pub(super) fn write_secrets_file(path: &Path, keys: &MeetKeys) -> Result<()> {
    let body = format!(
        "{GENERATED_MARKER} - LiveKit API key pair (#3110).\n\
         # Created once because neither Vault secret/gbo/meet nor the environment\n\
         # had a key. Vault wins on the next render; delete this file to rotate.\n\
         MEET_APP_ID={}\nMEET_APP_SECRET={}\n",
        keys.app_id.trim(),
        keys.app_secret.trim()
    );
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    fs::write(path, body).with_context(|| format!("write {}", path.display()))?;
    set_mode(path, 0o600).with_context(|| format!("restrict {}", path.display()))?;
    log::info!("Generated the LiveKit API key pair at {}", path.display());
    Ok(())
}

/// Read one field of `secret/gbo/meet` through the cached secret view.
fn vault_field(key: &str) -> Option<String> {
    crate::db_utils::get_secret_value_sync("secret/gbo/meet", key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Resolve the LiveKit API key pair, without ever logging a value.
///
/// Order: Vault `secret/gbo/meet` (the source of truth), the process
/// environment, the stack file from a previous render, and finally a generated
/// pair persisted to `secrets.env` (`0600`).
pub fn resolve_keys(secrets_path: &Path) -> Result<(MeetKeys, KeySource)> {
    let from_vault = MeetKeys {
        app_id: vault_field("app_id").unwrap_or_default(),
        app_secret: vault_field("app_secret").unwrap_or_default(),
    };
    if from_vault.is_usable() {
        return Ok((from_vault, KeySource::Vault));
    }

    let from_env = MeetKeys {
        app_id: setting("MEET_APP_ID").unwrap_or_default(),
        app_secret: setting("MEET_APP_SECRET").unwrap_or_default(),
    };
    if from_env.is_usable() {
        return Ok((from_env, KeySource::Environment));
    }

    if let Some(keys) = read_secrets_file(secrets_path) {
        return Ok((keys, KeySource::StackFile));
    }

    let generated = MeetKeys {
        app_id: crate::generate_random_string(24),
        app_secret: crate::generate_random_string(48),
    };
    write_secrets_file(secrets_path, &generated)?;
    Ok((generated, KeySource::Generated))
}

/// Host name of a TURN URL (`turn:host:3478`, `turns://host/path`).
pub fn turn_domain(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("turns:")
        .or_else(|| trimmed.strip_prefix("turn:"))
        .unwrap_or(trimmed)
        .trim_start_matches("//");
    let host = rest
        .split('/')
        .next()?
        .split(':')
        .next()?
        .trim()
        .to_string();
    (!host.is_empty()).then_some(host)
}

fn port_setting(name: &str, fallback: u16) -> u16 {
    match std::env::var(name) {
        Ok(value) => match value.trim().parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                log::warn!("LiveKit: {name}='{value}' is not a port; using {fallback}");
                fallback
            }
        },
        Err(_) => fallback,
    }
}

/// The TURN stanza, only when the tenant has both a URL and a shared secret.
///
/// The secret itself is a presence gate: LiveKit's embedded TURN server issues
/// credentials from the `keys` block, and the application signs per-room
/// credentials with the shared secret.
pub fn resolve_turn() -> Option<MeetTurn> {
    let url = vault_field("turn_url").or_else(|| setting("MEET_TURN_URL"))?;
    let has_shared_secret = vault_field("turn_secret")
        .or_else(|| setting("MEET_TURN_SECRET"))
        .is_some();
    if !has_shared_secret {
        log::info!("LiveKit: TURN URL is set but the shared secret is not; no turn stanza");
        return None;
    }
    let domain = match turn_domain(&url) {
        Some(domain) => domain,
        None => {
            log::warn!("LiveKit: TURN URL has no host; the turn stanza is omitted");
            return None;
        }
    };
    Some(MeetTurn {
        domain,
        udp_port: port_setting("MEET_TURN_UDP_PORT", TURN_UDP_PORT),
        tls_port: port_setting("MEET_TURN_TLS_PORT", TURN_TLS_PORT),
        external_tls: url.trim().starts_with("turns:"),
    })
}

/// Make sure the TLS pair referenced by the start command exists.
///
/// An existing pair is never overwritten: `register_secrets` creates it from the
/// internal CA during a fresh install, and an operator may have installed a
/// public certificate. Only a missing or empty pair is regenerated, as a
/// self-signed certificate valid for `localhost`, `127.0.0.1` and the meet host.
pub fn ensure_certificate_pair(certificate_dir: &Path, host: &str) -> Result<CertificateOutcome> {
    let crt = certificate_dir.join("server.crt");
    let key = certificate_dir.join("server.key");
    if usable_file(&crt) && usable_file(&key) {
        log::info!(
            "LiveKit certificate pair already present at {}",
            certificate_dir.display()
        );
        return Ok(CertificateOutcome::Reused);
    }

    let mut names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    let host = host.trim().trim_end_matches('.');
    if !host.is_empty() {
        names.push(host.to_string());
    }
    let certified = rcgen::generate_simple_self_signed(names)
        .with_context(|| format!("generate a self-signed certificate for {host}"))?;

    fs::create_dir_all(certificate_dir)
        .with_context(|| format!("create {}", certificate_dir.display()))?;
    fs::write(&crt, certified.cert.pem()).with_context(|| format!("write {}", crt.display()))?;
    set_mode(&crt, 0o644).with_context(|| format!("restrict {}", crt.display()))?;
    fs::write(&key, certified.signing_key.serialize_pem())
        .with_context(|| format!("write {}", key.display()))?;
    set_mode(&key, 0o600).with_context(|| format!("restrict {}", key.display()))?;
    log::info!(
        "Generated a self-signed LiveKit certificate for {host} at {}",
        certificate_dir.display()
    );
    Ok(CertificateOutcome::Generated)
}
