//! LiveKit (meet) HA rendering and readiness (#3164).
//!
//! `meet_config::render_meet_config` renders the single-node server of #3110:
//! the bind addresses, the RTC ports, the `keys` block and the log level.
//! Without Redis, every media node keeps its own room table, so a participant
//! routed to the wrong node joins an empty room and a node restart ends rooms
//! the cluster cannot rebuild.
//!
//! [`render_meet_config_ha`] adds the missing coordination stanza:
//!
//! ```yaml
//! redis:
//!   address: "cache:6379"
//!   db: 0
//! ```
//!
//! The address is passed in: nothing in this module reads `std::env`, so the
//! coordination endpoint cannot drift with the shell of whichever process
//! rendered the file. The caller reads it from Vault `secret/gbo/meet`.
//!
//! The readiness signal is [`MEET_READY_PATH`] on the HTTP/TLS listener, which
//! is already what the component's `check_cmd` probes
//! (`installer_regs/register_directory.rs`: `curl -f -k https://localhost:7880`).
//! A load balancer or an orchestrator must probe the same URL: a node that has
//! started but cannot reach Redis refuses to run, so a `200` on `/` means the
//! node is coordinated too.

use crate::meet_config::{render_meet_config, MeetConfigInputs, GENERATED_MARKER, HTTP_PORT};

use super::{violations_result, Violation};


/// Path of the readiness probe on the media node's HTTP listener.
pub const MEET_READY_PATH: &str = "/";
/// Status the readiness probe must return.
pub const MEET_READY_STATUS: u16 = 200;

/// Coordination inputs of a media cluster.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MeetHa {
    /// `host:port` of the Redis that coordinates rooms across nodes. `None`
    /// keeps the single-node configuration of #3110.
    pub redis_address: Option<String>,
    /// Redis database index (rooms of this tenant only).
    pub redis_db: u16,
    /// Region label, when the cluster spans regions.
    pub region: Option<String>,
}

impl MeetHa {
    /// A cluster coordinated through `address`.
    #[must_use]
    pub fn coordinated(address: &str) -> Self {
        Self {
            redis_address: Some(address.trim().to_string()),
            redis_db: 0,
            region: None,
        }
    }
}

/// Quote one YAML scalar so a generated address never changes the document
/// shape. Mirrors the quoting `meet_config` uses for the `keys` block.
fn scalar(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\x{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The coordination block, empty when the tenant runs a single media node.
fn ha_block(ha: &MeetHa) -> String {
    let mut block = String::new();
    let address = ha.redis_address.as_deref().map(str::trim).unwrap_or("");
    if !address.is_empty() {
        block.push_str("# Edge HA (#3164): rooms are known on every node, so a participant\n");
        block.push_str("# that lands on another node joins the same room, and a node restart\n");
        block.push_str("# ends only its own rooms. The address is configuration: the caller\n");
        block.push_str("# resolves it (Vault secret/gbo/meet) and this file never invents one.\n");
        block.push_str("redis:\n");
        block.push_str(&format!("  address: {}\n", scalar(address)));
        block.push_str(&format!("  db: {}\n", ha.redis_db));
    }
    if let Some(region) = ha.region.as_deref().map(str::trim) {
        if !region.is_empty() {
            block.push_str(&format!("region: {}\n", scalar(region)));
        }
    }
    block
}

/// Render the tenant configuration with cluster coordination.
#[must_use]
pub fn render_meet_config_ha(inputs: &MeetConfigInputs, ha: &MeetHa) -> String {
    let base = render_meet_config(inputs);
    let block = ha_block(ha);
    if block.is_empty() {
        return base;
    }
    match base.find("logging:\n") {
        Some(at) => format!("{}{}{}", &base[..at], block, &base[at..]),
        // A renderer change that drops `logging:` must not silently drop the
        // coordination stanza; append it and let the guard below fail closed.
        None => format!("{base}\n{block}"),
    }
}

/// `https://<host>:<port>/` (or `http://`) — the URL a probe must request.
#[must_use]
pub fn probe_url(host: &str, port: u16, tls: bool) -> String {
    let address = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let scheme = if tls { "https" } else { "http" };
    format!("{scheme}://{address}:{port}{MEET_READY_PATH}")
}

/// One `key:` at column zero, counted.
fn top_level_occurrences(config: &str, key: &str) -> usize {
    let header = format!("{key}:");
    config
        .lines()
        .filter(|line| line.starts_with(header.as_str()))
        .count()
}

/// `value` of a nested `key:` inside a top-level section.
fn nested_value<'a>(config: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let header = format!("{section}:");
    let prefix = format!("{key}:");
    let mut inside = false;
    for line in config.lines() {
        if !inside {
            if line == header {
                inside = true;
            }
            continue;
        }
        if line.is_empty() || line.starts_with(' ') || line.starts_with('\t') {
            if let Some(value) = line.trim().strip_prefix(prefix.as_str()) {
                return Some(value.trim());
            }
            continue;
        }
        inside = false;
    }
    None
}

/// Structural guard for a rendered HA configuration.
pub fn validate_meet_ha(config: &str) -> Result<(), String> {
    violations_result(meet_violations(config))
}

/// Every broken rule, with the stanza it is about.
pub(crate) fn meet_violations(config: &str) -> Vec<Violation> {
    let mut errors: Vec<Violation> = Vec::new();
    if !config.starts_with(GENERATED_MARKER) {
        errors.push(Violation::file(format!(
            "config does not start with '{GENERATED_MARKER}'"
        )));
    }
    if top_level_occurrences(config, "port") != 1 {
        errors.push(Violation::file(
            "config must carry exactly one `port:`".to_string(),
        ));
    }
    if !config.contains(&format!("port: {HTTP_PORT}\n")) {
        errors.push(Violation::about("port", format!("`port:` must be {HTTP_PORT}")));
    }
    if top_level_occurrences(config, "keys") != 1 {
        errors.push(Violation::about(
            "keys",
            "config must carry exactly one `keys:` block",
        ));
    }
    match top_level_occurrences(config, "redis") {
        0 => {}
        1 => {
            if !config.contains("redis:\n") {
                errors.push(Violation::about("redis", "`redis:` must open a block"));
            }
            match nested_value(config, "redis", "address") {
                Some(value) if !value.trim_matches('"').trim().is_empty() => {}
                _ => errors.push(Violation::about("redis", "`redis:` has no address")),
            }
            let redis_at = config.find("redis:\n").unwrap_or(usize::MAX);
            let logging_at = config.find("logging:\n").unwrap_or(usize::MAX);
            if redis_at > logging_at {
                errors.push(Violation::about(
                    "redis",
                    "`redis:` must precede `logging:`",
                ));
            }
        }
        _ => errors.push(Violation::about(
            "redis",
            "config carries more than one `redis:` block",
        )),
    }
    if config.contains("CHANGEME") || config.contains("TODO") {
        errors.push(Violation::file("config carries a placeholder"));
    }
    errors
}

