//! `infra_defaults` — the tenant defaults shared by the generated DNS and
//! proxy configuration (epic #3114, issues #3109/#3108).
//!
//! A fresh tenant must come back with the same *shape* as the reference host:
//! the platform domain, the service host names, the private subnet, the TLS
//! mode and the upstream resolvers. [`InfraDefaults`] assembles them once;
//! `dns_config` renders `conf/dns/Corefile` and the tenant zone from it, and
//! `proxy_config` renders `conf/Caddyfile` from the same hosts (the upstream
//! ports are proxy-only and stay in `ProxyUpstreams`). Proxy and DNS therefore
//! cannot drift apart.
//!
//! Everything is configuration: no tenant domain, address or resolver is
//! embedded in this module. The only fallback is the development domain
//! `botserver.local`.
//!
//! #3245 — the defaults are read from the generated service topology
//! (`<stack>/conf/topology.json`, written by the installer from its component
//! manifest) through [`InfraDefaults::from_stack`]. Environment variables are
//! consulted only by [`InfraDefaults::from_install_environment`], which imports
//! an operator's choices into that file once; the generators never read them.
//!
//! Environment variables read by [`InfraDefaults::from_install_environment`]:
//!
//! | Variable | Meaning | Default |
//! |----------|---------|---------|
//! | `GB_PLATFORM_DOMAIN` | tenant domain served by the stack | `botserver.local` |
//! | `GB_DNS_BIND` | address CoreDNS listens on | `127.0.0.1` |
//! | `GB_DNS_PORT` | CoreDNS port | `53` |
//! | `GB_DNS_ADDRESS` | base address for the A records | `GB_DNS_BIND` |
//! | `GB_DNS_ADDRESS_<ROLE>` | per-service address override | base address |
//! | `GB_DNS_PRIVATE_SUBNET` | subnet allowed to recurse | derived from the bind address |
//! | `GB_DNS_FORWARDERS` | space/comma separated resolvers | `/etc/resolv.conf` |
//! | `GB_DNS_CACHE_TTL` | CoreDNS cache seconds | `30` |
//! | `GB_DNS_LOG` | `log` plugin on/off | `true` |
//! | `GB_TLS_MODE` | `acme` or `internal` | `acme` |
//! | `GB_TLS_EMAIL` | ACME account e-mail | empty |
//!
//! `<ROLE>` is one of `NS`, `SYSTEM`, `API`, `SUITE`, `CHAT`, `CLOUD`, `LOGIN`,
//! `ALM`, `MAIL_ADMIN`.

use std::path::{Path, PathBuf};

/// Development-only domain, used when the stack does not configure one.
pub const DEFAULT_DEV_DOMAIN: &str = "botserver.local";
/// Loopback bind used by a local (non-container) install.
pub use env::DEFAULT_DNS_BIND;
/// Standard DNS port.
pub const DEFAULT_DNS_PORT: u16 = 53;
/// Default CoreDNS cache lifetime, in seconds.
pub const DEFAULT_CACHE_TTL_SECONDS: u32 = 30;
/// Default zone TTL, in seconds.
pub const DEFAULT_ZONE_TTL_SECONDS: u32 = 300;

/// Transport mode the proxy uses for the tenant hosts. It lives in the shared
/// defaults so the Caddyfile and the DNS generator read the same mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TlsMode {
    /// Public DNS: Caddy issues the certificate through ACME.
    #[default]
    Acme,
    /// Self-hosted / internal CA: emit `tls internal` on every site.
    Internal,
}

impl TlsMode {
    /// Parse the configured mode. Anything that is not `internal` means ACME,
    /// which is the public default.
    pub fn from_config(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "internal" | "self-signed" | "selfsigned" | "ca" => Self::Internal,
            _ => Self::Acme,
        }
    }
}

/// A host the platform serves, and the address its A record points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceRole {
    Ns,
    System,
    Api,
    Suite,
    Chat,
    Cloud,
    Login,
    Alm,
    MailAdmin,
}

impl ServiceRole {
    /// Every role, in zone-file order (`ns` first, so the NS record resolves
    /// before the service records).
    pub const ALL: [Self; 9] = [
        Self::Ns,
        Self::System,
        Self::Api,
        Self::Suite,
        Self::Chat,
        Self::Cloud,
        Self::Login,
        Self::Alm,
        Self::MailAdmin,
    ];

    /// Left-most label of the host name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ns => "ns",
            Self::System => "system",
            Self::Api => "api",
            Self::Suite => "suite",
            Self::Chat => "chat",
            Self::Cloud => "cloud",
            Self::Login => "login",
            Self::Alm => "alm",
            Self::MailAdmin => "mail-admin",
        }
    }

    /// Suffix of the per-role address override (`GB_DNS_ADDRESS_<SUFFIX>`).
    pub fn env_suffix(self) -> &'static str {
        match self {
            Self::Ns => "NS",
            Self::System => "SYSTEM",
            Self::Api => "API",
            Self::Suite => "SUITE",
            Self::Chat => "CHAT",
            Self::Cloud => "CLOUD",
            Self::Login => "LOGIN",
            Self::Alm => "ALM",
            Self::MailAdmin => "MAIL_ADMIN",
        }
    }
}

/// One service host: its role, its left-most label and the address to publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceHost {
    pub role: ServiceRole,
    pub label: String,
    pub address: String,
}

impl ServiceHost {
    /// Fully qualified host name inside the tenant domain.
    pub fn fqdn(&self, platform_domain: &str) -> String {
        format!("{}.{}", self.label, platform_domain.trim_end_matches('.'))
    }
}

/// The tenant defaults shared by every generated infrastructure file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfraDefaults {
    pub stack_path: PathBuf,
    pub platform_domain: String,
    pub tls_mode: TlsMode,
    pub acme_email: String,
    pub dns_bind: String,
    pub dns_port: u16,
    pub private_subnet: String,
    pub forwarders: Vec<String>,
    pub cache_ttl_seconds: u32,
    pub zone_ttl_seconds: u32,
    pub log_queries: bool,
    pub hosts: Vec<ServiceHost>,
}

impl InfraDefaults {
    /// Single-host defaults: every service resolves to the same address, which
    /// is what a local (non-container) install runs.
    pub fn for_single_host(platform_domain: &str, address: &str) -> Self {
        let platform_domain = normalise_domain(platform_domain);
        let hosts = ServiceRole::ALL
            .iter()
            .map(|role| ServiceHost {
                role: *role,
                label: role.label().to_string(),
                address: address.to_string(),
            })
            .collect();
        Self {
            stack_path: PathBuf::from("/opt/gbo"),
            platform_domain,
            tls_mode: TlsMode::Acme,
            acme_email: String::new(),
            dns_bind: DEFAULT_DNS_BIND.to_string(),
            dns_port: DEFAULT_DNS_PORT,
            private_subnet: default_subnet_for(DEFAULT_DNS_BIND),
            forwarders: Vec::new(),
            cache_ttl_seconds: DEFAULT_CACHE_TTL_SECONDS,
            zone_ttl_seconds: DEFAULT_ZONE_TTL_SECONDS,
            log_queries: true,
            hosts,
        }
    }

    /// The tenant defaults the generators use: read the topology the installer
    /// generated for this stack (#3245).
    ///
    /// A stack that has no generated topology yet (an install upgraded from the
    /// environment-driven layout) is imported once by
    /// [`Self::from_install_environment`]; the installer writes the file before
    /// any service starts. Nothing else calls that path.
    pub fn from_stack(stack_path: impl Into<PathBuf>) -> Self {
        let stack_path = stack_path.into();
        match crate::stack_topology::StackTopology::load(&stack_path) {
            Some(topology) => topology.to_defaults(&stack_path),
            None => Self::from_install_environment(stack_path),
        }
    }

    /// Assemble the defaults from the install process environment.
    ///
    /// Import only: this is the one-time translation of an operator's choices
    /// into the generated topology (`StackTopology::ensure`). Config generators
    /// must call [`Self::from_stack`].
    pub fn from_install_environment(stack_path: impl Into<PathBuf>) -> Self {
        let stack_path = stack_path.into();
        let platform_domain = env_string("GB_PLATFORM_DOMAIN")
            .map(|value| normalise_domain(&value))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_DEV_DOMAIN.to_string());

        let dns_bind = env_string("GB_DNS_BIND")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| DEFAULT_DNS_BIND.to_string());
        let dns_port = env_string("GB_DNS_PORT")
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(DEFAULT_DNS_PORT);

        let base_address = env_string("GB_DNS_ADDRESS")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| dns_bind.clone());
        let base_address = record_address(&base_address);

        let private_subnet = env_string("GB_DNS_PRIVATE_SUBNET")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| default_subnet_for(&dns_bind));

        let mut forwarders = env_list("GB_DNS_FORWARDERS");
        if forwarders.is_empty() {
            forwarders = system_forwarders(&dns_bind);
        }

        let cache_ttl_seconds = env_string("GB_DNS_CACHE_TTL")
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_CACHE_TTL_SECONDS);
        let log_queries = env_string("GB_DNS_LOG")
            .map(|value| !is_off(&value))
            .unwrap_or(true);
        let tls_mode = env_string("GB_TLS_MODE")
            .map(|value| TlsMode::from_config(&value))
            .unwrap_or_default();
        let acme_email = env_string("GB_TLS_EMAIL").unwrap_or_default();
        let hosts = ServiceRole::ALL
            .iter()
            .map(|role| {
                let override_name = format!("GB_DNS_ADDRESS_{}", role.env_suffix());
                let address = env_string(&override_name)
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| base_address.clone());
                ServiceHost {
                    role: *role,
                    label: role.label().to_string(),
                    address,
                }
            })
            .collect();

        Self {
            stack_path,
            platform_domain,
            tls_mode,
            acme_email,
            dns_bind,
            dns_port,
            private_subnet,
            forwarders,
            cache_ttl_seconds,
            zone_ttl_seconds: DEFAULT_ZONE_TTL_SECONDS,
            log_queries,
            hosts,
        }
    }

    /// `conf/dns/Corefile` — the file the installer and systemd unit read.
    pub fn corefile_path(&self) -> PathBuf {
        self.stack_path.join("conf").join("dns").join("Corefile")
    }

    /// `conf/dns/<platform-domain>.zone` — the authoritative zone for the
    /// tenant domain. It lives next to the Corefile that references it.
    pub fn zone_path(&self) -> PathBuf {
        self.stack_path
            .join("conf")
            .join("dns")
            .join(format!("{}.zone", self.platform_domain))
    }

    /// The host entry for a role, if the defaults carry it.
    pub fn host(&self, role: ServiceRole) -> Option<&ServiceHost> {
        self.hosts.iter().find(|host| host.role == role)
    }

    /// Override the published address of one role (used by callers that read
    /// container addresses from `ContainerSettings`).
    pub fn with_service_address(mut self, role: ServiceRole, address: &str) -> Self {
        if let Some(host) = self.hosts.iter_mut().find(|host| host.role == role) {
            host.address = address.to_string();
        }
        self
    }

    /// The same tenant defaults rendered for another stack root, so a container
    /// push describes `/opt/gbo` paths while the facts still come from the
    /// host's generated topology (#3245).
    pub fn with_stack_path(mut self, stack_path: impl Into<PathBuf>) -> Self {
        self.stack_path = stack_path.into();
        self
    }

    /// Directory the generated DNS files live in.
    pub fn dns_dir(&self) -> PathBuf {
        self.stack_path.join("conf").join("dns")
    }

    /// Convenience for callers that only know the stack root.
    pub fn stack_dir(&self) -> &Path {
        &self.stack_path
    }
}

#[path = "infra_defaults_env.rs"]
mod env;
use env::{
    default_subnet_for, env_list, env_string, is_off, normalise_domain, record_address,
    system_forwarders,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_host_defaults_carry_every_service() {
        let defaults = InfraDefaults::for_single_host("Example.ORG.", "192.0.2.10");
        assert_eq!(defaults.platform_domain, "example.org");
        assert_eq!(defaults.hosts.len(), ServiceRole::ALL.len());
        for role in ServiceRole::ALL {
            let host = defaults.host(role);
            assert!(host.is_some(), "missing role {:?}", role);
        }
        let chat = defaults.host(ServiceRole::Chat);
        assert_eq!(chat.map(|h| h.fqdn("example.org")), Some("chat.example.org".to_string()));
        assert_eq!(defaults.zone_path().to_string_lossy(), "/opt/gbo/conf/dns/example.org.zone");
        assert_eq!(defaults.corefile_path().to_string_lossy(), "/opt/gbo/conf/dns/Corefile");
    }

    #[test]
    fn subnet_is_derived_from_the_bind_address() {
        assert_eq!(default_subnet_for("127.0.0.1"), "127.0.0.0/8");
        assert_eq!(default_subnet_for("10.1.2.3"), "10.0.0.0/8");
        assert_eq!(default_subnet_for("172.20.0.5"), "172.16.0.0/12");
        assert_eq!(default_subnet_for("192.168.4.5"), "192.168.0.0/16");
        assert_eq!(default_subnet_for("198.51.100.7"), "198.51.100.7/32");
        assert_eq!(default_subnet_for("::1"), "::1/128");
        assert_eq!(default_subnet_for("fd00::5"), "fc00::/7");
    }

    #[test]
    fn wildcard_bind_never_becomes_an_a_record() {
        assert!(env::is_wildcard("0.0.0.0"));
        assert!(env::is_wildcard("::"));
        assert!(!env::is_wildcard("127.0.0.1"));
        assert_eq!(record_address("0.0.0.0"), DEFAULT_DNS_BIND);
        assert_eq!(record_address("::"), DEFAULT_DNS_BIND);
        assert_eq!(record_address("192.0.2.10"), "192.0.2.10");
    }

    #[test]
    fn domains_are_normalised() {
        assert_eq!(normalise_domain("HTTPS://Example.ORG./"), "example.org");
        assert_eq!(normalise_domain(" botserver.local "), "botserver.local");
    }

    #[test]
    fn tls_mode_is_parsed_with_an_acme_default() {
        assert_eq!(TlsMode::from_config("Internal"), TlsMode::Internal);
        assert_eq!(TlsMode::from_config("self-signed"), TlsMode::Internal);
        assert_eq!(TlsMode::from_config("acme"), TlsMode::Acme);
        assert_eq!(TlsMode::from_config(""), TlsMode::Acme);
    }

    #[test]
    fn service_address_override_changes_only_that_host() {
        let defaults = InfraDefaults::for_single_host("example.org", "127.0.0.1")
            .with_service_address(ServiceRole::Chat, "192.0.2.50");
        let chat = defaults.host(ServiceRole::Chat);
        let system = defaults.host(ServiceRole::System);
        assert_eq!(chat.map(|h| h.address.as_str()), Some("192.0.2.50"));
        assert_eq!(system.map(|h| h.address.as_str()), Some("127.0.0.1"));
    }
}
