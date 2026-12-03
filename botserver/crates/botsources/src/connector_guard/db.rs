//! Database connector targets: the type's own port, a global host and a guarded
//! TCP connect that cannot be used as an internal port scanner (#3177).

use super::{expected_db_port, ProbeFailure, TargetRejection};
use botsecurity_core::validation::is_blocked_address;
use serde_json::Value;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};

/// Operator escape hatch for database probes against a named internal host
/// (comma separated, case-insensitive). Empty by default: without it a
/// non-global database target is refused.
pub const DB_PROBE_ALLOWLIST_ENV: &str = "BOTSOURCES_DB_PROBE_ALLOWLIST";

/// A database connector target after port/type validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbTarget {
    host: String,
    port: u16,
}

impl DbTarget {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

/// Normalises a database host and rejects an inline `host:port`, a URL or
/// userinfo smuggled into the value. IPv6 literals lose their brackets.
fn normalise_db_host(raw: &str) -> Result<String, TargetRejection> {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return match inner.parse::<Ipv6Addr>() {
            Ok(_) => Ok(inner.to_string()),
            Err(_) => Err(TargetRejection::InvalidTarget),
        };
    }
    if trimmed.parse::<Ipv6Addr>().is_ok() {
        return Ok(trimmed.to_string());
    }
    if trimmed.contains(':') || trimmed.contains('/') || trimmed.contains('@') {
        return Err(TargetRejection::InvalidTarget);
    }
    Ok(trimmed.to_string())
}

/// Parses a database connector target out of the raw auth config JSON.
///
/// The port must be exactly the type's own port (mysql 3306, postgres 5432) and
/// the host is required — there is no implicit `localhost` fallback.
pub fn db_target(connector_type: &str, auth: &Value) -> Result<DbTarget, TargetRejection> {
    let expected = expected_db_port(connector_type).ok_or(TargetRejection::InvalidTarget)?;
    let host = auth
        .get("host")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .ok_or(TargetRejection::InvalidTarget)?;
    let host = normalise_db_host(host)?;
    let port = match auth.get("port") {
        None | Some(Value::Null) => expected,
        Some(Value::String(raw)) if raw.trim().is_empty() => expected,
        Some(Value::String(raw)) => raw
            .trim()
            .parse::<u16>()
            .map_err(|_| TargetRejection::UnexpectedPort)?,
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .ok_or(TargetRejection::UnexpectedPort)?,
        Some(_) => return Err(TargetRejection::UnexpectedPort),
    };
    if port != expected {
        return Err(TargetRejection::UnexpectedPort);
    }
    Ok(DbTarget { host, port })
}

/// The operator allowlist of database hosts allowed to be non-global.
pub fn db_probe_allowlist() -> Vec<String> {
    match std::env::var(DB_PROBE_ALLOWLIST_ENV) {
        Ok(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_ascii_lowercase)
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn is_allowlisted(host: &str, allowlist: &[String]) -> bool {
    allowlist
        .iter()
        .any(|entry| entry.eq_ignore_ascii_case(host))
}

/// Host shape for the shared policy: `https://<host>/` so scheme, credentials,
/// blocked host names, literal addresses and obfuscated IPv4 are all checked by
/// the one implementation. The connector port is not part of this URL: a
/// database port (5432) is deliberately in the shared guard's blocked list.
fn host_probe_url(host: &str) -> String {
    match host.parse::<Ipv6Addr>() {
        Ok(_) => format!("https://[{host}]/"),
        Err(_) => format!("https://{host}/"),
    }
}

/// Validates a database target without resolving it: the port must match the
/// connector type and the host must be global (or explicitly allowlisted by the
/// operator).
pub fn validate_db_target(
    connector_type: &str,
    target: &DbTarget,
    allowlist: &[String],
) -> Result<(), TargetRejection> {
    let expected = expected_db_port(connector_type).ok_or(TargetRejection::InvalidTarget)?;
    if target.port != expected {
        return Err(TargetRejection::UnexpectedPort);
    }
    if is_allowlisted(&target.host, allowlist) {
        return Ok(());
    }
    super::urls::validate_http_target(&host_probe_url(&target.host)).map(|_| ())
}

async fn resolve_db_host(host: &str, port: u16) -> Result<Vec<IpAddr>, TargetRejection> {
    if let Ok(addr) = host.parse::<IpAddr>() {
        return Ok(vec![addr]);
    }
    match tokio::net::lookup_host((host, port)).await {
        Ok(found) => {
            let addresses: Vec<IpAddr> = found.map(|socket| socket.ip()).collect();
            if addresses.is_empty() {
                log::warn!("connector db probe refused: the host resolved to no address");
                Err(TargetRejection::Unresolvable)
            } else {
                Ok(addresses)
            }
        }
        Err(_) => {
            log::warn!("connector db probe refused: resolution failed");
            Err(TargetRejection::Unresolvable)
        }
    }
}

/// Guarded TCP connect for a database probe.
///
/// Order matters: the policy check and the address resolution both run before
/// any socket exists, every resolved answer must be global, and the peer is
/// re-checked after connect so a resolver that changed its answer between the
/// lookup and the connection (DNS rebinding) cannot produce a probe.
pub async fn probe_db_target(
    connector_type: &str,
    target: &DbTarget,
    allowlist: &[String],
) -> Result<(), ProbeFailure> {
    validate_db_target(connector_type, target, allowlist).map_err(ProbeFailure::Refused)?;
    let allowlisted = is_allowlisted(&target.host, allowlist);
    let addresses = resolve_db_host(&target.host, target.port)
        .await
        .map_err(ProbeFailure::Refused)?;

    if !allowlisted {
        for address in &addresses {
            if is_blocked_address(*address) {
                log::warn!(
                    "connector db probe refused: the host resolves to a non-global address ({})",
                    address
                );
                return Err(ProbeFailure::Refused(TargetRejection::NonGlobalAddress));
            }
        }
    }

    for address in addresses {
        let socket = SocketAddr::new(address, target.port);
        match tokio::net::TcpStream::connect(socket).await {
            Ok(stream) => {
                let peer_is_global = match stream.peer_addr() {
                    Ok(peer) => !is_blocked_address(peer.ip()),
                    // A connected socket with no peer address cannot be proven
                    // global: treat it as a rebinding attempt.
                    Err(_) => false,
                };
                if !allowlisted && !peer_is_global {
                    log::warn!("connector db probe refused: the connected peer is non-global");
                    return Err(ProbeFailure::Refused(TargetRejection::NonGlobalAddress));
                }
                return Ok(());
            }
            Err(error) => {
                log::warn!("connector db probe connect failed: {error}");
            }
        }
    }

    Err(ProbeFailure::Failed)
}
