//! Health-aware Caddyfile rendering (#3164).
//!
//! `proxy_config::render_caddyfile` emits the single-upstream routing of
//! #3108. This file renders the same sites for a stack with more than one
//! replica of a service, adding the policy that keeps one dead replica from
//! becoming a public `502`:
//!
//! - **Active ejection** — `health_uri` probed every `health_interval`; a
//!   replica that misses `max_fails` probes stays out for `fail_duration`.
//!   The probe path is the real one each service publishes (`/health` on
//!   botserver and botui, `/api/healthz` on Forgejo), never a guess.
//! - **Passive ejection** — `unhealthy_status 500 502 503 504` ejects a replica
//!   that answers 5xx even between two active probes.
//! - **Retry** — `lb_try_duration` keeps a request in flight for a few seconds
//!   while another replica is picked, so a connection refused during a restart
//!   is not a user-visible error.
//! - **Timeouts** — `dial_timeout` and `response_header_timeout` bound the wait
//!   for a dead socket; `read_timeout` is deliberately absent so an SSE or
//!   WebSocket stream is not cut, and `flush_interval -1` forwards chunks
//!   immediately instead of buffering a stream.
//! - **Limits** — `request_body { max_size }` bounds an upload, and the admin
//!   prefixes answer `403` outside the configured allow-list.
//! - **Certificates** — `shared_storage_root` renders Caddy's
//!   `storage file { root … }` global option, so two proxy replicas read one
//!   certificate store instead of each obtaining its own.
//! - **Login exclusivity** — `login.<domain>` (port 5000) is the only host that
//!   serves `/login` and `/signup`; every other site answers `308` to it.

use crate::infra_defaults::{InfraDefaults, ServiceRole, TlsMode};
use crate::proxy_config::{site_routes, MailAdminExposure, ProxyUpstreams};

use super::ReplicaSet;

/// Matcher name of the admin allow-list (a fixed name keeps the validator and
/// the renderer in agreement).
const ADMIN_MATCHER: &str = "@edge_ha_admin_blocked";
/// Matcher name of the login/signup redirect.
const AUTH_MATCHER: &str = "@edge_ha_auth_paths";

/// Timeouts, ejection thresholds and limits of the rendered proxy.
///
/// The shipped values are the ones an operator starts from; every field is
/// configuration, so a tenant may widen a timeout without editing a file
/// inside a container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaddyHa {
    /// CIDRs allowed to reach the admin prefixes. Empty renders no allow-list
    /// (every caller passes), which is why the default is the private ranges.
    pub admin_allow: Vec<String>,
    /// Directory of Caddy's certificate and ACME storage, rendered as the
    /// `storage file { root … }` global option. Two proxy replicas must mount
    /// the same directory, or each one would obtain and renew its own
    /// certificate. `None` keeps Caddy's per-node default, which is only
    /// correct for a single proxy.
    pub shared_storage_root: Option<String>,
    /// Request body limit, in megabytes.
    pub max_body_mb: u64,
    /// How long a request may be retried on another replica.
    pub try_duration_secs: u64,
    /// Pause between two tries while `try_duration` has not elapsed.
    pub try_interval_ms: u64,
    /// Active health probe interval.
    pub health_interval_secs: u64,
    /// Active health probe timeout.
    pub health_timeout_secs: u64,
    /// How long a replica stays out after failing its probes.
    pub fail_duration_secs: u64,
    /// Failed probes before a replica is marked down.
    pub max_fails: u32,
    /// Connect timeout of the upstream transport.
    pub dial_timeout_secs: u64,
    /// Time to the first response byte; a hung replica fails here.
    pub response_header_timeout_secs: u64,
    /// Upstream keep-alive lifetime.
    pub keepalive_secs: u64,
    /// Delay before a restart drops the listener, so a draining node finishes
    /// in-flight requests.
    pub grace_period_secs: u64,
}

impl Default for CaddyHa {
    fn default() -> Self {
        Self {
            admin_allow: vec![
                "10.0.0.0/8".to_string(),
                "172.16.0.0/12".to_string(),
                "192.168.0.0/16".to_string(),
            ],
            shared_storage_root: None,
            max_body_mb: 25,
            try_duration_secs: 5,
            try_interval_ms: 250,
            health_interval_secs: 5,
            health_timeout_secs: 2,
            fail_duration_secs: 30,
            max_fails: 2,
            dial_timeout_secs: 2,
            response_header_timeout_secs: 10,
            keepalive_secs: 30,
            grace_period_secs: 10,
        }
    }
}

/// The probe path each role publishes.
///
/// `botserver` and `botui` answer `/health`
/// (`botserver/src/main_module/routes/api_setup.rs`,
/// `botui/src/ui_server/mod.rs`); Forgejo answers `/api/healthz`. `None` means
/// the role has no probe the repository can name, so the site is ejected on
/// 5xx only — never marked down by a probe that could not succeed.
fn health_uri(role: ServiceRole) -> Option<&'static str> {
    match role {
        ServiceRole::System | ServiceRole::Chat | ServiceRole::Login => Some("/health"),
        ServiceRole::Alm => Some("/api/healthz"),
        ServiceRole::Ns
        | ServiceRole::Api
        | ServiceRole::Suite
        | ServiceRole::Cloud
        | ServiceRole::MailAdmin => None,
    }
}

/// `host:port` for one upstream, bracketing a bare IPv6 address.
fn upstream(address: &str, port: u16) -> String {
    let address = address.trim();
    if address.starts_with('[') || !address.contains(':') {
        format!("{address}:{port}")
    } else {
        format!("[{address}]:{port}")
    }
}

fn secs(value: u64) -> String {
    format!("{value}s")
}

/// Caddyfile directive for the configured TLS mode (empty for ACME).
fn tls_directive(mode: TlsMode) -> &'static str {
    match mode {
        TlsMode::Acme => "",
        TlsMode::Internal => "\ttls internal\n",
    }
}

/// The shared header/compression snippet. Kept byte-identical to the one
/// `proxy_config` renders so the two files never disagree on security headers;
/// `tests::common_snippet_matches_proxy_config` enforces it.
pub(super) fn common_snippet() -> String {
    let mut out = String::new();
    out.push_str("(common) {\n");
    out.push_str("\tencode zstd gzip\n");
    out.push_str("\theader {\n");
    out.push_str("\t\tStrict-Transport-Security \"max-age=63072000; includeSubDomains\"\n");
    out.push_str("\t\tX-Content-Type-Options \"nosniff\"\n");
    out.push_str("\t\tX-Frame-Options \"SAMEORIGIN\"\n");
    out.push_str("\t\tReferrer-Policy \"strict-origin-when-cross-origin\"\n");
    out.push_str("\t\t-Server\n");
    out.push_str("\t}\n");
    out.push_str("}\n");
    out
}

/// Render the health-aware Caddyfile for a replica set.
///
/// Identical inputs produce identical bytes: the site order comes from
/// [`site_routes`] and the replica order from the [`ReplicaSet`], so two nodes
/// rendering the same inventory write the same file.
#[must_use]
pub fn render_caddyfile_ha(
    defaults: &InfraDefaults,
    upstreams: ProxyUpstreams,
    exposure: MailAdminExposure,
    replicas: &ReplicaSet,
    policy: &CaddyHa,
) -> String {
    let sites = site_routes(defaults, upstreams, exposure);
    let login_host = sites
        .iter()
        .find(|site| site.role == ServiceRole::Login)
        .map(|site| site.host.clone());

    let mut out = String::new();
    out.push_str("{\n");
    if !defaults.acme_email.trim().is_empty() {
        out.push_str(&format!("\temail {}\n", defaults.acme_email.trim()));
    }
    out.push_str("\tadmin off\n");
    out.push_str(&format!(
        "\tgrace_period {}\n",
        secs(policy.grace_period_secs)
    ));
    if let Some(root) = policy.shared_storage_root.as_deref().map(str::trim) {
        if !root.is_empty() {
            // Both proxy replicas must read the same certificate store; a
            // per-node store is how two ACME accounts (and two renewals) happen.
            out.push_str("\tstorage file {\n");
            out.push_str(&format!("\t\troot {root}\n"));
            out.push_str("\t}\n");
        }
    }
    out.push_str("}\n\n");

    out.push_str("# Edge HA (#3164): every site lists all live replicas, retries a refused\n");
    out.push_str("# connection, and ejects a replica from an active probe plus 5xx. /login and\n");
    out.push_str("# /signup answer only on the login host; every other site redirects there.\n\n");

    out.push_str(&common_snippet());
    out.push('\n');

    let tls = tls_directive(defaults.tls_mode);
    for site in &sites {
        out.push_str(&format!("{} {{\n", site.host));
        out.push_str("\timport common\n");
        out.push_str(tls);
        out.push_str("\trequest_body {\n");
        out.push_str(&format!("\t\tmax_size {}MB\n", policy.max_body_mb));
        out.push_str("\t}\n");

        if !policy.admin_allow.is_empty() {
            out.push_str(&format!("\t{ADMIN_MATCHER} {{\n"));
            out.push_str("\t\tpath /api/admin/* /admin/*\n");
            out.push_str(&format!(
                "\t\tnot remote_ip {}\n",
                policy.admin_allow.join(" ")
            ));
            out.push_str("\t}\n");
            out.push_str(&format!("\trespond {ADMIN_MATCHER} 403\n"));
        }

        if let Some(login) = &login_host {
            if site.role != ServiceRole::Login && site.role != ServiceRole::MailAdmin {
                out.push('\t');
                out.push_str(AUTH_MATCHER);
                out.push_str(" path /login /login/* /signup /signup/*\n");
                out.push_str(&format!(
                    "\tredir {AUTH_MATCHER} https://{login}{{uri}} 308\n"
                ));
            }
        }

        if site.role == ServiceRole::MailAdmin {
            out.push_str(
                "\t# issue 3107: gate is Stalwart's own admin login; never expose this route\n",
            );
        }

        let addresses = replicas.addresses(site.role);
        let mut pool: Vec<String> = Vec::new();
        for address in addresses {
            pool.push(upstream(address, site.upstream_port));
        }
        if pool.is_empty() {
            // A caller-supplied set may omit a role; the defaults always carry
            // one address, and a site with no upstream is never rendered.
            match defaults.host(site.role) {
                Some(host) => pool.push(upstream(&host.address, site.upstream_port)),
                None => continue,
            }
        }
        out.push_str(&format!("\treverse_proxy {} {{\n", pool.join(" ")));
        out.push_str("\t\tlb_policy first\n");
        out.push_str(&format!(
            "\t\tlb_try_duration {}\n",
            secs(policy.try_duration_secs)
        ));
        out.push_str(&format!(
            "\t\tlb_try_interval {}ms\n",
            policy.try_interval_ms
        ));
        if let Some(path) = health_uri(site.role) {
            out.push_str(&format!("\t\thealth_uri {path}\n"));
            out.push_str(&format!(
                "\t\thealth_interval {}\n",
                secs(policy.health_interval_secs)
            ));
            out.push_str(&format!(
                "\t\thealth_timeout {}\n",
                secs(policy.health_timeout_secs)
            ));
            out.push_str("\t\thealth_status 2xx\n");
        }
        out.push_str(&format!("\t\tmax_fails {}\n", policy.max_fails));
        out.push_str(&format!(
            "\t\tfail_duration {}\n",
            secs(policy.fail_duration_secs)
        ));
        out.push_str("\t\tunhealthy_status 500 502 503 504\n");
        out.push_str("\t\tflush_interval -1\n");
        out.push_str("\t\ttransport http {\n");
        out.push_str(&format!(
            "\t\t\tdial_timeout {}\n",
            secs(policy.dial_timeout_secs)
        ));
        out.push_str(&format!(
            "\t\t\tresponse_header_timeout {}\n",
            secs(policy.response_header_timeout_secs)
        ));
        out.push_str(&format!(
            "\t\t\tkeepalive {}\n",
            secs(policy.keepalive_secs)
        ));
        out.push_str("\t\t}\n");
        out.push_str("\t}\n");
        out.push_str("}\n\n");
    }
    out
}

#[path = "caddy_validate.rs"]
mod validate;

pub(crate) use validate::site_blocks;
pub use validate::validate_caddyfile_ha;
