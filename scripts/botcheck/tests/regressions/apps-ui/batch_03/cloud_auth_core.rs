//! Redirect/destination logic from `botui/ui/login/js/cloud-auth.js`
//! (`validateRedirect`, `defaultDestination`, `resolveRedirect`,
//! `buildAuthDestination`), used by `cloud_auth_redirect.test.js`.

use crate::apps_ui::batch_03::folder_root::sso_core::{direct_destination, destination, under_domain, Handoff, Identity};
use crate::apps_ui::batch_03::folder_root::util::parse_query_pairs;
use crate::apps_ui::batch_03::folder_root::util_url::Url;

#[derive(Clone, Debug)]
pub struct CloudContext {
    pub location_origin: String,
    pub location_hostname: String,
    pub location_protocol: String,
    pub location_search: String,
    pub cookie_domain: String,
    pub cloud_base_url: Option<String>,
}

impl CloudContext {
    pub fn new(origin: &str, hostname: &str, protocol: &str, cookie_domain: &str) -> Self {
        Self {
            location_origin: origin.to_string(),
            location_hostname: hostname.to_string(),
            location_protocol: protocol.to_string(),
            location_search: String::new(),
            cookie_domain: cookie_domain.to_string(),
            cloud_base_url: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RedirectSelfTest {
    pub passed: usize,
    pub failed: usize,
    pub results: Vec<(String, String, bool)>,
}

fn is_auth_target(url: &Url) -> bool {
    regex::Regex::new(r"/(login|signup)/?$")
        .map(|re| re.is_match(&url.pathname))
        .unwrap_or(false)
}

fn sso_cookie_domain(override_value: Option<&str>, ctx: &CloudContext) -> String {
    match override_value {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => ctx.cookie_domain.clone(),
    }
}

fn is_allowed_origin(
    url: &Url,
    origin: &str,
    base_override: Option<&str>,
    cookie_domain_override: Option<&str>,
    ctx: &CloudContext,
) -> bool {
    if url.scheme != "http:" && url.scheme != "https:" {
        return false;
    }
    if !url.username.is_empty() || !url.password.is_empty() {
        return false;
    }
    let mut allowed = vec![origin.to_string()];
    let configured = base_override.map(str::to_string).or_else(|| ctx.cloud_base_url.clone());
    if let Some(configured) = configured.filter(|value| !value.is_empty()) {
        if let Ok(origin_url) = Url::parse(origin, None) {
            if let Ok(parsed) = Url::parse(&configured, Some(&origin_url)) {
                allowed.push(parsed.origin);
            }
        }
    }
    if allowed.iter().any(|entry| entry == &url.origin) {
        return true;
    }
    let domain = sso_cookie_domain(cookie_domain_override, ctx);
    if domain.is_empty() {
        return false;
    }
    let Ok(origin_url) = Url::parse(origin, None) else {
        return false;
    };
    under_domain(&origin_url.hostname, &domain) && under_domain(&url.hostname, &domain)
}

pub fn validate_redirect(
    raw: Option<&str>,
    origin_override: Option<&str>,
    base_override: Option<&str>,
    cookie_domain_override: Option<&str>,
    ctx: &CloudContext,
) -> Option<Url> {
    let raw = raw?;
    if raw.is_empty() {
        return None;
    }
    let leading_slashes = regex::Regex::new(r"^\s*//")
        .map(|re| re.is_match(raw))
        .unwrap_or(false);
    if leading_slashes {
        return None;
    }
    let origin = origin_override.unwrap_or(&ctx.location_origin);
    let origin_url = Url::parse(origin, None).ok()?;
    let url = Url::parse(raw, Some(&origin_url)).ok()?;
    if !is_allowed_origin(&url, origin, base_override, cookie_domain_override, ctx) {
        return None;
    }
    if is_auth_target(&url) {
        return None;
    }
    Some(url)
}

pub fn default_destination(path: &str, origin_override: Option<&str>, ctx: &CloudContext) -> Url {
    let origin = origin_override.unwrap_or(&ctx.location_origin);
    let mut base = origin.to_string();
    if let Some(cloud_base) = ctx.cloud_base_url.as_deref() {
        if let Ok(origin_url) = Url::parse(origin, None) {
            if let Ok(parsed) = Url::parse(cloud_base, Some(&origin_url)) {
                base = parsed.origin;
            }
        }
    }
    let fallback_path = if path.is_empty() { "/dashboard" } else { path };
    let origin_url = Url::parse(origin, None).unwrap_or_else(|_| Url {
        scheme: "https:".to_string(),
        username: String::new(),
        password: String::new(),
        hostname: String::new(),
        port: String::new(),
        pathname: "/".to_string(),
        search: String::new(),
        hash: String::new(),
        origin: origin.to_string(),
        href: origin.to_string(),
    });
    let base_url = Url::parse(&base, Some(&origin_url)).unwrap_or_else(|_| origin_url.clone());
    let url = Url::parse(fallback_path, Some(&base_url))
        .or_else(|_| Url::parse("/", Some(&origin_url)))
        .unwrap_or_else(|_| origin_url.clone());
    if is_allowed_origin(&url, origin, None, None, ctx) {
        url
    } else {
        Url::parse("/", Some(&origin_url)).unwrap_or_else(|_| origin_url)
    }
}

pub fn resolve_redirect(
    fallback_path: &str,
    workspace_base: Option<&str>,
    ctx: &CloudContext,
) -> Option<Url> {
    let params = parse_query_pairs(&ctx.location_search);
    let mut raw = params
        .iter()
        .find(|(key, _)| key == "redirect")
        .map(|(_, value)| value.clone())
        .or_else(|| {
            params
                .iter()
                .find(|(key, _)| key == "return_to")
                .map(|(_, value)| value.clone())
        });
    let workspace_relative =
        raw.as_deref()
            .map(|value| value.starts_with('/') && !value.starts_with("//"))
            .unwrap_or(false);
    if workspace_relative {
        if let Some(workspace_base) = workspace_base.and_then(|base| Url::parse(base, None).ok()) {
            let resolved = raw
                .as_deref()
                .and_then(|value| Url::parse(value, Some(&workspace_base)).ok());
            if let Some(resolved) = resolved {
                raw = Some(resolved.href);
            }
        }
    }
    validate_redirect(raw.as_deref(), None, None, None, ctx)
        .or_else(|| Some(default_destination(fallback_path, None, ctx)))
}

pub fn build_auth_destination(
    dest: &Url,
    identity: &Identity,
    handoff: Option<&Handoff>,
    origin_override: Option<&str>,
    prefer_cookie: bool,
    cookie_domain_override: Option<&str>,
    ctx: &CloudContext,
) -> Result<String, String> {
    let origin = origin_override.unwrap_or(&ctx.location_origin);
    let target = if is_allowed_origin(dest, origin, None, cookie_domain_override, ctx) {
        dest.clone()
    } else {
        default_destination("/dashboard", Some(origin), ctx)
    };
    let domain = sso_cookie_domain(cookie_domain_override, ctx);
    let origin_host = Url::parse(origin, None)
        .map(|value| value.hostname)
        .unwrap_or_default();
    if prefer_cookie
        && !domain.is_empty()
        && under_domain(&origin_host, &domain)
        && under_domain(&target.hostname, &domain)
    {
        return direct_destination(&target.href, origin);
    }
    let Some(handoff) = handoff else {
        return Ok(target.href);
    };
    destination(&target.href, identity, handoff, origin)
}

