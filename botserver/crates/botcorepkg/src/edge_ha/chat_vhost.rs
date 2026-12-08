//! The chat vhost template (#3162): one public host, two upstreams.
//!
//! A chat host serves the suite UI (pages, static assets, the chat shell) and
//! the botserver API. `/api/*` and the WebSocket paths belong to botserver;
//! everything else is the UI. The two probe paths are botserver's as well, and
//! that is the trap: a vhost that forgets them answers `404` on the public
//! `/ready` while the process itself answers it in milliseconds, because the
//! request lands on the static UI server instead of botserver.
//!
//! [`render_chat_vhost`] renders the committed template
//! `testdata/edge/chat-vhost.caddy` byte-for-byte, so the file is generated
//! rather than hand-written and cannot drift from the renderer. The HA Caddyfile
//! renders the same split with the full HA policy (active probe, passive
//! ejection, keep-alive) in `render_caddyfile_ha`; this file is the minimal
//! single-host form a deployment that serves the chat host from its own proxy
//! needs, and the shape the structural gate checks.

use crate::infra_defaults::{InfraDefaults, ServiceRole};
use crate::proxy_config::ProxyUpstreams;

use super::caddy::{
    common_snippet, pool_for, secs, tls_directive, CHAT_BOTSERVER_NOTE, CHAT_MATCHER,
    CHAT_MATCHER_LINE, CHAT_UI_NOTE,
};
use super::{CaddyHa, ReplicaSet};

/// Header of the generated template, kept in the file so an operator who opens
/// it knows what the split is for — and that editing it by hand is pointless.
const HEADER: &str = "\
# Chat vhost template (#3164) — one public host, two upstreams.
#
# Why this file exists: a chat host serves the suite UI (pages, static assets,
# the chat shell) *and* the botserver API. `/api/*` and the WebSocket paths are
# botserver's; everything else is the UI. The two probe paths are botserver's as
# well, and that is the trap: a vhost that forgets them answers `404` on the
# public `/ready` while the process itself answers it in milliseconds, because
# the request lands on the static UI server instead of botserver (#3162).
#
# This is the shape a rendered vhost must emit. `scripts/check_edge_configs.py`
# gates these bytes, so a future template that drops `/ready` or `/health` fails
# the build instead of being rediscovered on a host.
";

/// Render the single-host chat vhost template, or `None` when the tenant has no
/// chat host or no address for one of the two sides.
#[must_use]
pub fn render_chat_vhost(
    defaults: &InfraDefaults,
    upstreams: ProxyUpstreams,
    replicas: &ReplicaSet,
    policy: &CaddyHa,
) -> Option<String> {
    let host = defaults.host(ServiceRole::Chat)?;
    let ui = pool_for(defaults, replicas, ServiceRole::Chat, upstreams.botui)?;
    let botserver = pool_for(defaults, replicas, ServiceRole::System, upstreams.botserver)?;

    let mut out = String::new();
    out.push_str(HEADER);
    out.push_str("{\n\tadmin off\n}\n\n");
    out.push_str(&common_snippet());
    out.push('\n');
    out.push_str(&format!("{} {{\n", host.fqdn(&defaults.platform_domain)));
    out.push_str("\timport common\n");
    out.push_str(tls_directive(defaults.tls_mode));
    out.push_str("\trequest_body {\n");
    out.push_str(&format!("\t\tmax_size {}MB\n", policy.max_body_mb));
    out.push_str("\t}\n");

    out.push('\t');
    out.push_str(CHAT_BOTSERVER_NOTE);
    out.push('\n');
    out.push('\t');
    out.push_str(CHAT_MATCHER_LINE);
    out.push('\n');
    out.push_str(&format!("\thandle {CHAT_MATCHER} {{\n"));
    pool(&mut out, &botserver, policy);
    out.push_str("\t}\n");

    out.push('\t');
    out.push_str(CHAT_UI_NOTE);
    out.push('\n');
    out.push_str("\thandle {\n");
    pool(&mut out, &ui, policy);
    out.push_str("\t}\n");
    out.push_str("}\n");
    Some(out)
}

/// The minimal policy of the template: failover, retry and streaming. The HA
/// Caddyfile adds the active probe, passive ejection and keep-alive on top.
fn pool(out: &mut String, pool: &[String], policy: &CaddyHa) {
    out.push_str(&format!("\t\treverse_proxy {} {{\n", pool.join(" ")));
    out.push_str("\t\t\tlb_policy first\n");
    out.push_str(&format!(
        "\t\t\tlb_try_duration {}\n",
        secs(policy.try_duration_secs)
    ));
    out.push_str(&format!(
        "\t\t\tlb_try_interval {}ms\n",
        policy.try_interval_ms
    ));
    out.push_str("\t\t\tflush_interval -1\n");
    out.push_str("\t\t\ttransport http {\n");
    out.push_str(&format!(
        "\t\t\t\tdial_timeout {}\n",
        secs(policy.dial_timeout_secs)
    ));
    out.push_str(&format!(
        "\t\t\t\tresponse_header_timeout {}\n",
        secs(policy.response_header_timeout_secs)
    ));
    out.push_str("\t\t\t}\n");
    out.push_str("\t\t}\n");
}
