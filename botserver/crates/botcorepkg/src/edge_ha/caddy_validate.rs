//! Structural guard for a rendered HA Caddyfile (#3164).
//!
//! Split from `caddy.rs` (AGENTS.md file-size rule). It does not replace
//! `caddy validate` (which needs the binary); it catches the renderer mistakes
//! that would otherwise reach a container: an unbalanced block, a site without
//! an upstream, a multi-replica site without retry, or a `/login` published off
//! the login host.

use super::{ADMIN_MATCHER, AUTH_MATCHER};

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
    let mut errors: Vec<String> = Vec::new();
    // `{uri}` is a placeholder, not a block delimiter.
    let braces = text.replace("{uri}", "");
    if braces.matches('{').count() != braces.matches('}').count() {
        errors.push("unbalanced braces".to_string());
    }
    if !text.contains("\tadmin off\n") {
        errors.push("global block must keep `admin off`".to_string());
    }
    if !text.contains("grace_period") {
        errors.push("global block must set `grace_period`".to_string());
    }

    let sites = site_blocks(text);
    if sites.is_empty() {
        errors.push("no site block rendered".to_string());
    }
    let login_host = sites
        .iter()
        .find(|(host, _)| host.starts_with("login."))
        .map(|(host, _)| host.clone());

    for (host, lines) in &sites {
        let body = lines.join("\n");
        let mut proxy_lines = lines
            .iter()
            .filter(|line| line.trim_start().starts_with("reverse_proxy "));
        let proxy = proxy_lines.next();
        if proxy_lines.next().is_some() {
            errors.push(format!("{host} has more than one reverse_proxy"));
        }
        let pool = match proxy {
            Some(line) => upstream_tokens(line),
            None => {
                errors.push(format!("{host} has no reverse_proxy"));
                Vec::new()
            }
        };
        if pool.is_empty() {
            errors.push(format!("{host} has no upstream"));
        }
        for token in &pool {
            if token.contains("://") {
                errors.push(format!("{host} upstream {token} carries a scheme"));
            }
            if !token.contains(':') {
                errors.push(format!("{host} upstream {token} has no port"));
            }
        }
        if pool.len() > 1 {
            for required in ["lb_try_duration", "fail_duration", "max_fails"] {
                if !body.contains(required) {
                    errors.push(format!(
                        "{host} has {} replicas but no `{required}`",
                        pool.len()
                    ));
                }
            }
        }
        if !body.contains("flush_interval -1") {
            errors.push(format!("{host} does not flush streams"));
        }
        if body.contains(ADMIN_MATCHER) && !body.contains(&format!("respond {ADMIN_MATCHER} 403")) {
            errors.push(format!("{host} has the admin matcher but no 403"));
        }
        match &login_host {
            Some(login) if host.as_str() == login.as_str() => {
                if body.contains(&format!("redir {AUTH_MATCHER}")) {
                    errors.push("the login host must not redirect /login".to_string());
                }
            }
            Some(login) if !host.starts_with("mail-admin.") => {
                let expected = format!("redir {AUTH_MATCHER} https://{login}{{uri}} 308");
                if !body.contains(&expected) {
                    errors.push(format!("{host} does not redirect /login to {login}"));
                }
            }
            _ => {}
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
