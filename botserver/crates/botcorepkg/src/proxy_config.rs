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
//! Only the four sites named by #3108 are rendered by default (`system`,
//! `chat`, `login`, `alm`). The other roles in `InfraDefaults` stay DNS-only:
//! `ns` is not an HTTP service, and `mail-admin` follows the exposure policy of
//! #3107 — private unless the operator explicitly opts in (see
//! [`MailAdminExposure`]).
//!
//! #3107 — the mail server's own web administration UI
//!
//! The reference host does not publish Stalwart's admin UI: 443 belongs to the
//! proxy and the mail component publishes only the mail protocols plus its
//! HTTP listener on the private network. Leaving that implicit is what the
//! issue closes, so the decision lives here as [`MailAdminExposure`]:
//!
//! - [`MailAdminExposure::Private`] (the default) renders no site block, so a
//!   fresh tenant reproduces the reference host.
//! - [`MailAdminExposure::Public`] (only with `GB_MAIL_ADMIN_PUBLIC=true`)
//!   renders `https://mail-admin.<platform-domain>` to the Stalwart admin
//!   listener declared by [`crate::stalwart_config`] (`8025`).
//!
//! The default is private because the proxy adds no authentication of its own:
//! exposing the UI would publish a full mail-administration surface on the
//! public internet behind a single password, while the suite already offers
//! per-mailbox settings. Operators keep the escape hatch, and the choice is
//! configuration — never a hand-edited file inside a container.

use log::warn;

use crate::infra_defaults::{InfraDefaults, ServiceRole, TlsMode};
use crate::stack_topology::StackTopology;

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

/// Environment switch that opts the mail admin UI into the public routing.
///
/// Only the truthy values `1`, `true`, `yes` and `on` enable it; every other
/// value — including an empty or misspelled one — keeps the private default.
pub const MAIL_ADMIN_PUBLIC_ENV: &str = "GB_MAIL_ADMIN_PUBLIC";

/// Upstream of the mail admin UI: the HTTP/JMAP/admin listener that
/// [`crate::stalwart_config`] declares. Reading the constant from there keeps
/// a rendered site from pointing at a port Stalwart does not listen on.
pub const DEFAULT_MAIL_ADMIN_PORT: u16 = crate::stalwart_config::HTTP_PORT;

/// Comment rendered inside the opt-in mail admin site.
///
/// The proxy performs no authentication of its own, so Stalwart's own
/// administrator login is the only gate. An operator who edits the generated
/// file must not turn this into an open route to the mail container.
const MAIL_ADMIN_SITE_NOTE: &str =
    "\t# issue 3107: gate is Stalwart's own admin login; never expose this route";

/// Whether the mail server's own web administration UI is part of the public
/// routing. See the module documentation for the trade-off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MailAdminExposure {
    /// Render `https://mail-admin.<platform-domain>` to the Stalwart admin
    /// listener. Opt-in through [`MAIL_ADMIN_PUBLIC_ENV`].
    Public,
    /// No site block: the admin UI stays on the private network. This is the
    /// default and matches the reference host.
    #[default]
    Private,
}

impl MailAdminExposure {
    /// The shipped default, named so callers and documentation agree.
    pub const DEFAULT: Self = Self::Private;

    /// Parse one operator value. Unrecognised values keep the private default.
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Self::Public,
            _ => Self::Private,
        }
    }

    /// Read the switch from the generated topology (#3245).
    ///
    /// A stack with no generated document yet imports the install environment
    /// once, so an upgrade keeps the exposure it had.
    pub fn from_stack(stack: &std::path::Path) -> Self {
        match StackTopology::load(stack) {
            Some(topology) => Self::from_topology(&topology),
            None => Self::from_env(),
        }
    }

    /// The exposure the generated document declares.
    pub fn from_topology(topology: &StackTopology) -> Self {
        if topology.mail.admin_public {
            Self::Public
        } else {
            Self::DEFAULT
        }
    }

    /// Read the switch from the stack environment, logging a value that looks
    /// like a mistake instead of silently keeping the default.
    ///
    /// Import only: the generators call [`Self::from_stack`].
    pub fn from_env() -> Self {
        match std::env::var(MAIL_ADMIN_PUBLIC_ENV) {
            Ok(value) => {
                let exposure = Self::from_setting(&value);
                if exposure == Self::Private && !is_known_private(&value) {
                    warn!(
                        "Caddyfile: {MAIL_ADMIN_PUBLIC_ENV}='{value}' is not a boolean; \
                         the mail admin UI stays private"
                    );
                }
                exposure
            }
            Err(_) => Self::DEFAULT,
        }
    }

    /// `true` when a site block must be rendered for `mail-admin.<domain>`.
    pub fn is_public(self) -> bool {
        self == Self::Public
    }

    /// Documented URL of the exposed UI, or `None` for the private default.
    pub fn site_url(self, defaults: &InfraDefaults) -> Option<String> {
        if !self.is_public() {
            return None;
        }
        defaults
            .host(ServiceRole::MailAdmin)
            .map(|host| format!("https://{}", host.fqdn(&defaults.platform_domain)))
    }
}

/// Values that explicitly mean "keep it private", so an operator who writes
/// `false` is not warned about.
fn is_known_private(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "0" | "false" | "no" | "off"
    )
}

/// Where the running proxy lives, for the hardener and the unit file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyTarget {
    /// Container (`incus exec <container>`) that runs Caddy.
    pub container: String,
    /// Path of the Caddyfile inside that container.
    pub config_path: String,
}

impl ProxyTarget {
    /// Container and path from the generated topology (#3245): the tenant
    /// names the container, the document records the container root.
    pub fn from_stack(stack: &std::path::Path) -> Self {
        match StackTopology::load(stack) {
            Some(topology) => Self::from_topology(&topology),
            None => Self::from_defaults(),
        }
    }

    /// The proxy container the generated document declares.
    pub fn from_topology(topology: &StackTopology) -> Self {
        let container = if topology.tenant.trim().is_empty() {
            DEFAULT_PROXY_CONTAINER.to_string()
        } else {
            topology.container(DEFAULT_PROXY_CONTAINER)
        };
        Self {
            container,
            config_path: container_conf_path_under(&topology.container_root, CADDYFILE_NAME),
        }
    }

    /// Container and path of the generated file inside that container, with the
    /// shipped defaults (no topology file, no environment).
    ///
    /// Inside a container the stack is mounted at [`DEFAULT_CONTAINER_ROOT`]
    /// (`/opt/gbo`), not at the host stack path.
    pub fn from_defaults() -> Self {
        Self {
            container: DEFAULT_PROXY_CONTAINER.to_string(),
            config_path: container_conf_path(CADDYFILE_NAME),
        }
    }
}

/// Container name of the proxy when the document does not name a tenant.
pub const DEFAULT_PROXY_CONTAINER: &str = "proxy";

/// Container path of a generated config under `conf/` (for example
/// `Caddyfile` or `dns/Corefile`), using the shipped container root.
pub fn container_conf_path(relative: &str) -> String {
    container_conf_path_under(DEFAULT_CONTAINER_ROOT, relative)
}

/// Container path of a generated config under `conf/`, for an explicit root.
pub fn container_conf_path_under(root: &str, relative: &str) -> String {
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
    /// Stalwart's HTTP/admin listener, rendered only when the exposure policy
    /// is [`MailAdminExposure::Public`].
    pub mail_admin: u16,
}

impl Default for ProxyUpstreams {
    /// The shipped ports, as a fresh install publishes them.
    fn default() -> Self {
        Self {
            botserver: 8080,
            botui: 3000,
            login: 5000,
            alm: 4747,
            mail_admin: DEFAULT_MAIL_ADMIN_PORT,
        }
    }
}

impl ProxyUpstreams {
    /// Read the upstream ports from the generated topology (#3245).
    ///
    /// A stack with no generated document yet imports the install environment
    /// once; every other start reads the file.
    pub fn from_stack(stack: &std::path::Path) -> Self {
        match StackTopology::load(stack) {
            Some(topology) => Self::from_topology(&topology),
            None => Self::from_env(),
        }
    }

    /// The upstream ports the generated document declares.
    pub fn from_topology(topology: &StackTopology) -> Self {
        let shipped = Self::default();
        Self {
            botserver: topology.port("api").unwrap_or(shipped.botserver),
            botui: topology.port("suite").unwrap_or(shipped.botui),
            login: topology.port("login").unwrap_or(shipped.login),
            alm: topology.port("alm").unwrap_or(shipped.alm),
            mail_admin: topology
                .port_of("email", DEFAULT_MAIL_ADMIN_PORT)
                .unwrap_or(shipped.mail_admin),
        }
    }

    /// Read the stack environment, logging every invented default.
    ///
    /// Import only: the generators call [`Self::from_stack`].
    pub fn from_env() -> Self {
        Self {
            botserver: port_setting("GB_BOTSERVER_PORT", 8080),
            botui: port_setting("GB_BOTUI_PORT", 3000),
            login: port_setting("GB_LOGIN_PORT", 5000),
            alm: port_setting("GB_ALM_PORT", 4747),
            mail_admin: port_setting("GB_MAIL_ADMIN_PORT", DEFAULT_MAIL_ADMIN_PORT),
        }
    }

    /// Port for one role, when the role is part of the default routing.
    ///
    /// `MailAdmin` is the only role whose presence depends on a policy: its
    /// port is always known, but it is routed only when the UI is exposed.
    fn for_role(self, role: ServiceRole, exposure: MailAdminExposure) -> Option<u16> {
        match role {
            ServiceRole::System => Some(self.botserver),
            ServiceRole::Chat => Some(self.botui),
            ServiceRole::Login => Some(self.login),
            ServiceRole::Alm => Some(self.alm),
            ServiceRole::MailAdmin if exposure.is_public() => Some(self.mail_admin),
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

/// The sites the routing serves, in render order.
///
/// `mail-admin` appears only for [`MailAdminExposure::Public`]; the private
/// default therefore renders the same four sites as #3108.
pub fn site_routes(
    defaults: &InfraDefaults,
    upstreams: ProxyUpstreams,
    exposure: MailAdminExposure,
) -> Vec<Site> {
    [
        ServiceRole::System,
        ServiceRole::Chat,
        ServiceRole::Login,
        ServiceRole::Alm,
        ServiceRole::MailAdmin,
    ]
    .iter()
    .filter_map(|role| {
        let host = defaults.host(*role)?;
        let upstream_port = upstreams.for_role(*role, exposure)?;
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
///
/// The mail admin UI follows `exposure`; pass [`MailAdminExposure::DEFAULT`]
/// for the shipped behaviour and [`MailAdminExposure::from_env`] when the
/// operator switch should apply.
pub fn render_caddyfile(
    defaults: &InfraDefaults,
    upstreams: ProxyUpstreams,
    exposure: MailAdminExposure,
) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    let (http_port, https_port) = proxy_listener_ports();
    if (http_port, https_port) != (80, 443) {
        out.push_str(&format!("\thttp_port {http_port}\n\thttps_port {https_port}\n"));
    }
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
    for site in site_routes(defaults, upstreams, exposure) {
        out.push_str(&format!("{} {{\n", site.host));
        out.push_str("\timport common\n");
        out.push_str(tls);
        if site.role == ServiceRole::MailAdmin {
            out.push_str(MAIL_ADMIN_SITE_NOTE);
            out.push('\n');
        }
        out.push_str(&format!(
            "\treverse_proxy {UPSTREAM}:{}\n",
            site.upstream_port
        ));
        out.push_str("}\n\n");
    }
    out
}

pub(crate) fn proxy_listener_ports() -> (u16, u16) {
    (port_setting("GB_PROXY_HTTP_PORT", 80), port_setting("GB_PROXY_HTTPS_PORT", 443))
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
