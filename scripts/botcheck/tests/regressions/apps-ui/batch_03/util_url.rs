//! Minimal URL parser and token-stripping helper for login handoff tests.

use crate::apps_ui::batch_03::folder_root::util::{parse_query_pairs, serialize_query_pairs};

// ── minimal URL ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub scheme: String,
    pub username: String,
    pub password: String,
    pub hostname: String,
    pub port: String,
    pub pathname: String,
    pub search: String,
    pub hash: String,
    pub origin: String,
    pub href: String,
}

impl Url {
    pub fn parse(raw: &str, base: Option<&Url>) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty url".to_string());
        }
        let (scheme, rest) = if let Some(index) = scheme_end(trimmed) {
            (trimmed[..index].to_ascii_lowercase(), &trimmed[index + 1..])
        } else if let Some(stripped) = trimmed.strip_prefix("//") {
            let scheme = base
                .map(|value| value.scheme.trim_end_matches(':').to_string())
                .ok_or_else(|| "relative url without base".to_string())?;
            return Self::from_authority(&scheme, stripped);
        } else {
            let parent = base.ok_or_else(|| "relative url without base".to_string())?;
            return Self::resolve_relative(parent, trimmed);
        };
        if scheme == "http" || scheme == "https" {
            if let Some(after) = rest.strip_prefix("//") {
                return Self::from_authority(&scheme, after);
            }
            return Err("missing authority".to_string());
        }
        // Non-special schemes (javascript:, data:, ...) keep an opaque path.
        let (without_hash, hash) = split_hash(rest);
        let (without_query, search) = split_search(without_hash);
        let pathname = if without_query.is_empty() {
            String::new()
        } else {
            without_query.to_string()
        };
        let href = format!("{scheme}:{pathname}{search}{hash}");
        Ok(Self {
            scheme,
            username: String::new(),
            password: String::new(),
            hostname: String::new(),
            port: String::new(),
            pathname,
            search: search.to_string(),
            hash: hash.to_string(),
            origin: "null".to_string(),
            href,
        })
    }

    fn from_authority(scheme: &str, rest: &str) -> Result<Self, String> {
        let (without_hash, hash) = split_hash(rest);
        let (without_query, search) = split_search(without_hash);
        let slash = without_query.find('/');
        let (authority, pathname) = match slash {
            Some(index) => (&without_query[..index], &without_query[index..]),
            None => (without_query, "/"),
        };
        let (userinfo, host_port) = match authority.rfind('@') {
            Some(index) => (Some(&authority[..index]), &authority[index + 1..]),
            None => (None, authority),
        };
        let (username, password) = match userinfo {
            Some(info) => match info.find(':') {
                Some(index) => (info[..index].to_string(), info[index + 1..].to_string()),
                None => (info.to_string(), String::new()),
            },
            None => (String::new(), String::new()),
        };
        let (hostname, port) = match host_port.rfind(':') {
            Some(index) if !host_port.contains(']') => {
                (host_port[..index].to_string(), host_port[index + 1..].to_string())
            }
            _ => (host_port.to_string(), String::new()),
        };
        if hostname.is_empty() {
            return Err("empty host".to_string());
        }
        let hostname = hostname.to_ascii_lowercase();
        let pathname = if pathname.is_empty() {
            "/".to_string()
        } else {
            pathname.to_string()
        };
        Ok(Self::assemble(
            scheme,
            &username,
            &password,
            &hostname,
            &port,
            &pathname,
            search,
            hash,
        ))
    }

    fn resolve_relative(parent: &Url, raw: &str) -> Result<Self, String> {
        if raw.starts_with('/') {
            let (without_hash, hash) = split_hash(raw);
            let (without_query, search) = split_search(without_hash);
            return Ok(Self::assemble(
                parent.scheme.trim_end_matches(':'),
                &parent.username,
                &parent.password,
                &parent.hostname,
                &parent.port,
                without_query,
                search,
                hash,
            ));
        }
        let (without_hash, hash) = split_hash(raw);
        let (without_query, search) = split_search(without_hash);
        let base_path = &parent.pathname;
        let directory = match base_path.rfind('/') {
            Some(index) => &base_path[..=index],
            None => "/",
        };
        let pathname = format!("{directory}{without_query}");
        Ok(Self::assemble(
            parent.scheme.trim_end_matches(':'),
            &parent.username,
            &parent.password,
            &parent.hostname,
            &parent.port,
            &pathname,
            search,
            hash,
        ))
    }

    fn assemble(
        scheme: &str,
        username: &str,
        password: &str,
        hostname: &str,
        port: &str,
        pathname: &str,
        search: &str,
        hash: &str,
    ) -> Self {
        let default_port = (scheme == "http" && port == "80") || (scheme == "https" && port == "443");
        let port_suffix = if port.is_empty() || default_port {
            String::new()
        } else {
            format!(":{port}")
        };
        let authority_host = format!("{hostname}{port_suffix}");
        let userinfo = if username.is_empty() && password.is_empty() {
            String::new()
        } else if password.is_empty() {
            format!("{username}@")
        } else {
            format!("{username}:{password}@")
        };
        let origin = format!("{scheme}://{authority_host}");
        let href = format!("{origin}{pathname}{search}{hash}");
        let href = if userinfo.is_empty() {
            href
        } else {
            format!("{scheme}://{userinfo}{authority_host}{pathname}{search}{hash}")
        };
        Self {
            scheme: format!("{scheme}:"),
            username: username.to_string(),
            password: password.to_string(),
            hostname: hostname.to_string(),
            port: if default_port {
                String::new()
            } else {
                port.to_string()
            },
            pathname: pathname.to_string(),
            search: search.to_string(),
            hash: hash.to_string(),
            origin,
            href,
        }
    }

    pub fn with_search_and_hash(&self, search: &str, hash: &str) -> Self {
        let mut next = self.clone();
        next.search = search.to_string();
        next.hash = hash.to_string();
        let scheme = next.scheme.trim_end_matches(':');
        let userinfo = if next.username.is_empty() && next.password.is_empty() {
            String::new()
        } else if next.password.is_empty() {
            format!("{}@", next.username)
        } else {
            format!("{}:{}@", next.username, next.password)
        };
        let port_suffix = if next.port.is_empty() {
            String::new()
        } else {
            format!(":{}", next.port)
        };
        next.href = format!(
            "{scheme}://{userinfo}{}{port_suffix}{}{}{}",
            next.hostname, next.pathname, next.search, next.hash
        );
        next
    }
}

fn scheme_end(input: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    let mut index = 1;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b':' {
            return Some(index);
        }
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')) {
            return None;
        }
        index += 1;
    }
    None
}

fn split_hash(input: &str) -> (&str, &str) {
    match input.find('#') {
        Some(index) => (&input[..index], &input[index..]),
        None => (input, ""),
    }
}

fn split_search(input: &str) -> (&str, &str) {
    match input.find('?') {
        Some(index) => (&input[..index], &input[index..]),
        None => (input, ""),
    }
}

/// Removes the configured token-bearing keys from a URL's query and, when the
/// fragment carries any of them, from the fragment too. Mirrors
/// `gbSsoDirectDestination` / `URLSearchParams` deletion.
pub fn strip_token_params(url: &Url, keys: &[&str]) -> Url {
    let mut query = parse_query_pairs(&url.search);
    query.retain(|(key, _)| !keys.contains(&key.as_str()));
    let search_string = serialize_query_pairs(&query);
    let search = if search_string.is_empty() {
        String::new()
    } else {
        format!("?{search_string}")
    };

    let hash_body = url.hash.strip_prefix('#').unwrap_or(url.hash.as_str());
    let mut hash = url.hash.clone();
    let has_token_key = keys.iter().any(|key| {
        let pattern = format!("(^|&){key}=");
        regex::Regex::new(&pattern)
            .map(|re| re.is_match(hash_body))
            .unwrap_or(false)
    });
    if !hash_body.is_empty() && has_token_key {
        let mut fragment = parse_query_pairs(hash_body);
        fragment.retain(|(key, _)| !keys.contains(&key.as_str()));
        let fragment_string = serialize_query_pairs(&fragment);
        hash = if fragment_string.is_empty() {
            String::new()
        } else {
            format!("#{fragment_string}")
        };
    }
    url.with_search_and_hash(&search, &hash)
}
