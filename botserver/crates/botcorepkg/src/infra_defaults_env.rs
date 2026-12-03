//! `infra_defaults_env` — environment/address helpers for [`super::InfraDefaults`].
//!
//! Split from `infra_defaults.rs` to keep both files small; nothing here embeds a
//! tenant value, it only reads configuration and derives the subnet mask.

use std::net::IpAddr;

pub const DEFAULT_DNS_BIND: &str = "127.0.0.1";

pub(crate) fn env_string(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
}

pub(crate) fn env_list(name: &str) -> Vec<String> {
    let Some(raw) = env_string(name) else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for token in raw.split(|c: char| c == ',' || c.is_whitespace()) {
        let token = token.trim();
        if !token.is_empty() && !values.iter().any(|seen| seen == token) {
            values.push(token.to_string());
        }
    }
    values
}

pub(crate) fn is_off(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "off" | "no"
    )
}

pub(crate) fn is_wildcard(address: &str) -> bool {
    matches!(address.trim(), "0.0.0.0" | "::" | "*" | "[::]")
}

/// Address an A record may publish. A wildcard listener is not a routable
/// address, so it falls back to loopback for single-host installs.
pub(crate) fn record_address(bind: &str) -> String {
    if is_wildcard(bind) {
        DEFAULT_DNS_BIND.to_string()
    } else {
        bind.trim().to_string()
    }
}

/// Lower-case the domain and drop a trailing dot / scheme noise.
pub(crate) fn normalise_domain(domain: &str) -> String {
    let raw = domain.trim().to_ascii_lowercase();
    // Strip the scheme and the path FIRST: "https://example.org./" ends with a
    // slash, so trimming the dot before that left the final domain as
    // "example.org." and every generated zone/SAN carried the stray dot.
    raw.strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .unwrap_or(&raw)
        .trim_end_matches('/')
        .trim_end_matches('.')
        .to_string()
}

/// Subnet that may query the resolver, derived from the bind address. A
/// loopback listener allows loopback; a private listener allows its RFC 1918
/// class; anything else is restricted to the address itself.
pub(crate) fn default_subnet_for(bind: &str) -> String {
    let address = bind.trim().trim_matches(|c| c == '[' || c == ']');
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => {
            if v4.is_loopback() {
                "127.0.0.0/8".to_string()
            } else if v4.is_unspecified() {
                "127.0.0.0/8".to_string()
            } else {
                let octets = v4.octets();
                match octets {
                    [10, ..] => "10.0.0.0/8".to_string(),
                    [172, second, ..] if (16..=31).contains(&second) => {
                        "172.16.0.0/12".to_string()
                    }
                    [192, 168, ..] => "192.168.0.0/16".to_string(),
                    _ => format!("{v4}/32"),
                }
            }
        }
        Ok(IpAddr::V6(v6)) => {
            if v6.is_loopback() {
                "::1/128".to_string()
            } else if v6.is_unique_local() {
                "fc00::/7".to_string()
            } else {
                format!("{v6}/128")
            }
        }
        Err(_) => "127.0.0.0/8".to_string(),
    }
}

/// Upstream resolvers from `/etc/resolv.conf`, skipping the resolver itself
/// (forwarding to our own listener would loop) and loopback duplicates.
pub(crate) fn system_forwarders(bind: &str) -> Vec<String> {
    let text = match std::fs::read_to_string("/etc/resolv.conf") {
        Ok(text) => text,
        Err(error) => {
            log::debug!("No /etc/resolv.conf for DNS forwarders: {error}");
            return Vec::new();
        }
    };
    let mut forwarders = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if !words.next().is_some_and(|word| word == "nameserver") {
            continue;
        }
        let Some(server) = words.next() else {
            continue;
        };
        if server == bind || server == "127.0.0.1" || server == "::1" {
            continue;
        }
        if !forwarders.iter().any(|seen| seen == server) {
            forwarders.push(server.to_string());
        }
    }
    forwarders
}
