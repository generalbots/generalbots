//! `proxy_sites::site_config` — structured, allowlisted per-project Caddy
//! directives for Vibe websites (#4519).
//!
//! A website project may carry a `site_config` object in its project payload
//! (`payload.site_config`). Only a fixed set of structured directives is
//! accepted — redirects, response headers, static-asset cache headers, a
//! custom error page and an SPA fallback. Every value is validated and then
//! rendered through fixed templates; raw Caddyfile syntax, newlines, braces
//! and unknown fields are rejected so a project can never inject directives
//! or escape the managed `{host} { ... }` block.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_REDIRECTS: usize = 128;
pub const MAX_HEADERS: usize = 64;
pub const MAX_CACHE_RULES: usize = 64;
const MAX_PATTERN_LEN: usize = 512;
const MAX_TARGET_LEN: usize = 1024;
const MAX_HEADER_NAME_LEN: usize = 128;
const MAX_HEADER_VALUE_LEN: usize = 2048;
const MAX_ERROR_PAGE_LEN: usize = 255;

fn default_redirect_status() -> u16 {
    301
}

/// One allowlisted redirect rendered as a named Caddy matcher + `redir`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteRedirect {
    /// Exact path (`/old`) or prefix wildcard (`/pt/*`).
    pub from: String,
    /// Literal target path or absolute `http(s)://` URL.
    pub to: String,
    /// HTTP redirect status (301/302/303/307/308).
    #[serde(default = "default_redirect_status")]
    pub status: u16,
    /// For a `/*` source, append the matched suffix before the target query.
    #[serde(default)]
    pub preserve_suffix: bool,
}

impl SiteRedirect {
    fn validate(&self) -> Result<(), String> {
        validate_path_pattern(&self.from, true, "redirect.from")?;
        if self.from == "/*" {
            return Err("redirect.from may not match every path".into());
        }
        validate_target(&self.to)?;
        if !matches!(self.status, 301 | 302 | 303 | 307 | 308) {
            return Err(format!(
                "redirect.status {} is not an allowed redirect status",
                self.status
            ));
        }
        if self.preserve_suffix {
            if !self.from.ends_with("/*") {
                return Err("redirect.preserve_suffix requires a `/*` from pattern".into());
            }
            if !self.to.starts_with('/') {
                return Err(
                    "redirect.preserve_suffix requires a root-relative target path".into(),
                );
            }
        }
        Ok(())
    }
}

/// A path-scoped static asset cache header rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteCacheRule {
    /// Path matcher, e.g. `/assets/*` (wildcard only as the last character).
    pub path: String,
    /// Value for the `Cache-Control` response header.
    pub cache_control: String,
}

impl SiteCacheRule {
    fn validate(&self) -> Result<(), String> {
        validate_path_pattern(&self.path, true, "cache.path")?;
        if self.path == "/*" {
            return Err("cache.path may not match every path".into());
        }
        validate_header_value("Cache-Control", &self.cache_control)
    }
}

/// Structured Caddy configuration for a website project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteConfig {
    #[serde(default)]
    pub redirects: Vec<SiteRedirect>,
    /// Response headers applied to every response of the site.
    #[serde(default, alias = "response_headers")]
    pub headers: BTreeMap<String, String>,
    /// Path (relative to the site root) served for 404 responses.
    #[serde(default, alias = "error_document", alias = "not_found")]
    pub error_page: Option<String>,
    /// Serve `index.html` for unknown static paths.
    #[serde(default, alias = "spa")]
    pub spa_fallback: bool,
    /// Long-lived `Cache-Control` rules for static asset paths.
    #[serde(default, alias = "cache_rules")]
    pub cache: Vec<SiteCacheRule>,
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            redirects: Vec::new(),
            headers: BTreeMap::new(),
            error_page: None,
            spa_fallback: false,
            cache: Vec::new(),
        }
    }
}

impl SiteConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.redirects.len() > MAX_REDIRECTS {
            return Err(format!(
                "site_config.redirects has {} entries; the limit is {MAX_REDIRECTS}",
                self.redirects.len()
            ));
        }
        for (index, redirect) in self.redirects.iter().enumerate() {
            redirect
                .validate()
                .map_err(|error| format!("site_config.redirects[{index}]: {error}"))?;
        }
        if self.headers.len() > MAX_HEADERS {
            return Err(format!(
                "site_config.headers has {} entries; the limit is {MAX_HEADERS}",
                self.headers.len()
            ));
        }
        for (name, value) in &self.headers {
            validate_header_name(name)?;
            validate_header_value(name, value)?;
        }
        if self.cache.len() > MAX_CACHE_RULES {
            return Err(format!(
                "site_config.cache has {} entries; the limit is {MAX_CACHE_RULES}",
                self.cache.len()
            ));
        }
        for (index, rule) in self.cache.iter().enumerate() {
            rule.validate()
                .map_err(|error| format!("site_config.cache[{index}]: {error}"))?;
        }
        if let Some(page) = &self.error_page {
            normalized_error_page(page)?;
        }
        Ok(())
    }
}

fn validate_path_pattern(value: &str, allow_wildcard: bool, label: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_PATTERN_LEN {
        return Err(format!(
            "{label} must be 1-{MAX_PATTERN_LEN} characters"
        ));
    }
    if !value.starts_with('/') {
        return Err(format!("{label} must start with '/'"));
    }
    if value.split('/').any(|segment| segment == "..") {
        return Err(format!("{label} may not contain '..' segments"));
    }
    let has_wildcard = value.contains('*');
    if has_wildcard {
        if !allow_wildcard
            || !value.ends_with("/*")
            || value.matches('*').count() != 1
            || value.len() <= 2
        {
            return Err(format!(
                "{label} may only use a trailing '/*' wildcard on a non-root path"
            ));
        }
    }
    let literal = value.trim_end_matches('*');
    for ch in literal.chars() {
        if !(ch.is_ascii_alphanumeric()
            || matches!(ch, '/' | '-' | '_' | '.' | '~' | '%' | ':' | '@' | '+' | ',' | '='))
        {
            return Err(format!(
                "{label} contains unsupported character '{ch}'"
            ));
        }
    }
    Ok(())
}

fn validate_relative_path_part(value: &str, label: &str) -> Result<(), String> {
    if value.split('/').any(|segment| segment == "..") {
        return Err(format!("{label} may not contain '..' segments"));
    }
    for ch in value.chars() {
        if !(ch.is_ascii_alphanumeric()
            || matches!(ch, '/' | '-' | '_' | '.' | '~' | '%' | ':' | '@' | '+' | ',' | '='))
        {
            return Err(format!(
                "{label} contains unsupported character '{ch}'"
            ));
        }
    }
    Ok(())
}

fn validate_query_part(value: &str) -> Result<(), String> {
    for ch in value.chars() {
        if !(ch.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '~' | '%' | '&' | '=' | '+' | ',' | ':' | '@' | '/'))
        {
            return Err(format!(
                "redirect target query contains unsupported character '{ch}'"
            ));
        }
    }
    Ok(())
}

fn validate_target(value: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_TARGET_LEN {
        return Err(format!(
            "redirect.to must be 1-{MAX_TARGET_LEN} characters"
        ));
    }
    if value.starts_with('/') {
        let mut parts = value.splitn(2, '?');
        let path = parts.next().unwrap_or("");
        validate_relative_path_part(path, "redirect.to")?;
        if let Some(query) = parts.next() {
            validate_query_part(query)?;
        }
        return Ok(());
    }
    let rest = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .ok_or_else(|| "redirect.to must start with '/' or http(s)://".to_string())?;
    let host_end = rest.find(|ch| ch == '/' || ch == '?').unwrap_or(rest.len());
    if host_end == 0 {
        return Err("redirect.to must include a host".into());
    }
    for ch in value.chars() {
        if !(ch.is_ascii_alphanumeric()
            || matches!(
                ch,
                ':' | '/' | '?' | '&' | '=' | '%' | '.' | '-' | '_' | '~' | '+' | ',' | '@' | '!' | '$'
            ))
        {
            return Err(format!(
                "redirect.to contains unsupported character '{ch}'"
            ));
        }
    }
    Ok(())
}

fn validate_header_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > MAX_HEADER_NAME_LEN {
        return Err(format!(
            "header name must be 1-{MAX_HEADER_NAME_LEN} characters"
        ));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("header name must not be empty".into());
    };
    if !first.is_ascii_alphanumeric()
        || !name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(format!("invalid header name '{name}'"));
    }
    Ok(())
}

fn validate_header_value(name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() || value.len() > MAX_HEADER_VALUE_LEN {
        return Err(format!(
            "header '{name}' value must be 1-{MAX_HEADER_VALUE_LEN} characters"
        ));
    }
    for ch in value.chars() {
        if !(ch == ' ' || ch.is_ascii_graphic()) || matches!(ch, '"' | '\\' | '{' | '}') {
            return Err(format!(
                "header '{name}' value contains unsupported character '{ch}'"
            ));
        }
    }
    Ok(())
}

fn normalized_error_page(page: &str) -> Result<String, String> {
    let trimmed = page.strip_prefix('/').unwrap_or(page);
    if trimmed.is_empty() || trimmed.len() > MAX_ERROR_PAGE_LEN {
        return Err(format!(
            "error_page must be 1-{MAX_ERROR_PAGE_LEN} characters"
        ));
    }
    if trimmed.split('/').any(|segment| {
        segment.is_empty() || segment == "." || segment == ".."
    }) {
        return Err("error_page must be a clean relative path".into());
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/'))
    {
        return Err("error_page contains unsupported characters".into());
    }
    Ok(trimmed.to_string())
}

/// Parse and validate a `site_config` JSON value. A `null` value means the
/// default (empty) config.
pub fn parse_site_config(value: &serde_json::Value) -> Result<SiteConfig, String> {
    if value.is_null() {
        return Ok(SiteConfig::default());
    }
    let config: SiteConfig = serde_json::from_value(value.clone())
        .map_err(|error| format!("invalid site_config: {error}"))?;
    config.validate()?;
    Ok(config)
}

/// Validate a standalone `site_config` value before persisting it.
pub fn validate_site_config_value(value: &serde_json::Value) -> Result<(), String> {
    parse_site_config(value).map(|_| ())
}

/// Read the structured site config from a project payload. `site_config` is
/// canonical; the camelCase spelling is accepted for import clients.
pub fn site_config_from_payload(payload: &serde_json::Value) -> Result<SiteConfig, String> {
    if let Some(value) = payload.get("site_config") {
        if !value.is_null() {
            return parse_site_config(value);
        }
    }
    if let Some(value) = payload.get("siteConfig") {
        if !value.is_null() {
            return parse_site_config(value);
        }
    }
    Ok(SiteConfig::default())
}

/// Validate the `site_config` embedded in a project payload, if present.
pub fn validate_payload_site_config(payload: &serde_json::Value) -> Result<(), String> {
    site_config_from_payload(payload).map(|_| ())
}

fn regex_escape_literal(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 8);
    for ch in value.chars() {
        if !(ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_')) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn redirect_target(redirect: &SiteRedirect, index: usize) -> String {
    if redirect.preserve_suffix && redirect.from.ends_with("/*") {
        let placeholder = format!("{{re.gb_redir_{index}.1}}");
        let (base, query) = match redirect.to.split_once('?') {
            Some((base, query)) => (base, format!("?{query}")),
            None => (redirect.to.as_str(), String::new()),
        };
        if base.ends_with('/') {
            return format!("{base}{placeholder}{query}");
        }
        return format!("{base}/{placeholder}{query}");
    }
    redirect.to.clone()
}

/// Render the allowlisted directives for one managed site block. Invalid
/// entries are skipped as defense in depth; callers validate/reject before a
/// publish, so a stored valid config renders completely.
pub fn render_site_config_directives(
    config: &SiteConfig,
    site_dir: &str,
    static_site: bool,
) -> String {
    let mut out = String::new();
    for (index, redirect) in config.redirects.iter().enumerate() {
        if redirect.validate().is_err() {
            continue;
        }
        let matcher = format!("@gb_redir_{index}");
        if let Some(prefix) = redirect.from.strip_suffix("/*") {
            if redirect.preserve_suffix {
                let regex_name = format!("gb_redir_{index}");
                let escaped = regex_escape_literal(prefix);
                out.push_str(&format!(
                    "\t{matcher} path_regexp {regex_name} ^{escaped}(?:/(.*))?$\n"
                ));
            } else {
                out.push_str(&format!("\t{matcher} path {prefix} {prefix}/*\n"));
            }
        } else {
            out.push_str(&format!("\t{matcher} path {}\n", redirect.from));
        }
        out.push_str(&format!(
            "\tredir {matcher} {} {}\n",
            redirect_target(redirect, index),
            redirect.status
        ));
    }
    for (name, value) in &config.headers {
        if validate_header_name(name).is_ok() && validate_header_value(name, value).is_ok() {
            out.push_str(&format!("\theader {name} \"{value}\"\n"));
        }
    }
    for (index, rule) in config.cache.iter().enumerate() {
        if rule.validate().is_err() {
            continue;
        }
        let matcher = format!("@gb_cache_{index}");
        out.push_str(&format!("\t{matcher} path {}\n", rule.path));
        out.push_str(&format!(
            "\theader {matcher} Cache-Control \"{}\"\n",
            rule.cache_control
        ));
    }
    if static_site && config.spa_fallback {
        out.push_str("\ttry_files {path} {path}/ /index.html\n");
    }
    if static_site {
        if let Some(page) = &config.error_page {
            if let Ok(page) = normalized_error_page(page) {
                out.push_str(&format!(
                    "\thandle_errors 404 {{\n\t\troot * {site_dir}\n\t\trewrite * /{page}\n\t\tfile_server\n\t}}\n"
                ));
            }
        }
    }
    out
}
