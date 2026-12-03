//! DNS records of the tenant mail domain (issue #3106).
//!
//! A mail server is useless until the domain's MX, SPF, DKIM and DMARC records
//! exist. The installer cannot publish them (the tenant's public DNS belongs to
//! the operator), so it renders them once, as structured JSON next to the mail
//! configuration, logs a "add these records" block and lets the DNS generator
//! reuse the same values in the tenant zone.
//!
//! Only public data lives here: the DKIM public key, the mail host name and the
//! service address. The private key never reaches this file.

use anyhow::{Context, Result};
use log::info;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::MailProvisionInputs;

/// Longest character string a TXT record may carry (RFC 1035, section 3.3).
pub const TXT_CHUNK: usize = 255;

/// One DNS record the operator has to publish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailDnsRecord {
    /// Record type: `MX`, `A` or `TXT`.
    #[serde(rename = "type")]
    pub record_type: String,
    /// Fully qualified owner name (`example.org.`).
    pub name: String,
    /// Record value exactly as it must be published.
    pub value: String,
}

/// Every record the tenant mail domain needs, with the facts the UI shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailDnsRecords {
    /// Tenant mail domain (`example.org`).
    pub domain: String,
    /// Mail server host name, the MX target (`mail.example.org`).
    pub mail_host: String,
    /// DKIM selector (`default`).
    pub dkim_selector: String,
    /// Service account (`postmaster@example.org`).
    pub postmaster: String,
    /// Operator instruction, so the file explains itself.
    pub note: String,
    /// The records, MX first.
    pub records: Vec<MailDnsRecord>,
}

/// Outcome of writing the records file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOutcome {
    /// The file already held exactly these bytes.
    Unchanged,
    /// The file was written.
    Written,
}

impl std::fmt::Display for RecordOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unchanged => f.write_str("unchanged"),
            Self::Written => f.write_str("written"),
        }
    }
}

/// Build the records for one domain and public key.
///
/// `mail_address` is the address the mail host resolves to (the platform
/// address on a single-host install); `public_key` is the base64 PKCS#1 key of
/// the tenant DKIM pair.
#[must_use]
pub fn build_records(
    inputs: &MailProvisionInputs,
    public_key: &str,
    mail_address: &str,
) -> MailDnsRecords {
    let domain = &inputs.platform_domain;
    let postmaster = inputs.postmaster_address();
    let records = vec![
        MailDnsRecord {
            record_type: "MX".to_string(),
            name: format!("{domain}."),
            value: format!("10 {}.", inputs.mail_host),
        },
        MailDnsRecord {
            record_type: "A".to_string(),
            name: format!("{}.", inputs.mail_host),
            value: mail_address.trim().to_string(),
        },
        MailDnsRecord {
            record_type: "TXT".to_string(),
            name: format!("{domain}."),
            value: format!("v=spf1 mx ra={postmaster} -all"),
        },
        MailDnsRecord {
            record_type: "TXT".to_string(),
            name: format!("{}._domainkey.{domain}.", inputs.dkim_selector),
            value: format!("v=DKIM1; k=rsa; p={}", public_key.trim()),
        },
        MailDnsRecord {
            record_type: "TXT".to_string(),
            name: format!("_dmarc.{domain}."),
            value: format!("v=DMARC1; p=quarantine; rua=mailto:{postmaster}"),
        },
    ];
    MailDnsRecords {
        domain: domain.clone(),
        mail_host: inputs.mail_host.clone(),
        dkim_selector: inputs.dkim_selector.clone(),
        postmaster,
        note: "Add these records at the DNS provider of the tenant domain.".to_string(),
        records,
    }
}

/// Write the records file when its bytes change; identical input is a no-op,
/// so provisioning twice does not rewrite the file.
pub fn write_records(path: &Path, records: &MailDnsRecords) -> Result<RecordOutcome> {
    let body = serde_json::to_string_pretty(records)
        .context("serialize the tenant mail DNS records")?
        + "\n";

    match fs::read_to_string(path) {
        Ok(existing) if existing == body => return Ok(RecordOutcome::Unchanged),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("read {}", path.display()));
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("create {}", parent.display()))?;
    }
    fs::write(path, body).with_context(|| format!("write {}", path.display()))?;
    set_mode(path, 0o644).with_context(|| format!("chmod 644 {}", path.display()))?;
    Ok(RecordOutcome::Written)
}

/// Read the records a previous run wrote, or `None` when the mail defaults have
/// not been provisioned on this stack yet.
#[must_use]
pub fn read_records(stack_root: &Path) -> Option<MailDnsRecords> {
    let path = MailProvisionInputs::records_path_for(stack_root);
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Log the "add these records" block an operator has to act on. Public values
/// only: the DKIM public key, the hosts and the service address.
pub fn log_records(records: &MailDnsRecords, path: &Path) {
    info!(
        "Mail DNS records for {} that the operator must publish:",
        records.domain
    );
    for record in &records.records {
        info!(
            "  {:<3} {:<40} {}",
            record.record_type, record.name, record.value
        );
    }
    info!("Full list written to {}", path.display());
}

/// Zone lines for the records, with the owner names relative to the zone
/// origin and TXT values split into the quoted chunks a zone file expects.
#[must_use]
pub fn zone_lines(records: &MailDnsRecords, origin: &str) -> Vec<String> {
    records
        .records
        .iter()
        .filter_map(|record| {
            let owner = zone_owner(&record.name, origin);
            match record.record_type.as_str() {
                "MX" | "A" => Some(format!("{owner}\tIN\t{}\t{}", record.record_type, record.value)),
                "TXT" => Some(format!("{owner}\tIN\tTXT\t{}", quoted_txt(&record.value))),
                _ => None,
            }
        })
        .collect()
}

/// `mail.example.org.` inside `example.org` becomes `mail`; the apex is `@`.
fn zone_owner(name: &str, origin: &str) -> String {
    let name = name.trim().trim_end_matches('.');
    let origin = origin.trim().trim_end_matches('.');
    if name == origin {
        return "@".to_string();
    }
    match name.strip_suffix(&format!(".{origin}")) {
        Some(label) if !label.is_empty() => label.to_string(),
        _ => format!("{name}."),
    }
}

/// Split a TXT value into quoted chunks of at most 255 characters, the way
/// every zone file has to express a long record.
#[must_use]
pub fn quoted_txt(value: &str) -> String {
    if value.is_empty() {
        return "\"\"".to_string();
    }
    let chars: Vec<char> = value.chars().collect();
    let mut chunks: Vec<String> = Vec::new();
    for chunk in chars.chunks(TXT_CHUNK) {
        let text: String = chunk.iter().collect();
        chunks.push(format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")));
    }
    chunks.join(" ")
}

/// Path the records are written to for a stack root.
#[must_use]
pub fn records_path(stack_root: &Path) -> PathBuf {
    MailProvisionInputs::records_path_for(stack_root)
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    {
        // No POSIX mode bits on Windows; the file inherits the directory ACL.
        let _ = (path, mode);
    }
    Ok(())
}
