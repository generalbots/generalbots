//! Inputs of the default Stalwart configuration (issue #3105).
//!
//! Split from `stalwart_config` so the renderer stays a small, readable module:
//! this file owns the tenant-facing facts (host name, bind address, ports,
//! paths, optional TLS material) and the environment overrides, while the
//! parent module owns rendering, validation and the file write.

use std::path::{Path, PathBuf};

use crate::infra_defaults::InfraDefaults;

/// Left-most label of the default mail host inside the tenant domain.
pub const DEFAULT_MAIL_LABEL: &str = "mail";

/// Bind address of a container install (ports are published by the contract).
pub const DEFAULT_BIND_ADDRESS: &str = "0.0.0.0";

/// SMTP delivery port.
pub const SMTP_PORT: u16 = 25;
/// SMTP submission port (implicit TLS).
pub const SUBMISSIONS_PORT: u16 = 465;
/// IMAPS port (implicit TLS).
pub const IMAPS_PORT: u16 = 993;
/// HTTP/JMAP/admin port; the health probe talks to this listener.
pub const HTTP_PORT: u16 = 8025;

/// Account the generated configuration grants administrative access to.
pub const ADMIN_USER: &str = "admin";

/// One TCP listener the generated file declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailListener {
    /// Table suffix (`[server.listener.<id>]`) and listener id.
    pub id: &'static str,
    /// Port from `ComponentConfig::ports` for `email`.
    pub port: u16,
    /// Stalwart protocol name.
    pub protocol: &'static str,
    /// `true` when the listener wraps the socket in TLS from the first byte.
    pub implicit_tls: bool,
}

/// Every listener the default configuration declares. The ports are the same
/// ones `register_email` publishes, so no port is open without a listener and
/// no listener is declared without a published port.
///
/// There is no plaintext IMAP listener (#3163, acceptance criterion 8): the
/// pinned 0.15 declarative listener exposes only `tls.implicit`, so nothing in
/// the generated file can make a non-TLS IMAP socket refuse `AUTH` before
/// `STARTTLS`. The only enforcement available is not listening, so the mailbox
/// is served on `imaps/993` and 143 is not opened at all. Account provisioning
/// already writes 993 (`botcoredirectory/src/provisioning.rs:178`), so no
/// shipped client is left without a port.
pub const LISTENERS: [MailListener; 4] = [
    MailListener { id: "smtp", port: SMTP_PORT, protocol: "smtp", implicit_tls: false },
    MailListener {
        id: "submissions",
        port: SUBMISSIONS_PORT,
        protocol: "smtp",
        implicit_tls: true,
    },
    MailListener { id: "imaps", port: IMAPS_PORT, protocol: "imap", implicit_tls: true },
    MailListener { id: "http", port: HTTP_PORT, protocol: "http", implicit_tls: true },
];

/// Certificate paths a rendered configuration may point at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailTls {
    pub certificate: PathBuf,
    pub private_key: PathBuf,
}

/// The declarative DKIM signature the tenant domain signs with (#3106).
///
/// The key pair belongs to General Bots: it is generated once by
/// `mail_provision`, kept in `conf/email/dkim/private.key` (0600) and mirrored
/// to Vault, and this struct carries it into `[signature."<id>"]` so the server
/// signs with our key instead of one it generates and hides.
#[derive(Clone, PartialEq, Eq)]
pub struct StalwartDkim {
    /// Signature id, also the one `[auth.dkim] sign` lists.
    pub id: String,
    /// Domain the signature is valid for.
    pub domain: String,
    /// Left-most label of `<selector>._domainkey.<domain>`.
    pub selector: String,
    /// PEM private key. Never logged, never serialized outside this file.
    pub private_key: String,
}

impl std::fmt::Debug for StalwartDkim {
    /// The private key is redacted so the public `Debug` of the inputs cannot
    /// put it in a log line.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StalwartDkim")
            .field("id", &self.id)
            .field("domain", &self.domain)
            .field("selector", &self.selector)
            .field("private_key", &"<redacted>")
            .finish()
    }
}

/// Everything the renderer needs. Pure data, so the output is unit-testable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StalwartConfigInputs {
    /// Stack root (`<stack>`); every path is derived from it.
    pub stack_path: PathBuf,
    /// Tenant domain, emitted only in the header comment.
    pub platform_domain: String,
    /// Mail server host name (`[server] hostname`).
    pub hostname: String,
    /// Address every listener binds.
    pub bind_address: String,
    /// Certificates the server should present, when they exist.
    pub tls: Option<MailTls>,
    /// Password of the bootstrap administrator, when one has been generated.
    pub admin_secret: Option<String>,
    /// DKIM signing key of the tenant domain, when one has been generated.
    pub dkim: Option<StalwartDkim>,
}

impl StalwartConfigInputs {
    /// Inputs for one stack root and tenant domain, without TLS or admin.
    #[must_use]
    pub fn new(stack_path: impl Into<PathBuf>, platform_domain: &str) -> Self {
        let stack_path = stack_path.into();
        let platform_domain = normalise_domain(platform_domain);
        let hostname = if platform_domain.is_empty() {
            "localhost".to_string()
        } else {
            format!("{DEFAULT_MAIL_LABEL}.{platform_domain}")
        };
        Self {
            stack_path,
            platform_domain,
            hostname,
            bind_address: DEFAULT_BIND_ADDRESS.to_string(),
            tls: None,
            admin_secret: None,
            dkim: None,
        }
    }

    /// Inputs derived from the generated topology (#3245): the mail host name
    /// and the listener address are the ones the installer wrote. A stack with
    /// no document yet imports `GB_MAIL_DOMAIN` / `GB_MAIL_BIND` once.
    #[must_use]
    pub fn from_defaults(defaults: &InfraDefaults) -> Self {
        let mut inputs = Self::new(defaults.stack_dir().to_path_buf(), &defaults.platform_domain);
        match crate::stack_topology::StackTopology::load(defaults.stack_dir()) {
            Some(topology) => {
                inputs.hostname = normalise_hostname(&topology.mail.hostname);
                inputs.bind_address = topology.mail.bind.clone();
            }
            None => {
                if let Some(value) = env_value("GB_MAIL_DOMAIN") {
                    inputs.hostname = normalise_hostname(&value);
                }
                if let Some(value) = env_value("GB_MAIL_BIND") {
                    inputs.bind_address = value;
                }
            }
        }
        inputs
    }

    /// `<stack>/conf/email/config.toml` — the path `exec_cmd` passes to the
    /// server.
    #[must_use]
    pub fn config_path(&self) -> PathBuf {
        self.stack_path.join("conf").join("email").join("config.toml")
    }

    /// `<stack>/conf/email` — configuration directory of the component.
    #[must_use]
    pub fn conf_dir(&self) -> PathBuf {
        self.stack_path.join("conf").join("email")
    }

    /// `<stack>/conf/system/certificates/email` — certificate directory shared
    /// with the other services.
    #[must_use]
    pub fn certificate_dir(&self) -> PathBuf {
        self.stack_path
            .join("conf")
            .join("system")
            .join("certificates")
            .join("email")
    }

    /// `<stack>/data/email/store` — the RocksDB directory.
    #[must_use]
    pub fn store_path(&self) -> PathBuf {
        self.stack_path.join("data").join("email").join("store")
    }

    /// `<stack>/conf/email/admin.secret` — generated bootstrap password.
    #[must_use]
    pub fn admin_secret_path(&self) -> PathBuf {
        self.conf_dir().join("admin.secret")
    }

    /// Certificate and key of the mail listener.
    #[must_use]
    pub fn tls_paths(&self) -> MailTls {
        let dir = self.certificate_dir();
        MailTls {
            certificate: dir.join("server.crt"),
            private_key: dir.join("server.key"),
        }
    }

    /// `true` when both certificate files are present on disk.
    #[must_use]
    pub fn tls_available(&self) -> bool {
        let tls = self.tls_paths();
        tls.certificate.is_file() && tls.private_key.is_file()
    }

    /// Fill `tls` from the filesystem so the renderer stays pure.
    #[must_use]
    pub fn with_detected_tls(mut self) -> Self {
        if self.tls_available() {
            self.tls = Some(self.tls_paths());
        }
        self
    }
}

/// `<stack>/conf/email/config.toml` for a stack root.
#[must_use]
pub fn config_path(stack_root: &Path) -> PathBuf {
    stack_root.join("conf").join("email").join("config.toml")
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Lower-case, scheme-free, dot-terminated domains become a plain DNS name.
fn normalise_domain(value: &str) -> String {
    let trimmed = value
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .trim_end_matches('.');
    trimmed.to_ascii_lowercase()
}

/// A host name keeps its dots but loses a scheme, a path and a trailing dot.
fn normalise_hostname(value: &str) -> String {
    normalise_domain(value)
}
