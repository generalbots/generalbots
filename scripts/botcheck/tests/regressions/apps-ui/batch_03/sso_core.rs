//! Core port of `botui/ui/login/js/sso-handoff.js`.

use crate::apps_ui::batch_03::folder_root::util::{decode_uri_component, encode_uri_component, serialize_query_pairs};
use crate::apps_ui::batch_03::folder_root::util_url::{strip_token_params, Url};
use std::sync::atomic::{AtomicU64, Ordering};

pub const KEY: &str = "gb_sso_state";
pub const TTL_MS: i64 = 60_000;
pub const SKEW_MS: i64 = 5_000;
const TOKEN_URL_KEYS: &[&str] = &["gb_token", "token", "email", "name", "gb_state", "gb_ts"];

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, Default)]
pub struct FakeDoc {
    pub cookie: String,
}

impl FakeDoc {
    pub fn read(&self) -> Option<String> {
        let prefix = format!("{KEY}=");
        for part in self.cookie.split(';') {
            let trimmed = part.trim();
            if let Some(rest) = trimmed.strip_prefix(prefix.as_str()) {
                return Some(rest.to_string());
            }
        }
        None
    }

    /// Mirrors the fake document's `set cookie` regex: only the SSO cookie is
    /// stored, and an empty value clears it.
    pub fn set_cookie(&mut self, value: &str) {
        let first = value.split(';').next().unwrap_or("");
        let Some(eq) = first.find('=') else {
            return;
        };
        let key = &first[..eq];
        let cookie_value = &first[eq + 1..];
        if key == KEY {
            if cookie_value.is_empty() {
                self.cookie.clear();
            } else {
                self.cookie = format!("{key}={cookie_value}");
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handoff {
    pub state: String,
    pub ts: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub token: String,
    pub email: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct SelfTestResult {
    pub passed: usize,
    pub failed: usize,
    pub results: Vec<(String, bool)>,
}

fn nonce(now: i64) -> String {
    let counter = NONCE_COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("{:016x}{:08x}", now as u64, counter)
}

fn write_cookie(doc: &mut FakeDoc, host: &str, secure: bool, value: &str, max_age: i64) {
    let mut cookie = format!("{KEY}={value}; Path=/; SameSite=Lax; Max-Age={max_age}");
    let domain = cookie_domain(host);
    if !domain.is_empty() {
        cookie.push_str("; Domain=");
        cookie.push_str(&domain);
    }
    if secure {
        cookie.push_str("; Secure");
    }
    doc.set_cookie(&cookie);
}

pub fn create(now: i64, doc: Option<&mut FakeDoc>, host: &str, secure: bool) -> Handoff {
    let state = nonce(now);
    if let Some(doc) = doc {
        let value = format!("{}.{}", encode_uri_component(&state), now);
        write_cookie(doc, host, secure, &value, (TTL_MS + 999) / 1000);
    }
    Handoff { state, ts: now }
}

pub fn under_domain(host: &str, domain: &str) -> bool {
    if host.is_empty() || domain.is_empty() {
        return false;
    }
    let d = domain
        .to_ascii_lowercase()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_string();
    let h = host
        .to_ascii_lowercase()
        .trim_end_matches('.')
        .to_string();
    if d.is_empty() || h.is_empty() {
        return false;
    }
    let suffix = format!(".{d}");
    h == d || h.ends_with(suffix.as_str())
}

pub fn cookie_domain(host: &str) -> String {
    if host.is_empty() || host == "localhost" || host == "127.0.0.1" || host == "::1" {
        return String::new();
    }
    let whole = regex::Regex::new(r"(?i)^[a-z0-9.-]+$")
        .map(|re| re.is_match(host))
        .unwrap_or(false);
    if !whole {
        return String::new();
    }
    let labels: Vec<&str> = host.split('.').collect();
    let label_re = match regex::Regex::new(r"(?i)^[a-z0-9-]+$") {
        Ok(re) => re,
        Err(_) => return String::new(),
    };
    if labels.len() > 2 && labels.iter().all(|label| label_re.is_match(label)) {
        format!(".{}", labels[1..].join("."))
    } else {
        String::new()
    }
}

pub fn valid(state: &str, ts: &str, cookie_value: Option<&str>, now: i64) -> bool {
    if state.is_empty() {
        return false;
    }
    let ts_re = match regex::Regex::new(r"^\d{10,15}$") {
        Ok(re) => re,
        Err(_) => return false,
    };
    if !ts_re.is_match(ts) {
        return false;
    }
    let Ok(t) = ts.parse::<i64>() else {
        return false;
    };
    if now - t > TTL_MS || t - now > SKEW_MS {
        return false;
    }
    let Some(cookie_value) = cookie_value else {
        return false;
    };
    if cookie_value.is_empty() {
        return false;
    }
    let Ok(decoded) = decode_uri_component(cookie_value) else {
        return false;
    };
    let parts: Vec<&str> = decoded.split('.').collect();
    parts.len() == 2 && parts[0] == state && parts[1] == ts
}

pub fn consume(state: &str, ts: i64, doc: Option<&mut FakeDoc>, now: i64) -> bool {
    let cookie = doc.as_ref().and_then(|doc| doc.read());
    let ok = valid(state, &ts.to_string(), cookie.as_deref(), now);
    if let Some(doc) = doc {
        if cookie.is_some() {
            write_cookie(doc, "", false, "", -1);
        }
    }
    ok
}

pub fn destination(
    dest: &str,
    identity: &Identity,
    handoff: &Handoff,
    origin: &str,
) -> Result<String, String> {
    let base = Url::parse(origin, None)?;
    let mut target = Url::parse(dest, Some(&base))?;
    target = target.with_search_and_hash("", "");
    let params = vec![
        ("gb_token".to_string(), identity.token.clone()),
        ("email".to_string(), identity.email.clone()),
        ("name".to_string(), identity.name.clone()),
        ("gb_state".to_string(), handoff.state.clone()),
        ("gb_ts".to_string(), handoff.ts.to_string()),
    ];
    let fragment = serialize_query_pairs(&params);
    Ok(target.with_search_and_hash("", &format!("#{fragment}")).href)
}

pub fn direct_destination(dest: &str, origin: &str) -> Result<String, String> {
    let base = Url::parse(origin, None)?;
    let target = Url::parse(dest, Some(&base))?;
    Ok(strip_token_params(&target, TOKEN_URL_KEYS).href)
}

pub fn trusted_origin(value: &str, base: &str) -> Option<String> {
    let base_url = Url::parse(base, None).ok()?;
    let parsed = Url::parse(value, Some(&base_url)).ok()?;
    if parsed.scheme != "http:" && parsed.scheme != "https:" {
        return None;
    }
    if !parsed.username.is_empty() || !parsed.password.is_empty() {
        return None;
    }
    Some(parsed.origin)
}




