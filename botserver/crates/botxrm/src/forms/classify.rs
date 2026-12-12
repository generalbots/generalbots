//! Page and vendor classification for the XRM form/hunt layer.
//!
//! Everything here is pure: given URL + HTML it names the vendor, the page
//! kind and whether a human must take over (CAPTCHA/login/payment). It also
//! hosts the small public-contact helpers shared by `classify` and `hunt`.

use std::collections::{BTreeMap, BTreeSet};

use regex::RegexBuilder;
use scraper::{Html, Selector};

const VENDOR_PATTERNS: &[(&str, &[&str])] = &[
    (
        "hubspot",
        &["hsforms", "hubspot", "js.hsforms.net", "forms.hsforms.com"],
    ),
    ("airtable", &["airtable.com", "airtable"]),
    ("typeform", &["typeform.com", "typeform"]),
    ("jotform", &["jotform.com", "jotform"]),
    ("tally", &["tally.so", "tally"]),
    ("google-forms", &["docs.google.com/forms", "forms.gle"]),
    ("paperform", &["paperform.co", "paperform"]),
];

const SOCIAL_HOSTS: &[(&str, &[&str])] = &[
    ("linkedin", &["linkedin.com"]),
    ("x", &["x.com", "twitter.com"]),
    ("instagram", &["instagram.com"]),
    ("facebook", &["facebook.com", "fb.com"]),
    ("youtube", &["youtube.com", "youtu.be"]),
    ("tiktok", &["tiktok.com"]),
    ("github", &["github.com"]),
    ("medium", &["medium.com"]),
    ("crunchbase", &["crunchbase.com"]),
];

const ROLE_RULES: &[(&str, &str)] = &[
    (
        "grants",
        r"(grants?|funding|apply|applications?|edital|editais|fomento)",
    ),
    ("ir", r"(ir|investors?|invest|ri|relations?)"),
    (
        "partnerships",
        r"(partners?|partnerships?|bd|business|parcerias?)",
    ),
    ("press", r"(press|media|imprensa|comms?|communications?)"),
    ("careers", r"(jobs?|careers?|talent|rh|vagas?|recruit)"),
    ("founder", r"(founder|ceo|cto|cofounder|fundador)"),
    (
        "general",
        r"(info|hello|contact|contato|hi|oi|team|equipe|support)",
    ),
];

const FORM_MARKERS: &[&str] = &[
    "<form",
    "type=\"submit\"",
    "type='submit'",
    "type=submit",
    "application form",
    "apply now",
    "request access",
    "inscreva",
];

const CAPTCHA_MARKERS: &[&str] = &[
    "g-recaptcha",
    "hcaptcha",
    "cf-turnstile",
    "captcha",
    "recaptcha",
];

const LOGIN_MARKERS: &[&str] = &[
    "type=\"password\"",
    "type='password'",
    "name=\"password\"",
    "sign in",
    "log in",
    "login form",
    "authentication required",
    "/login",
    "/signin",
];

const PAYMENT_MARKERS: &[&str] = &[
    "credit card",
    "card number",
    "payment",
    "paypal",
    "stripe",
    "checkout",
    "billing address",
];

fn regex(pattern: &str) -> Option<regex::Regex> {
    match RegexBuilder::new(pattern).case_insensitive(true).build() {
        Ok(regex) => Some(regex),
        Err(error) => {
            log::warn!("XRM classify regex '{pattern}' is invalid: {error}");
            None
        }
    }
}

fn host_of(url: &str) -> String {
    let without_scheme = url.split("://").nth(1).unwrap_or(url);
    let authority = without_scheme.split('/').next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.split(':').next().unwrap_or(host).to_ascii_lowercase()
}

fn host_matches(host: &str, candidates: &[&str]) -> bool {
    candidates
        .iter()
        .any(|candidate| host == *candidate || host.ends_with(&format!(".{candidate}")))
}

/// Detect the embedded/native form vendor. `native` when none is recognised.
pub fn vendor(html: &str, url: &str) -> String {
    let haystack = format!(
        "{}\n{}",
        url.to_ascii_lowercase(),
        html.to_ascii_lowercase()
    );
    for (name, needles) in VENDOR_PATTERNS {
        if needles.iter().any(|needle| haystack.contains(needle)) {
            return (*name).to_string();
        }
    }
    "native".to_string()
}

/// True when the URL points at a social network profile.
pub fn is_social_url(url: &str) -> bool {
    let host = host_of(url);
    SOCIAL_HOSTS
        .iter()
        .any(|(_, candidates)| host_matches(&host, candidates))
}

/// True for CAPTCHA, login wall or payment/checkout pages. Those always need
/// a human; the runtime must never try to bypass them.
pub fn requires_human(html: &str, url: &str) -> bool {
    let haystack = format!(
        "{}\n{}",
        url.to_ascii_lowercase(),
        html.to_ascii_lowercase()
    );
    CAPTCHA_MARKERS
        .iter()
        .chain(LOGIN_MARKERS)
        .chain(PAYMENT_MARKERS)
        .any(|marker| haystack.contains(marker))
}

/// `has_form` | `has_email` | `homepage_only` | `social_only`.
pub fn page_kind(html: &str, url: &str) -> &'static str {
    if is_social_url(url) {
        return "social_only";
    }
    let lowered = html.to_ascii_lowercase();
    if vendor(html, url) != "native" || FORM_MARKERS.iter().any(|marker| lowered.contains(marker)) {
        return "has_form";
    }
    if !harvest_emails(html).is_empty() || lowered.contains("mailto:") {
        return "has_email";
    }
    "homepage_only"
}

/// Stable SHA-256 fingerprint of the rendered markup (cache key for tricks).
pub fn page_fingerprint(html: &str) -> String {
    use sha2::{Digest, Sha256};
    let normalized = html.replace("\r\n", "\n");
    format!("{:x}", Sha256::digest(normalized.as_bytes()))
}

fn email_allowed(email: &str) -> bool {
    let excluded = [
        ".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".css", ".js", ".woff", ".woff2", ".pdf",
    ];
    if excluded.iter().any(|suffix| email.ends_with(suffix)) {
        return false;
    }
    !(email.contains("sentry") || email.contains("wixpress") || email.ends_with("example.com"))
}

/// Public e-mail addresses found in HTML/text, lower-cased and de-duplicated.
pub fn harvest_emails(text: &str) -> Vec<String> {
    let Some(regex) = regex(r"([A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,63})") else {
        return Vec::new();
    };
    let mut found = BTreeSet::new();
    for capture in regex.captures_iter(text) {
        let Some(value) = capture.get(1) else {
            continue;
        };
        let email = value
            .as_str()
            .trim_matches(|c: char| c.is_whitespace() || ".,;:<>()[]'\"".contains(c))
            .to_ascii_lowercase();
        if email_allowed(&email) {
            found.insert(email);
        }
    }
    found.into_iter().collect()
}

/// Classify an address into a functional role (grants, ir, press, …).
pub fn classify_role(email: &str, context: &str) -> String {
    let local = email
        .split('@')
        .next()
        .unwrap_or(email)
        .to_ascii_lowercase();
    let haystack = format!("{local} {context}");
    for (role, pattern) in ROLE_RULES {
        if regex(pattern).is_some_and(|regex| regex.is_match(&haystack)) {
            return (*role).to_string();
        }
    }
    "general".to_string()
}

/// Collect social profile links grouped by platform.
pub fn harvest_socials(html: &str) -> BTreeMap<String, Vec<String>> {
    let document = Html::parse_document(html);
    let mut socials: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let anchors = match Selector::parse("a[href]") {
        Ok(selector) => selector,
        Err(error) => {
            log::warn!("XRM classify anchor selector is invalid: {error:?}");
            return socials;
        }
    };
    for anchor in document.select(&anchors) {
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        let host = host_of(href);
        for (platform, candidates) in SOCIAL_HOSTS {
            if host_matches(&host, candidates) {
                let urls = socials.entry((*platform).to_string()).or_default();
                if !urls.iter().any(|existing| existing == href) {
                    urls.push(href.to_string());
                }
            }
        }
    }
    socials
}
