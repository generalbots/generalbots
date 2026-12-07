//! `mail_provision` — the tenant mail defaults a fresh install must create
//! (epic #3114, issue #3106).
//!
//! The generated `conf/email/config.toml` makes the mail server start, but a
//! mail server with no domain, no signing key and no service account is not a
//! mail server: nothing can be sent, nothing can be authenticated. On the
//! reference host those objects were created once by hand and never reproduced.
//!
//! This module reproduces them, idempotently, from the tenant defaults:
//!
//! | Object | Where it lives | Created by | Re-run |
//! |--------|----------------|------------|--------|
//! | DKIM key pair | `conf/email/dkim/private.key` (`0600`) + `public.txt` | [`ensure_dkim_key`] | reused |
//! | Signing config | `[signature."tenant-default"]` in `config.toml` | `stalwart_config` | identical bytes |
//! | Mail domain | Stalwart store (`POST /api/principal`) | [`StalwartAdmin::ensure_domain`] | `fieldAlreadyExists` -> success |
//! | Service account | Stalwart store (`POST /api/principal`) | [`StalwartAdmin::ensure_account`] | `fieldAlreadyExists` -> success |
//! | Service password | `conf/email/postmaster.secret` (`0600`) | [`ensure_postmaster_secret`] | reused |
//! | DNS records | `conf/email/dns-records.json` (`0644`) + tenant zone | [`build_records`] | identical bytes |
//! | Vault mirror | `secret/gbo/email` | [`mirror_mail_secrets`] | `kv patch` |
//!
//! Two entry points, because the objects live in two different places:
//!
//! * [`prepare_mail_defaults`] — local material only (key, password, records).
//!   It runs before the mail binary exists, so an install can render everything.
//! * [`provision_mail_defaults`] — the above plus the API objects, which need a
//!   running server. Called from the start hook once the health probe answered.
//!
//! The DNS records are public data: they are logged as an explicit "add these
//! records" block and appended to the tenant zone by [`crate::dns_config`], so
//! the operator never has to derive them from the key by hand.

use anyhow::{bail, Context, Result};
use log::{info, warn};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[path = "mail_provision_inputs.rs"]
mod inputs;
pub use inputs::*;

#[path = "mail_provision_dkim.rs"]
mod dkim;
pub use dkim::{
    apply_vault_material, ensure_dkim_key, import_dkim_key_from_vault, read_dkim_key,
    DkimKeyMaterial, VAULT_DKIM_PRIVATE_KEY_FIELD, VAULT_DKIM_PUBLIC_KEY_FIELD,
};

#[path = "mail_provision_api.rs"]
mod api;
pub use api::{classify, percent_encode, ProvisionStatus, StalwartAdmin, READY_TIMEOUT};

#[path = "mail_provision_records.rs"]
mod records;
pub use records::{
    build_records, log_records, quoted_txt, read_records, write_records, zone_lines,
    MailDnsRecord, MailDnsRecords, RecordOutcome, TXT_CHUNK,
};

use crate::infra_defaults::{InfraDefaults, ServiceRole};
use crate::stalwart_config::StalwartDkim;

/// Vault path the tenant mail secrets are mirrored to.
pub const VAULT_MAIL_PATH: &str = "secret/gbo/email";

/// The same path as the secret reader names it: below the mount, no `secret/`.
///
/// `botcoresecrets::read_path_blocking` supplies the mount itself, so passing
/// `secret/gbo/email` would look for `secret/secret/gbo/email`. Both constants
/// exist so the writer (the `vault` CLI, which needs the full path) and the
/// reader (the API, which does not) cannot drift; a test asserts the relation.
pub const VAULT_MAIL_MOUNT_PATH: &str = "gbo/email";

/// Length of the generated service password.
pub const POSTMASTER_PASSWORD_LENGTH: usize = 32;

/// Where the DKIM material and the records were mirrored to.
///
/// Not `Copy`: [`VaultMirror::Skipped`] owns the reason string, and the enum
/// compiled only while every variant was field-less. Callers clone when they
/// need a second value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultMirror {
    /// The secrets were patched into `secret/gbo/email`.
    Written,
    /// The secrets were not mirrored; the `0600` files are the authoritative
    /// copy and this is the reason.
    Skipped(String),
}

impl std::fmt::Display for VaultMirror {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Written => f.write_str("mirrored to Vault"),
            Self::Skipped(reason) => write!(f, "kept in the stack ({reason})"),
        }
    }
}

/// Local material of the mail defaults, ready before the service starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedMail {
    /// Base64 PKCS#1 public key, also present in the DNS records.
    pub dkim_public_key: String,
    /// Outcome of the records file.
    pub records: RecordOutcome,
    /// Where the record list was written.
    pub records_path: PathBuf,
    /// Vault mirror outcome.
    pub vault: VaultMirror,
}

impl std::fmt::Display for PreparedMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DKIM public key ready, DNS records {} ({}), secrets {}",
            self.records,
            self.records_path.display(),
            self.vault
        )
    }
}

/// Everything one provisioning run did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailProvisionOutcome {
    /// Local material.
    pub prepared: PreparedMail,
    /// Outcome of the domain object.
    pub domain: ProvisionStatus,
    /// Outcome of the service account.
    pub postmaster: ProvisionStatus,
}

impl std::fmt::Display for MailProvisionOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "mail defaults ready: domain {}, account {}, {}",
            self.domain, self.postmaster, self.prepared
        )
    }
}

/// The declarative DKIM signature the configuration renderer emits.
///
/// `Ok(None)` means the key could not be created or read (no `openssl`, a
/// damaged file). The reason is logged: the mail service still starts and signs
/// nothing, which is visible in the log, while provisioning reports the failure
/// as an error.
pub fn dkim_signature(defaults: &InfraDefaults) -> Option<StalwartDkim> {
    let inputs = MailProvisionInputs::from_defaults(defaults);
    match ensure_dkim_key(&inputs) {
        Ok(material) => Some(StalwartDkim {
            id: DKIM_SIGNATURE_ID.to_string(),
            domain: inputs.platform_domain.clone(),
            selector: inputs.dkim_selector.clone(),
            private_key: material.private_pem,
        }),
        Err(error) => {
            warn!(
                "Cannot prepare the DKIM signing key for {}: {error:#}",
                inputs.platform_domain
            );
            None
        }
    }
}

/// Create the local mail material: DKIM key pair, service password, DNS records
/// and the Vault mirror. No network call to the mail server, so this runs
/// before the mail binary is installed and before it is spawned.
pub fn prepare_mail_defaults(stack_root: &Path) -> Result<PreparedMail> {
    prepare_mail_defaults_with(stack_root, mirror_mail_secrets_reporting)
}

/// Mirror the secrets, and turn a mirror failure into a reported skip: the key
/// and the password exist at `0600` under the stack, and the configuration is
/// rendered from those files, so a Vault copy that could not be written must not
/// stop the mail service from starting. The error is logged with its reason.
fn mirror_mail_secrets_reporting(
    inputs: &MailProvisionInputs,
    key: &DkimKeyMaterial,
    password: &str,
) -> Result<VaultMirror> {
    match mirror_mail_secrets(inputs, key, password) {
        Ok(VaultMirror::Written) => Ok(VaultMirror::Written),
        Ok(VaultMirror::Skipped(reason)) => {
            info!("Vault mirror skipped: {reason}");
            Ok(VaultMirror::Skipped(reason))
        }
        Err(error) => {
            log::error!(
                "Cannot mirror the tenant mail secrets to Vault {VAULT_MAIL_PATH}; the 0600 files \
                 under conf/email remain authoritative: {error:#}"
            );
            Ok(VaultMirror::Skipped(format!("Vault mirror failed: {error:#}")))
        }
    }
}

/// [`prepare_mail_defaults`] with an injectable Vault mirror, so a test can
/// exercise a failing mirror without a Vault instance.
fn prepare_mail_defaults_with<F>(stack_root: &Path, mirror: F) -> Result<PreparedMail>
where
    F: FnOnce(&MailProvisionInputs, &DkimKeyMaterial, &str) -> Result<VaultMirror>,
{
    let defaults = InfraDefaults::from_stack(stack_root);
    let inputs = MailProvisionInputs::from_defaults(&defaults);

    let key = ensure_dkim_key(&inputs).context("prepare the tenant DKIM key pair")?;
    let password = ensure_postmaster_secret(&inputs)?;
    let vault = mirror(&inputs, &key, &password)?;

    let records_model = build_records(&inputs, &key.public_key, &mail_host_address(&defaults));
    let records = write_records(&inputs.records_path(), &records_model)
        .context("write the tenant mail DNS records")?;
    log_records(&records_model, &inputs.records_path());

    Ok(PreparedMail {
        dkim_public_key: key.public_key,
        records,
        records_path: inputs.records_path(),
        vault,
    })
}

/// Provision everything: local material, then the domain and the service
/// account through the management API, then the refreshed tenant zone.
///
/// Fails with a reason when the API is unreachable or refuses the objects; the
/// caller decides whether that aborts the start.
pub fn provision_mail_defaults(stack_root: &Path) -> Result<MailProvisionOutcome> {
    let defaults = InfraDefaults::from_stack(stack_root);
    let inputs = MailProvisionInputs::from_defaults(&defaults);
    let prepared = prepare_mail_defaults(stack_root)?;

    let admin = StalwartAdmin::from_inputs(&inputs)?;
    admin.wait_until_ready(READY_TIMEOUT)?;

    let postmaster = inputs.postmaster_address();
    let domain = admin.ensure_domain(
        &inputs.platform_domain,
        "General Bots tenant mail domain",
    )?;
    let password = ensure_postmaster_secret(&inputs)?;
    let account = admin.ensure_account(&postmaster, &password, "General Bots mail service account")?;

    refresh_dns_zone(&defaults);

    Ok(MailProvisionOutcome {
        prepared,
        domain,
        postmaster: account,
    })
}

/// Start-hook wrapper: provision, and report a failure without aborting the
/// start. The next start retries, and the reason is visible in the log.
pub fn provision_when_running(stack_root: &Path) {
    match provision_mail_defaults(stack_root) {
        Ok(outcome) => info!("{outcome}"),
        Err(error) => log::error!(
            "The tenant mail defaults could not be provisioned (the next start retries): {error:#}"
        ),
    }
}

/// Read `conf/email/postmaster.secret`, generating the password once when the
/// file is absent. Only the path is logged, never the value.
pub fn ensure_postmaster_secret(inputs: &MailProvisionInputs) -> Result<String> {
    let path = inputs.postmaster_secret_path();
    match fs::read_to_string(&path) {
        Ok(text) => match first_value(&text) {
            Some(secret) => Ok(secret),
            None => bail!(
                "the mail service password file {} is empty",
                path.display()
            ),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let secret = crate::generate_random_string(POSTMASTER_PASSWORD_LENGTH);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            let body = format!(
                "# Generated by General Bots - Stalwart service account password (#3106).\n\
                 # Created once; delete this file and the account to rotate it.\n\
                 {secret}\n"
            );
            fs::write(&path, body).with_context(|| format!("write {}", path.display()))?;
            set_mode(&path, 0o600).with_context(|| format!("restrict {}", path.display()))?;
            info!("Generated the mail service password at {}", path.display());
            Ok(secret)
        }
        Err(error) => Err(error).with_context(|| format!("read {}", path.display())),
    }
}

/// Mirror the generated mail material into Vault `secret/gbo/email`.
///
/// The `0600` files under the stack remain the source the configuration is
/// rendered from; Vault keeps the copy the rest of the platform reads. A stack
/// without a reachable Vault is not an error: the reason is returned and logged.
pub fn mirror_mail_secrets(
    inputs: &MailProvisionInputs,
    key: &DkimKeyMaterial,
    postmaster_password: &str,
) -> Result<VaultMirror> {
    let token = match botcoresecrets::token_source::vault_token() {
        Some(token) => token,
        None => {
            return Ok(VaultMirror::Skipped(
                "no Vault token in the environment".to_string(),
            ))
        }
    };
    let address = botcoresecrets::vault_addr::vault_addr_from_env();
    if address.trim().is_empty() {
        return Ok(VaultMirror::Skipped(
            "no Vault address configured".to_string(),
        ));
    }
    let binary = vault_binary(&inputs.stack_path);
    let ca_cert = inputs
        .stack_path
        .join("conf")
        .join("system")
        .join("certificates")
        .join("ca")
        .join("ca.crt");
    let postmaster = inputs.postmaster_address();
    let fields = [
        ("dkim-selector", inputs.dkim_selector.as_str()),
        ("dkim-public-key", key.public_key.as_str()),
        ("dkim-private-key", key.private_pem.as_str()),
        ("postmaster-address", postmaster.as_str()),
        ("postmaster-password", postmaster_password),
    ];
    run_vault_patch(&binary, &address, &token, &ca_cert, VAULT_MAIL_PATH, &fields)?;
    info!("Mirrored the tenant mail secrets to Vault {VAULT_MAIL_PATH}");
    Ok(VaultMirror::Written)
}

/// `vault kv patch <path> k=v ...` — a patch, so the `smtp_*` fields the
/// installer seeded in the same path are kept.
pub fn run_vault_patch(
    binary: &Path,
    address: &str,
    token: &str,
    ca_cert: &Path,
    path: &str,
    fields: &[(&str, &str)],
) -> Result<()> {
    let binary_name = binary.to_string_lossy().into_owned();
    let mut args: Vec<String> = vec!["kv".to_string(), "patch".to_string()];
    if ca_cert.is_file() {
        args.push("-ca-cert".to_string());
        args.push(ca_cert.to_string_lossy().into_owned());
    } else {
        args.push("-tls-skip-verify".to_string());
    }
    args.push(path.to_string());
    for (name, value) in fields {
        args.push(format!("{name}={value}"));
    }

    let output = botlib::security::SafeCommand::new(&binary_name)
        .and_then(|command| command.env("VAULT_ADDR", address)?.env("VAULT_TOKEN", token))
        .and_then(|command| {
            let mut command = command;
            for arg in &args {
                command = command.trusted_arg(arg)?;
            }
            Ok(command)
        })
        .and_then(|command| command.execute())
        .map_err(|error| anyhow::anyhow!("cannot run {binary_name} kv patch: {error}"))?;
    if !output.status.success() {
        bail!(
            "the secrets engine refused kv patch {path}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Re-render the tenant zone so the mail records appear in it. A failure is
/// reported and does not fail the mail provisioning: the records file is the
/// copy the operator publishes.
fn refresh_dns_zone(defaults: &InfraDefaults) {
    if !defaults.dns_dir().is_dir() {
        return;
    }
    match crate::dns_config::write_defaults(defaults) {
        Ok(outcome) => info!("DNS: tenant zone refreshed with the mail records ({outcome})"),
        Err(error) => warn!("DNS: cannot refresh the tenant zone with the mail records: {error}"),
    }
}

/// The address the mail host resolves to. Every service role shares the
/// platform address unless the operator overrides it, and a mail host that does
/// not resolve cannot receive mail, so the record is always emitted.
fn mail_host_address(defaults: &InfraDefaults) -> String {
    defaults
        .host(ServiceRole::System)
        .or_else(|| defaults.hosts.first())
        .map(|host| host.address.trim().to_string())
        .filter(|address| !address.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

/// The secrets CLI of this stack: `bin/vault/bao` on a fresh install, the
/// former `bin/vault/vault` while its storage is not migrated yet, or the name
/// from `PATH` when the bundle is absent.
fn vault_binary(stack_root: &Path) -> PathBuf {
    let bundled = crate::secrets_engine::cli_path(stack_root);
    if bundled.is_file() {
        bundled
    } else {
        PathBuf::from(crate::secrets_engine::active_engine(stack_root).binary_name())
    }
}

fn first_value(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "mail_provision_tests.rs"]
mod tests;
