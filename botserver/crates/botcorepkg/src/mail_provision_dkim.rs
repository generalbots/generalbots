//! DKIM signing material of the tenant mail domain (issue #3106).
//!
//! The key pair belongs to General Bots, not to a customer: it signs
//! `postmaster@<domain>` and every message the platform sends, and it must be
//! created once and then reused for the lifetime of the tenant. Generating it
//! here — instead of asking the mail server to generate it — is what lets the
//! private key live outside the mail store (Vault and a `0600` file) and the
//! public half reach the DNS records.
//!
//! The pair is RSA-2048, the algorithm every receiving domain verifies. It is
//! generated with `openssl`, the same tool `register_secrets` already uses to
//! create the mail certificate, so no new dependency is added.
//!
//! Nothing here ever logs key material: the messages name the path, the
//! outcome and the reason of a failure, never a value.

use anyhow::{bail, Context, Result};
use botlib::security::SafeCommand;
use log::info;
use std::fs;
use std::io;
use std::path::Path;

use super::MailProvisionInputs;

/// Private key size in bits. 2048 is the smallest size DKIM verifiers accept.
pub const RSA_BITS: u32 = 2048;

/// Leading text of every PEM private key this module accepts.
const PEM_BEGIN: &str = "-----BEGIN";

/// The signing material of the tenant domain.
#[derive(Clone, PartialEq, Eq)]
pub struct DkimKeyMaterial {
    /// PEM body of the private key. Never logged, never serialized.
    pub private_pem: String,
    /// Base64 PKCS#1 public key, the `p=` value of the DNS TXT record.
    pub public_key: String,
}

impl std::fmt::Debug for DkimKeyMaterial {
    /// The private key is redacted so a stray `debug!("{material:?}")` cannot
    /// leak it into the log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DkimKeyMaterial")
            .field("private_pem", &"<redacted>")
            .field("public_key", &self.public_key)
            .finish()
    }
}

/// Ensure the tenant key pair exists, generating it on first use.
///
/// * both files present and valid -> nothing is written (a second run is a
///   no-op, the caller can compare the returned material);
/// * key present, public half missing -> the public half is derived again;
/// * neither present -> a new pair is generated (`0600` / `0644`).
pub fn ensure_dkim_key(inputs: &MailProvisionInputs) -> Result<DkimKeyMaterial> {
    let private_path = inputs.dkim_private_key_path();
    let public_path = inputs.dkim_public_key_path();

    if let Some(material) = read_dkim_key(inputs) {
        // An older install may have created the key with a wider mode.
        restrict(&private_path)?;
        return Ok(material);
    }

    if !private_path.is_file() {
        generate_private_key(&private_path)?;
    }
    let private_pem = fs::read_to_string(&private_path)
        .with_context(|| format!("read the DKIM private key {}", private_path.display()))?;
    validate_private_pem(&private_pem)?;
    restrict(&private_path)?;

    let public_key = derive_public_key(&private_path)?;
    write_public_key(&public_path, &public_key)?;
    Ok(DkimKeyMaterial { private_pem, public_key })
}

/// Read an existing pair, or `None` when either half is missing or unusable.
#[must_use]
pub fn read_dkim_key(inputs: &MailProvisionInputs) -> Option<DkimKeyMaterial> {
    let private_pem = fs::read_to_string(inputs.dkim_private_key_path()).ok()?;
    validate_private_pem(&private_pem).ok()?;
    let text = fs::read_to_string(inputs.dkim_public_key_path()).ok()?;
    // `public.txt` carries a two-line header, so the value is its first
    // non-comment line, exactly like the generated secret files.
    let public_key = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?
        .to_string();
    if public_key.is_empty() || public_key.contains("PRIVATE") {
        return None;
    }
    Some(DkimKeyMaterial { private_pem, public_key })
}

/// A PEM private key is usable when it has a begin/end pair and a body. The
/// mail server re-parses it; this only rejects a truncated or empty file before
/// it is handed to the configuration.
pub fn validate_private_pem(pem: &str) -> Result<()> {
    let trimmed = pem.trim();
    if !trimmed.starts_with(PEM_BEGIN) || !trimmed.contains("PRIVATE KEY-----") {
        bail!("the DKIM private key is not a PEM private key");
    }
    if base64_body(trimmed).is_empty() {
        bail!("the DKIM private key has an empty body");
    }
    Ok(())
}

/// The base64 body of a PEM document, with the armour lines removed.
#[must_use]
pub fn base64_body(pem: &str) -> String {
    pem.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(PEM_BEGIN) && !line.ends_with("-----"))
        .collect::<String>()
}

/// Generate the private key into a `0600` file. The target file is created by
/// this process first so `openssl` truncates a file whose mode is already
/// restrictive, and the completed key is renamed into place.
fn generate_private_key(path: &Path) -> Result<()> {
    let parent = path
        .parent()
        .with_context(|| format!("{} has no parent directory", path.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("create the DKIM key directory {}", parent.display()))?;

    let temp = path.with_extension("tmp");
    remove_if_present(&temp)?;
    fs::write(&temp, b"").with_context(|| format!("create {}", temp.display()))?;
    restrict(&temp)?;

    let temp_arg = temp.to_string_lossy().into_owned();
    let output = SafeCommand::new("openssl")
        .and_then(|command| command.args(&["genrsa", "-out", temp_arg.as_str(), "2048"]))
        .and_then(|command| command.execute())
        .map_err(|error| {
            anyhow::anyhow!(
                "cannot run openssl to generate the DKIM key (install openssl): {error}"
            )
        });
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            remove_if_present(&temp)?;
            return Err(error);
        }
    };
    if !output.status.success() {
        remove_if_present(&temp)?;
        bail!(
            "openssl genrsa failed while generating the DKIM key: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    restrict(&temp)?;
    fs::rename(&temp, path)
        .with_context(|| format!("move {} to {}", temp.display(), path.display()))?;
    restrict(path)?;
    info!(
        "Generated the tenant DKIM key pair ({RSA_BITS} bits) at {}",
        path.display()
    );
    Ok(())
}

/// The base64 PKCS#1 public key, derived from the private key file.
fn derive_public_key(private_path: &Path) -> Result<String> {
    let private_arg = private_path.to_string_lossy().into_owned();
    let output = SafeCommand::new("openssl")
        .and_then(|command| command.args(&["rsa", "-in", private_arg.as_str(), "-RSAPublicKey_out"]))
        .and_then(|command| command.execute())
        .map_err(|error| anyhow::anyhow!("cannot run openssl to read the DKIM public key: {error}"))?;
    if !output.status.success() {
        bail!(
            "openssl could not derive the DKIM public key: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let public_key = base64_body(&String::from_utf8_lossy(&output.stdout));
    if public_key.is_empty() {
        bail!("openssl returned an empty DKIM public key");
    }
    Ok(public_key)
}

/// Persist the public half next to the key so a later run does not need
/// `openssl` again. The public key is published in DNS and is not a secret.
fn write_public_key(path: &Path, public_key: &str) -> Result<()> {
    let body = format!(
        "# Generated by General Bots - DKIM public key for the tenant mail domain (#3106).\n\
         # Not a secret: it is the p= value of the DKIM TXT record.\n\
         {public_key}\n"
    );
    fs::write(path, body).with_context(|| format!("write {}", path.display()))?;
    info!("Wrote the DKIM public key to {}", path.display());
    Ok(())
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("remove {}", path.display())),
    }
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

/// The private key is readable by its owner only. Applied after every write so
/// a key created by an older release is tightened on the next run.
fn restrict(path: &Path) -> Result<()> {
    set_mode(path, 0o600).with_context(|| format!("restrict {}", path.display()))
}
