//! Containers and files the security hardeners act on (#3108).
//!
//! The hardeners used to name a reference-tenant container and a fixed path.
//! The caller now resolves them from the tenant defaults
//! (`botcorepkg::infra_defaults::InfraDefaults` and
//! `botcorepkg::proxy_config::ProxyTarget`) and passes them in, so a fresh
//! tenant is hardened on its own names.

/// Root of the component tree inside a container.
pub const DEFAULT_CONTAINER_ROOT: &str = "/opt/gbo";
/// Development domain used when the stack does not configure one.
const DEFAULT_DEV_DOMAIN: &str = "botserver.local";

/// Everything `run_security_fix` needs to reach the services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectionTargets {
    /// Container that runs Caddy.
    pub proxy_container: String,
    /// Caddyfile path inside that container.
    pub caddy_config: String,
    /// Container that runs CoreDNS.
    pub dns_container: String,
    /// Corefile path inside that container.
    pub dns_config: String,
    /// Zones the DNS hardener may patch (empty = not configured).
    pub dns_zones: Vec<String>,
    /// Public address allowed by the DNS ACL.
    pub public_ip: String,
}

impl ProtectionTargets {
    /// Resolve the targets from the stack environment.
    ///
    /// The paths match what `botcorepkg::{proxy_config,dns_config}` generate
    /// (`conf/Caddyfile`, `conf/dns/Corefile`) and what the systemd unit
    /// reads, so installer, hardener and unit cannot disagree.
    pub fn from_env() -> Self {
        let root = env_string("GB_CONTAINER_ROOT")
            .unwrap_or_else(|| DEFAULT_CONTAINER_ROOT.to_string());
        let root = root.trim_end_matches('/').to_string();
        let dns_zones = match env_string("GB_DNS_ZONES") {
            Some(zones) => zones
                .split(',')
                .map(str::trim)
                .filter(|zone| !zone.is_empty())
                .map(str::to_string)
                .collect(),
            None => vec![env_string("GB_PLATFORM_DOMAIN")
                .unwrap_or_else(|| DEFAULT_DEV_DOMAIN.to_string())],
        };
        Self {
            proxy_container: env_string("GB_PROXY_CONTAINER")
                .unwrap_or_else(|| "proxy".to_string()),
            caddy_config: format!("{root}/conf/Caddyfile"),
            dns_container: env_string("GB_DNS_CONTAINER").unwrap_or_else(|| "dns".to_string()),
            dns_config: format!("{root}/conf/dns/Corefile"),
            dns_zones,
            public_ip: env_string("GB_PUBLIC_IP").unwrap_or_default(),
        }
    }
}

fn env_string(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
