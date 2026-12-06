//! Inputs of the tenant mail defaults (issue #3106).
//!
//! Split from `mail_provision` so the orchestration stays readable: this module
//! owns the tenant-facing facts (mail domain, mail host, DKIM selector,
//! management-API address) and the paths every provisioned object is read from
//! and written to. The domain and the mail host come from [`InfraDefaults`]
//! through `StalwartConfigInputs`, so the mail objects can never drift from the
//! generated `conf/email/config.toml` or the DNS zone.
//!
//! The mail section of the generated topology ([`crate::stack_topology`])
//! supplies the management API address and the DKIM selector (#3245). The
//! environment is read only when a stack has no topology file yet, as the
//! one-time import:
//!
//! | Variable | Meaning | Default |
//! |----------|---------|---------|
//! | `GB_MAIL_ADMIN_URL` | management API base URL | `https://127.0.0.1:8025` |
//! | `GB_MAIL_DKIM_SELECTOR` | DKIM selector | `default` |

use std::path::{Path, PathBuf};

use crate::infra_defaults::InfraDefaults;
use crate::stalwart_config::StalwartConfigInputs;

/// DKIM selector the tenant domain signs with when nothing else is configured.
pub const DEFAULT_DKIM_SELECTOR: &str = "default";

/// Id of the declarative DKIM signature in `conf/email/config.toml`. It is also
/// the id `[auth.dkim] sign` lists, so exactly one signature signs the domain.
pub const DKIM_SIGNATURE_ID: &str = "tenant-default";

/// Local part of the service account every tenant gets.
pub const POSTMASTER_LOCAL_PART: &str = "postmaster";

/// Loopback address of the generated `[server.listener.http]`. The installer
/// runs on the same host as the component, and the listener uses implicit TLS.
pub const DEFAULT_ADMIN_URL: &str = "https://127.0.0.1:8025";

/// Everything the mail provisioning needs. Pure data, so the generated files
/// and the API payloads are unit-testable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailProvisionInputs {
    /// Stack root (`<stack>`); every path is derived from it.
    pub stack_path: PathBuf,
    /// Tenant domain the mail domain is created for (`example.org`).
    pub platform_domain: String,
    /// Mail server host name (`mail.example.org`), the MX target.
    pub mail_host: String,
    /// DKIM selector, the left-most label of `<selector>._domainkey`.
    pub dkim_selector: String,
    /// Base URL of the Stalwart management API.
    pub admin_url: String,
}

impl MailProvisionInputs {
    /// Inputs for one stack root and tenant domain, with the defaults.
    #[must_use]
    pub fn new(stack_path: impl Into<PathBuf>, platform_domain: &str) -> Self {
        let stack_path = stack_path.into();
        let config = StalwartConfigInputs::new(stack_path.clone(), platform_domain);
        Self {
            stack_path,
            platform_domain: config.platform_domain,
            mail_host: config.hostname,
            dkim_selector: DEFAULT_DKIM_SELECTOR.to_string(),
            admin_url: DEFAULT_ADMIN_URL.to_string(),
        }
    }

    /// Inputs derived from the generated topology (#3245): the management API
    /// address and the DKIM selector are the ones the installer wrote. A stack
    /// with no document yet imports `GB_MAIL_ADMIN_URL` /
    /// `GB_MAIL_DKIM_SELECTOR` once.
    #[must_use]
    pub fn from_defaults(defaults: &InfraDefaults) -> Self {
        let config = StalwartConfigInputs::from_defaults(defaults);
        let mut inputs = Self {
            stack_path: defaults.stack_dir().to_path_buf(),
            platform_domain: config.platform_domain,
            mail_host: config.hostname,
            dkim_selector: DEFAULT_DKIM_SELECTOR.to_string(),
            admin_url: DEFAULT_ADMIN_URL.to_string(),
        };
        match crate::stack_topology::StackTopology::load(defaults.stack_dir()) {
            Some(topology) => {
                inputs.admin_url = topology.mail.admin_url.clone();
                inputs.dkim_selector = selector_label(&topology.mail.dkim_selector);
            }
            None => {
                if let Some(value) = env_value("GB_MAIL_ADMIN_URL") {
                    inputs.admin_url = value;
                }
                if let Some(value) = env_value("GB_MAIL_DKIM_SELECTOR") {
                    inputs.dkim_selector = selector_label(&value);
                }
            }
        }
        inputs
    }

    /// Replace the management API address (tests and container installs).
    #[must_use]
    pub fn with_admin_url(mut self, url: &str) -> Self {
        let url = url.trim().trim_end_matches('/');
        if !url.is_empty() {
            self.admin_url = url.to_string();
        }
        self
    }

    /// `<stack>/conf/email` — directory of the generated mail configuration.
    #[must_use]
    pub fn conf_dir(&self) -> PathBuf {
        self.stack_path.join("conf").join("email")
    }

    /// `<stack>/conf/email/dkim` — DKIM key directory.
    #[must_use]
    pub fn dkim_dir(&self) -> PathBuf {
        self.conf_dir().join("dkim")
    }

    /// `<stack>/conf/email/dkim/private.key` — signing key, always `0600`.
    #[must_use]
    pub fn dkim_private_key_path(&self) -> PathBuf {
        self.dkim_dir().join("private.key")
    }

    /// `<stack>/conf/email/dkim/public.txt` — base64 PKCS#1 public key.
    #[must_use]
    pub fn dkim_public_key_path(&self) -> PathBuf {
        self.dkim_dir().join("public.txt")
    }

    /// `<stack>/conf/email/admin.secret` — bootstrap administrator password.
    #[must_use]
    pub fn admin_secret_path(&self) -> PathBuf {
        StalwartConfigInputs::new(self.stack_path.clone(), &self.platform_domain).admin_secret_path()
    }

    /// `<stack>/conf/email/postmaster.secret` — generated service password.
    #[must_use]
    pub fn postmaster_secret_path(&self) -> PathBuf {
        self.conf_dir().join("postmaster.secret")
    }

    /// `<stack>/conf/email/dns-records.json` — records the operator publishes.
    #[must_use]
    pub fn records_path(&self) -> PathBuf {
        self.conf_dir().join("dns-records.json")
    }

    /// `<stack>/conf/email/dns-records.json` for a stack root.
    #[must_use]
    pub fn records_path_for(stack_root: &Path) -> PathBuf {
        stack_root
            .join("conf")
            .join("email")
            .join("dns-records.json")
    }

    /// `postmaster@<domain>` — the service account and the DMARC mailbox.
    #[must_use]
    pub fn postmaster_address(&self) -> String {
        format!("{POSTMASTER_LOCAL_PART}@{}", self.platform_domain)
    }
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Keep only the DNS-label characters of a configured selector, so an operator
/// typo cannot break the generated signature or the record name.
fn selector_label(value: &str) -> String {
    let label: String = value
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
        .collect();
    if label.is_empty() {
        DEFAULT_DKIM_SELECTOR.to_string()
    } else {
        label.to_ascii_lowercase()
    }
}
