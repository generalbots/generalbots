//! Generate the default reverse-proxy Caddyfile from the tenant defaults.
//!
//! #3108 — a freshly installed stack must reproduce the platform routing from
//! code. The reference host ran on a hand-written `Caddyfile`; a clean host had
//! no file at all, so the proxy exited immediately and the installer, the
//! hardener and the systemd unit disagreed about the path.
//!
//! The tenant facts (domain, host names, TLS mode, ACME e-mail) live in the
//! shared [`InfraDefaults`](crate::infra_defaults::InfraDefaults) that also
//! drives the CoreDNS generator, so proxy and DNS cannot drift. This module
//! adds the routing that only the proxy needs — the upstream ports — and owns
//! one file path, `conf/Caddyfile`, for the installer, the hardener and the
//! systemd unit.
//!
//! The renderer is pure: no host, port or credential is embedded here, and
//! nothing secret is ever written. Upstreams are loopback ports; each
//! component keeps its own credentials.
//!
//! Only the four sites named by #3108 are rendered (`system`, `chat`, `login`,
//! `alm`). The other roles in `InfraDefaults` stay DNS-only for now: `ns` is
//! not an HTTP service, and `mail-admin` waits for the exposure decision in
//! #3107. Adding them later is one arm in [`site_routes`].

use log::warn;

use crate::infra_defaults::{InfraDefaults, ServiceRole, TlsMode};

mod write;

pub use write::*;

/// Directory (relative to the stack) that holds generated service configs.
pub const CONF_DIR: &str = "conf";
/// Name of the generated proxy config, shared by the installer, the Caddy
/// hardener and the systemd unit.
pub const CADDYFILE_NAME: &str = "Caddyfile";
/// Root of the component tree inside a container.
pub const DEFAULT_CONTAINER_ROOT: &str = "/opt/gbo";

/// Every generated site proxies to a loopback upstream.
const UPSTREAM: &str = "127.0.0.1";

/// Where the running proxy lives, for the hardener and the unit file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyTarget {
    /// Container (`incus exec <container>`) that runs Caddy.
    pub container: String,
    /// Path of the Caddyfile inside that container.
    pub config_path: String,
}

impl ProxyTarget {
    /// Container and path of the generated file inside that container.
    ///
    /// Inside a container the stack is mounted at `GB_CONTAINER_ROOT`
    /// (`/opt/gbo`), not at the host stack path.
    pub fn from_defaults() -> Self {
        let container = text_setting("GB_PROXY_CONTAINER", "proxy");
        Self {
            container,
            config_path: container_conf_path(CADDYFILE_NAME),
        }
    }
}

/// Container path of a generated config under `conf/` (for example
/// `Caddyfile` or `dns/Corefile`).
pub fn container_conf_path(relative: &str) -> String {
    let root = text_setting("GB_CONTAINER_ROOT", DEFAULT_CONTAINER_ROOT);
    format!("{}/{CONF_DIR}/{relative}", root.trim_end_matches('/'))
}

/// Upstream ports of the default sites.
///
/// The shared `InfraDefaults` carries host names; ports are proxy-only
/// routing and are resolved here so a stack can move a service without
/// touching the DNS zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyUpstreams {
    /// `system.<domain>` — the botserver API.
    pub botserver: u16,
    /// `chat.<domain>` — the suite/chat UI.
    pub botui: u16,
    /// `login.<domain>` — the login UI.
    pub login: u16,
    /// `alm.<domain>` — Forgejo.
    pub alm: u16,
}

impl ProxyUpstreams {
    /// Read the stack environment, logging every invented default.
    pub fn from_env() -> Self {
        Self {
            botserver: port_setting("GB_BOTSERVER_PORT", 8080),
            botui: port_setting("GB_BOTUI_PORT", 3000),
            login: port_setting("GB_LOGIN_PORT", 5000),
            alm: port_setting("GB_ALM_PORT", 4747),
        }
    }

    /// Port for one role, when the role is part of the default routing.
    fn for_role(self, role: ServiceRole) -> Option<u16> {
        match role {
            ServiceRole::System => Some(self.botserver),
            ServiceRole::Chat => Some(self.botui),
            ServiceRole::Login => Some(self.login),
            ServiceRole::Alm => Some(self.alm),
            ServiceRole::Ns
            | ServiceRole::Api
            | ServiceRole::Suite
            | ServiceRole::Cloud
            | ServiceRole::MailAdmin => None,
        }
    }
}

/// One rendered site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub role: ServiceRole,
    pub host: String,
    pub upstream_port: u16,
}

/// The sites the default routing serves, in render order.
pub fn site_routes(defaults: &InfraDefaults, upstreams: ProxyUpstreams) -> Vec<Site> {
    [ServiceRole::System, ServiceRole::Chat, ServiceRole::Login, ServiceRole::Alm]
        .iter()
        .filter_map(|role| {
            let host = defaults.host(*role)?;
            let upstream_port = upstreams.for_role(*role)?;
            Some(Site {
                role: *role,
                host: host.fqdn(&defaults.platform_domain),
                upstream_port,
            })
        })
        .collect()
}

/// Caddyfile directive for the configured TLS mode (empty for ACME).
fn tls_directive(mode: TlsMode) -> &'static str {
    match mode {
        TlsMode::Acme => "",
        TlsMode::Internal => "\ttls internal\n",
    }
}

fn tls_name(mode: TlsMode) -> &'static str {
    match mode {
        TlsMode::Acme => "acme",
        TlsMode::Internal => "internal",
    }
}

/// Render the default Caddyfile. Pure: identical defaults produce identical
/// bytes and no host, port or credential is embedded here.
pub fn render_caddyfile(defaults: &InfraDefaults, upstreams: ProxyUpstreams) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    if !defaults.acme_email.trim().is_empty() {
        out.push_str(&format!("\temail {}\n", defaults.acme_email.trim()));
    }
    out.push_str("\tadmin off\n}\n\n");

    out.push_str("(common) {\n");
    out.push_str("\tencode zstd gzip\n");
    out.push_str("\theader {\n");
    out.push_str("\t\tStrict-Transport-Security \"max-age=63072000; includeSubDomains\"\n");
    out.push_str("\t\tX-Content-Type-Options \"nosniff\"\n");
    out.push_str("\t\tX-Frame-Options \"SAMEORIGIN\"\n");
    out.push_str("\t\tReferrer-Policy \"strict-origin-when-cross-origin\"\n");
    out.push_str("\t\t-Server\n");
    out.push_str("\t}\n");
    out.push_str("}\n\n");

    let tls = tls_directive(defaults.tls_mode);
    for site in site_routes(defaults, upstreams) {
        out.push_str(&format!("{} {{\n", site.host));
        out.push_str("\timport common\n");
        out.push_str(tls);
        out.push_str(&format!(
            "\treverse_proxy {UPSTREAM}:{}\n",
            site.upstream_port
        ));
        out.push_str("}\n\n");
    }
    out
}

fn text_setting(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn port_setting(name: &str, fallback: u16) -> u16 {
    match std::env::var(name) {
        Ok(value) => match value.trim().parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                warn!("Caddyfile: {name}='{value}' is not a port; using {fallback}");
                fallback
            }
        },
        Err(_) => fallback,
    }
}

#[cfg(test)]
mod tests;
