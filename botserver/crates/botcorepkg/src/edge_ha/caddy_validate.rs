//! Structural guard for a rendered HA Caddyfile (#3164).
//!
//! Split from `caddy.rs` (AGENTS.md file-size rule). It does not replace
//! `caddy validate` (which needs the binary); it catches the renderer mistakes
//! that would otherwise reach a container: an unbalanced block, a site without
//! an upstream, a multi-replica site without retry, or a `/login` published off
//! the login host.
//!
//! Every finding carries the site it is about ([`Violation::subject`]), which is
//! what [`super::apply::EdgeRejected`] reports to the caller that refused to
//! replace the live file.

use crate::edge_ha::{violations_result, Violation};

use super::{ADMIN_MATCHER, AUTH_MATCHER, CHAT_MATCHER, CHAT_MATCHER_LINE};

/// Paths the chat vhost's botserver side must publish (`/ready` and `/health`
/// answer `404` from the static UI — the incident of #3162).
const CHAT_PATHS: [&str; 5] = ["/api/*", "/ws", "/ws/*", "/ready", "/health"];

/// `true` for the one site that serves two upstreams.
fn chat_host(host: &str) -> bool {
    host.starts_with("chat.")
}

/// Ports of a `reverse_proxy` line, sorted, so two pools can be compared
/// without caring about the member order.
fn pool_ports(line: &str) -> Vec<String> {
    let mut ports: Vec<String> = upstream_tokens(line)
        .iter()
        .map(|token| token.rsplit(':').next().unwrap_or(token).to_string())
        .collect();
    ports.sort_unstable();
    ports
}

/// Rules of the chat host's split: the matcher line, the two handles and the
/// fact that the two sides really differ.
fn check_chat_split(host: &str, lines: &[String], proxies: &[&String], errors: &mut Vec<Violation>) {
    match lines
        .iter()
        .find(|line| line.trim_start().starts_with(&format!("{CHAT_MATCHER} path ")))
    {
        Some(line) => {
            let declared: Vec<&str> = line
                .split_once("path ")
                .map(|(_, paths)| paths.split_whitespace().collect())
                .unwrap_or_default();
            for required in CHAT_PATHS {
                if !declared.contains(&required) {
                    errors.push(Violation::about(
                        host,
                        format!("{host} does not route {required} to botserver"),
                    ));
                }
            }
        }
        None => errors.push(Violation::about(
            host,
            format!("{host} serves two upstreams but names no botserver matcher"),
        )),
    }
    if !lines
        .iter()
        .any(|line| line.trim() == format!("handle {CHAT_MATCHER} {{"))
    {
        errors.push(Violation::about(
            host,
            format!("{host} has no `handle {CHAT_MATCHER} {{` for botserver"),
        ));
    }
    if !lines.iter().any(|line| line.trim() == "handle {") {
        errors.push(Violation::about(
            host,
            format!("{host} has no catch-all `handle {{` for the UI"),
        ));
    }
    if proxies.len() != 2 {
        errors.push(Violation::about(
            host,
            format!(
                "{host} must carry two reverse_proxy lines (botserver + UI), found {}",
                proxies.len()
            ),
        ));
    } else if pool_ports(proxies[0]) == pool_ports(proxies[1]) {
        errors.push(Violation::about(
            host,
            format!("{host} sends both the API and the UI to the same upstream"),
        ));
    }
    if !lines.iter().any(|line| line.trim() == CHAT_MATCHER_LINE) {
        errors.push(Violation::about(
            host,
            format!("{host} must publish `{CHAT_MATCHER_LINE}` verbatim"),
        ));
    }
}

/// Split a rendered file into site blocks (top-level `host {` … `}`): the host
/// header and the body lines under it.
pub(crate) fn site_blocks(text: &str) -> Vec<(String, Vec<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut sites: Vec<(String, Vec<String>)> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim_end();
        let starts_site = line.ends_with('{')
            && !line.starts_with('\t')
            && !line.starts_with(' ')
            && !line.starts_with('(')
            && line != "{";
        if !starts_site {
            index += 1;
            continue;
        }
        let host = line.trim_end_matches('{').trim().to_string();
        let mut body: Vec<String> = Vec::new();
        index += 1;
        while index < lines.len() && lines[index] != "}" {
            body.push(lines[index].to_string());
            index += 1;
        }
        sites.push((host, body));
        index += 1;
    }
    sites
}

/// `host:port` tokens of a `reverse_proxy` line.
fn upstream_tokens(line: &str) -> Vec<&str> {
    let rest = match line.trim().strip_prefix("reverse_proxy ") {
        Some(rest) => rest,
        None => return Vec::new(),
    };
    let rest = match rest.split_once('{') {
        Some((head, _)) => head,
        None => rest,
    };
    rest.split_whitespace().collect()
}

/// Validate a rendered HA Caddyfile. Every violation found is returned, joined
/// by `; `, so a caller sees all of them instead of only the first.
pub fn validate_caddyfile_ha(text: &str) -> Result<(), String> {
    violations_result(caddyfile_violations(text))
}

/// Every broken rule, with the site it is about.
pub(crate) fn caddyfile_violations(text: &str) -> Vec<Violation> {
    let mut errors: Vec<Violation> = Vec::new();
    // `{uri}` is a placeholder, not a block delimiter.
    let braces = text.replace("{uri}", "");
    if braces.matches('{').count() != braces.matches('}').count() {
        errors.push(Violation::file("unbalanced braces"));
    }
    if !text.contains("\tadmin off\n") {
        errors.push(Violation::file("global block must keep `admin off`"));
    }
    if !text.contains("grace_period") {
        errors.push(Violation::file("global block must set `grace_period`"));
    }

    let sites = site_blocks(text);
    if sites.is_empty() {
        errors.push(Violation::file("no site block rendered"));
    }
    let login_host = sites
        .iter()
        .find(|(host, _)| host.starts_with("login."))
        .map(|(host, _)| host.clone());

    for (host, lines) in &sites {
        let body = lines.join("\n");
        let proxies: Vec<&String> = lines
            .iter()
            .filter(|line| line.trim_start().starts_with("reverse_proxy "))
            .collect();
        let chat = chat_host(host);
        if chat {
            // #3162 — the chat host is the one site that serves two upstreams:
            // botserver behind a named matcher, the UI as the catch-all. Every
            // other site keeps exactly one pool.
            check_chat_split(host, lines, &proxies, &mut errors);
        } else if proxies.len() > 1 {
            errors.push(Violation::about(
                host,
                format!("{host} has more than one reverse_proxy"),
            ));
        }
        let pool = match proxies.first() {
            Some(line) => upstream_tokens(line),
            None => {
                errors.push(Violation::about(host, format!("{host} has no reverse_proxy")));
                Vec::new()
            }
        };
        if pool.is_empty() {
            errors.push(Violation::about(host, format!("{host} has no upstream")));
        }
        for token in proxies.iter().flat_map(|line| upstream_tokens(line)) {
            if token.contains("://") {
                errors.push(Violation::about(
                    host,
                    format!("{host} upstream {token} carries a scheme"),
                ));
            }
            if !token.contains(':') {
                errors.push(Violation::about(
                    host,
                    format!("{host} upstream {token} has no port"),
                ));
            }
        }
        if pool.len() > 1 {
            for required in ["lb_try_duration", "fail_duration", "max_fails"] {
                if !body.contains(required) {
                    errors.push(Violation::about(
                        host,
                        format!("{host} has {} replicas but no `{required}`", pool.len()),
                    ));
                }
            }
        }
        if !body.contains("flush_interval -1") {
            errors.push(Violation::about(
                host,
                format!("{host} does not flush streams"),
            ));
        }
        if body.contains(ADMIN_MATCHER) && !body.contains(&format!("respond {ADMIN_MATCHER} 403")) {
            errors.push(Violation::about(
                host,
                format!("{host} has the admin matcher but no 403"),
            ));
        }
        match &login_host {
            Some(login) if host.as_str() == login.as_str() => {
                if body.contains(&format!("redir {AUTH_MATCHER}")) {
                    errors.push(Violation::about(
                        login,
                        "the login host must not redirect /login".to_string(),
                    ));
                }
            }
            Some(login) if !host.starts_with("mail-admin.") => {
                let expected = format!("redir {AUTH_MATCHER} https://{login}{{uri}} 308");
                if !body.contains(&expected) {
                    errors.push(Violation::about(
                        host,
                        format!("{host} does not redirect /login to {login}"),
                    ));
                }
            }
            _ => {}
        }
    }

    errors
}

