//! Rust port of the origin/inline-source logic in
//! `botui/ui/suite/chat/modules/73_app_frame.js`.
//!
//! `botui/tests/app_frame_source.test.js` executes the browser module in a VM
//! with stub `URL`/`document`. The decisions only depend on URL parsing, so
//! this module implements the same `loopbackHost`, `desktopAssetOrigin`,
//! `prefersInline` and `frameSource` rules on top of std string parsing. The
//! test pairs these fixtures with source checks that the real module still
//! exports the same API.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub path: String,
    pub query: Option<String>,
    pub hash: Option<String>,
}

pub fn parse_url(input: &str) -> Option<ParsedUrl> {
    let scheme_end = input.find("://")?;
    if scheme_end == 0 {
        return None;
    }
    let scheme = input[..scheme_end].to_ascii_lowercase();
    let rest = &input[scheme_end + 3..];
    let (before_hash, hash) = match rest.find('#') {
        Some(index) => (&rest[..index], Some(rest[index + 1..].to_string())),
        None => (rest, None),
    };
    let (before_query, query) = match before_hash.find('?') {
        Some(index) => (
            &before_hash[..index],
            Some(before_hash[index + 1..].to_string()),
        ),
        None => (before_hash, None),
    };
    let (authority, path) = match before_query.find('/') {
        Some(index) => (&before_query[..index], before_query[index..].to_string()),
        None => (before_query, "/".to_string()),
    };
    if authority.is_empty() {
        return None;
    }
    let host_raw = if authority.starts_with('[') {
        match authority.find(']') {
            Some(end) => &authority[..=end],
            None => return None,
        }
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if host_raw.is_empty() {
        return None;
    }
    Some(ParsedUrl {
        scheme,
        host: host_raw.to_ascii_lowercase(),
        path,
        query,
        hash,
    })
}

pub fn desktop_asset_origin(value: &str) -> bool {
    let Some(url) = parse_url(value) else {
        return false;
    };
    matches!(url.scheme.as_str(), "tauri" | "asset" | "file" | "about")
        || url.host == "tauri.localhost"
        || url.host == "asset.localhost"
}

pub fn loopback_host(value: &str) -> bool {
    let Some(url) = parse_url(value) else {
        return false;
    };
    if url.scheme != "http" && url.scheme != "https" {
        return false;
    }
    matches!(
        url.host.as_str(),
        "127.0.0.1" | "localhost" | "::1" | "[::1]" | "0.0.0.0"
    )
}

pub fn server_origin(configured: Option<&str>) -> String {
    let base = match configured {
        Some(value) if !value.is_empty() => value,
        _ => "http://127.0.0.1:8080",
    };
    base.trim_end_matches('/').to_string()
}

pub fn rewrite_to_server_origin(value: &str, configured: Option<&str>) -> String {
    let Some(url) = parse_url(value) else {
        return value.to_string();
    };
    let mut rewritten = server_origin(configured);
    rewritten.push_str(&url.path);
    if let Some(query) = url.query {
        rewritten.push('?');
        rewritten.push_str(&query);
    }
    if let Some(hash) = url.hash {
        rewritten.push('#');
        rewritten.push_str(&hash);
    }
    rewritten
}

#[derive(Debug, Clone)]
pub struct Payload<'a> {
    pub url: &'a str,
    pub html_base64: Option<&'a str>,
}

pub fn prefers_inline(payload: Option<&Payload<'_>>, page_href: &str) -> bool {
    let Some(payload) = payload else {
        return false;
    };
    if payload.url.is_empty() || !loopback_host(payload.url) {
        return false;
    }
    if desktop_asset_origin(page_href) {
        return payload
            .html_base64
            .map(|value| !value.is_empty())
            .unwrap_or(false);
    }
    !loopback_host(page_href)
}

pub fn frame_source(
    payload: Option<&Payload<'_>>,
    page_href: &str,
    configured: Option<&str>,
) -> Option<String> {
    let payload = payload?;
    if payload.url.is_empty() {
        return None;
    }
    if prefers_inline(Some(payload), page_href) {
        return None;
    }
    if desktop_asset_origin(page_href) && loopback_host(payload.url) {
        return Some(rewrite_to_server_origin(payload.url, configured));
    }
    Some(payload.url.to_string())
}
