//! `stack_topology_manifest` — the parts of the generated service topology that
//! describe what the installer can install and where each service listens.
//!
//! Split from [`super::stack_topology`] to keep both files small. Nothing here
//! reads the environment or the filesystem: the listeners, the transports and
//! the tenant-facing sections ([`DnsTopology`], [`MailTopology`],
//! [`TopologyHost`]) are pure data that [`super::StackTopology`] fills in.

use serde::{Deserialize, Serialize};

use crate::infra_defaults::{InfraDefaults, ServiceHost, ServiceRole, TlsMode};

/// Transport the proxy and the default sites use.
pub const DEFAULT_SCHEME: &str = "http";

/// A listener the platform's own binaries open. Not an installable component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformListener {
    /// Name the topology file uses for this listener.
    pub name: &'static str,
    /// Transport of the listener.
    pub scheme: &'static str,
    /// Ports the listener binds.
    pub ports: &'static [u16],
    /// HTTP path the listener is reached on (empty for a root listener).
    pub path: &'static str,
}

/// The platform's own listeners: the API the proxy terminates, and the three
/// user-facing UIs. `cloud` is a separate port from `suite` on the same host.
pub const PLATFORM_LISTENERS: &[PlatformListener] = &[
    PlatformListener {
        name: "api",
        scheme: DEFAULT_SCHEME,
        ports: &[8080],
        path: "/",
    },
    PlatformListener {
        name: "suite",
        scheme: DEFAULT_SCHEME,
        ports: &[3000],
        path: "/",
    },
    PlatformListener {
        name: "cloud",
        scheme: DEFAULT_SCHEME,
        ports: &[4000],
        path: "/",
    },
    PlatformListener {
        name: "login",
        scheme: DEFAULT_SCHEME,
        ports: &[5000],
        path: "/",
    },
];

/// Resolver settings of the generated Corefile, carried so the file can be
/// regenerated from the topology alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsTopology {
    pub bind: String,
    pub port: u16,
    pub private_subnet: String,
    pub cache_ttl_seconds: u32,
    pub log_queries: bool,
    #[serde(default)]
    pub forwarders: Vec<String>,
}

/// Mail listener and management API. Credentials are not part of this: the
/// service password lives in `<stack>/conf/email/postmaster.secret` and the
/// management token in Vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailTopology {
    /// Host name the mail server presents (`mail.<platform domain>`).
    pub hostname: String,
    /// Address the mail listener binds.
    pub bind: String,
    /// Management API the installer itself calls.
    pub admin_url: String,
    /// DKIM selector of the generated key pair.
    pub dkim_selector: String,
    /// Whether the mail administration UI is part of the public routing.
    pub admin_public: bool,
}

/// A host name the zone publishes and the address its A record points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopologyHost {
    /// Role label (`chat`, `login`, …) — the left-most label of the host name.
    pub role: String,
    pub label: String,
    pub address: String,
}

impl MailTopology {
    /// Mail listeners for the tenant defaults. The management API stays on the
    /// loopback address: the installer calls it on the host, never over DNS.
    #[must_use]
    pub fn from_defaults(defaults: &InfraDefaults) -> Self {
        let inputs = crate::stalwart_config::StalwartConfigInputs::from_defaults(defaults);
        let provision = crate::mail_provision::MailProvisionInputs::from_defaults(defaults);
        Self {
            hostname: inputs.hostname,
            bind: inputs.bind_address,
            admin_url: provision.admin_url,
            dkim_selector: provision.dkim_selector,
            admin_public: false,
        }
    }
}

impl TopologyHost {
    /// Fully qualified host name inside `platform_domain`.
    #[must_use]
    pub fn fqdn(&self, platform_domain: &str) -> String {
        format!("{}.{}", self.label, platform_domain.trim_end_matches('.'))
    }

    /// The host entry for one role of the tenant defaults.
    pub(crate) fn from_service_host(host: &ServiceHost) -> Self {
        Self {
            role: role_name(host.role).to_string(),
            label: host.label.clone(),
            address: host.address.clone(),
        }
    }

    /// The tenant-defaults host this record describes.
    pub(crate) fn to_service_host(&self) -> ServiceHost {
        ServiceHost {
            role: ServiceRole::ALL
                .iter()
                .copied()
                .find(|role| role_name(*role) == self.role)
                .unwrap_or(ServiceRole::System),
            label: self.label.clone(),
            address: self.address.clone(),
        }
    }
}

/// Stable name of a role, used as the key in the generated document.
#[must_use]
pub fn role_name(role: ServiceRole) -> &'static str {
    match role {
        ServiceRole::Ns => "ns",
        ServiceRole::System => "system",
        ServiceRole::Api => "api",
        ServiceRole::Suite => "suite",
        ServiceRole::Chat => "chat",
        ServiceRole::Cloud => "cloud",
        ServiceRole::Login => "login",
        ServiceRole::Alm => "alm",
        ServiceRole::MailAdmin => "mail-admin",
    }
}

/// `acme` / `internal`, the shape stored in the document.
#[must_use]
pub fn tls_name(mode: TlsMode) -> &'static str {
    match mode {
        TlsMode::Acme => "acme",
        TlsMode::Internal => "internal",
    }
}

/// Address services are reached at from the stack host. A wildcard listener is
/// not reachable by name, so it publishes loopback like the zone does.
pub(crate) fn host_address(defaults: &InfraDefaults) -> String {
    match defaults.hosts.first() {
        Some(host) if !host.address.trim().is_empty() => host.address.clone(),
        _ => defaults.dns_bind.clone(),
    }
}

/// Transport of a component. Data stores keep their own scheme so a reader can
/// tell `postgres://` from `http://` without a second table.
pub(crate) fn scheme_for(component: &str) -> &'static str {
    match component {
        "tables" => "postgres",
        "cache" => "redis",
        "dns" => "dns",
        "email" => "smtp",
        "meet" => "ws",
        "vault" | "secrets" => "https",
        "remote_desktop" => "rdp",
        "drive" | "vector_db" | "llm" | "directory" | "alm" | "proxy" | "observability"
        | "timeseries_db" | "botmodels" | "host" => "http",
        _ => "tcp",
    }
}

/// Path prefix of the primary listener, for services that are not rooted.
pub(crate) fn path_for(component: &str) -> &'static str {
    match component {
        "drive" => "/",
        "vector_db" => "/",
        "directory" => "/",
        "alm" => "/",
        "observability" => "/",
        _ => "",
    }
}
