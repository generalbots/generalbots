//! Privacy rules for the optional read-tracking pixel (#3468/#3469).
//!
//! A remote image request is not proof that a person read the message. This
//! module keeps the decisions pure: whether a public origin is usable, whether
//! a token is still active, how a request is classified and which numbers may
//! be shown to the sender as an estimate with its uncertainty.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

/// Tokens are revoked or deleted deliberately; an untouched token still stops
/// working after this window so old messages do not report for ever.
pub const TOKEN_TTL_DAYS: i64 = 180;

/// Repeated loads from one client inside this window are one activity, not two.
pub const DUPLICATE_WINDOW_SECONDS: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenState {
    Active,
    Revoked,
    Expired,
}

pub fn token_state(
    sent_at: DateTime<Utc>,
    revoked_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> TokenState {
    if revoked_at.is_some() {
        return TokenState::Revoked;
    }
    if now - sent_at > Duration::days(TOKEN_TTL_DAYS) {
        return TokenState::Expired;
    }
    TokenState::Active
}

/// A public origin must be an HTTPS origin with no credentials, path, query or
/// fragment. A misconfigured value disables tracking instead of leaking a
/// relative or plain-text URL into the message.
pub fn validate_public_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("no public origin configured".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|error| format!("invalid origin: {error}"))?;
    if parsed.scheme() != "https" {
        return Err("the public origin must use HTTPS".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("the public origin must not carry credentials".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("the public origin must name a host".to_string());
    }
    if !matches!(parsed.path(), "" | "/") || parsed.query().is_some() || parsed.fragment().is_some()
    {
        return Err("the public origin must not include a path, query or fragment".to_string());
    }
    match parsed.port() {
        Some(port) => Ok(format!("https://{}:{port}", parsed.host_str().unwrap_or_default())),
        None => Ok(format!("https://{}", parsed.host_str().unwrap_or_default())),
    }
}

pub fn pixel_url(origin: &str, token: &str) -> String {
    format!("{origin}/api/email/tracking/pixel/{token}")
}

/// A message that carries a signed or encrypted payload must go out untouched.
pub fn is_signed_or_encrypted(html: &str) -> bool {
    let lowered = html.to_ascii_lowercase();
    lowered.contains("-----begin pgp")
        || lowered.contains("multipart/signed")
        || lowered.contains("application/pkcs7-mime")
        || lowered.contains("smime-type=enveloped-data")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LoadClass {
    /// Looks like a person's mail client rendering the message.
    Human,
    /// A known crawler, scanner or link checker.
    Automated,
    /// A client prefetching or a provider pre-rendering the message.
    Preview,
    /// A privacy proxy or image cache in front of the reader.
    Proxy,
    /// Headers too weak to tell.
    Unknown,
}

impl LoadClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Automated => "automated",
            Self::Preview => "preview",
            Self::Proxy => "proxy",
            Self::Unknown => "unknown",
        }
    }

    /// Only a request with positive human evidence counts as an eligible
    /// signal. Everything else stays visible as unknown activity.
    pub fn is_eligible(self) -> bool {
        matches!(self, Self::Human)
    }
}

const AUTOMATED_MARKERS: [&str; 14] = [
    "bot",
    "crawler",
    "spider",
    "scanner",
    "curl",
    "wget",
    "python-requests",
    "headlesschrome",
    "proofpoint",
    "mimecast",
    "barracuda",
    "safelinks",
    "urldefense",
    "linkchecker",
];

const PREVIEW_MARKERS: [&str; 5] = [
    "prefetch",
    "preview",
    "gmail image proxy",
    "googleimageproxy",
    "yahoomailproxy",
];

const PROXY_MARKERS: [&str; 6] = [
    "proxy",
    "cloudflare",
    "amazonaws",
    "akamai",
    "fastly",
    "cloudfront",
];

/// Classifies one image request from headers a mail client actually sends.
/// The function never identifies a security product back to the reader — the
/// class is only used to suppress a notification and to label activity.
pub fn classify(
    user_agent: Option<&str>,
    purpose: Option<&str>,
    accepts_images: bool,
) -> LoadClass {
    let agent = user_agent.unwrap_or_default().to_ascii_lowercase();
    let purpose = purpose.unwrap_or_default().to_ascii_lowercase();
    if agent.is_empty() {
        return LoadClass::Unknown;
    }
    if PREVIEW_MARKERS.iter().any(|marker| agent.contains(marker))
        || purpose == "prefetch"
    {
        return LoadClass::Preview;
    }
    if AUTOMATED_MARKERS.iter().any(|marker| agent.contains(marker)) {
        return LoadClass::Automated;
    }
    if PROXY_MARKERS.iter().any(|marker| agent.contains(marker)) {
        return LoadClass::Proxy;
    }
    let browser = agent.contains("mozilla") || agent.contains("applewebkit");
    if browser && accepts_images {
        return LoadClass::Human;
    }
    LoadClass::Unknown
}

/// Same client, same class, inside the window: one activity.
pub fn is_duplicate(
    previous: Option<(DateTime<Utc>, LoadClass)>,
    now: DateTime<Utc>,
    class: LoadClass,
) -> bool {
    match previous {
        Some((at, previous_class)) => {
            let elapsed = now - at;
            elapsed >= Duration::zero()
                && elapsed <= Duration::seconds(DUPLICATE_WINDOW_SECONDS)
                && previous_class == class
        }
        None => false,
    }
}

/// What the sender is allowed to see. `estimated_opens` is `None` when there is
/// no eligible signal at all: zero raw loads does not mean "not read", and one
/// shared URL cannot identify a reader.
#[derive(Debug, Clone, Serialize)]
pub struct OpenEstimate {
    pub estimated_opens: Option<i64>,
    pub raw_loads: i64,
    pub unknown_loads: i64,
    pub confidence: String,
    pub uncertain: bool,
}

pub fn estimate(raw_loads: i64, eligible_loads: i64) -> OpenEstimate {
    let unknown_loads = (raw_loads - eligible_loads).max(0);
    let (confidence, uncertain) = match (eligible_loads, unknown_loads) {
        (0, _) => ("unknown", true),
        (_, 0) if eligible_loads >= 3 => ("medium", false),
        (_, 0) => ("low", true),
        _ => ("low", true),
    };
    OpenEstimate {
        estimated_opens: if eligible_loads > 0 { Some(eligible_loads) } else { None },
        raw_loads,
        unknown_loads,
        confidence: confidence.to_string(),
        uncertain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minutes: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + minutes * 60, 0).unwrap_or_else(Utc::now)
    }

    #[test]
    fn an_origin_must_be_a_clean_https_origin() {
        assert_eq!(
            validate_public_origin("https://mail.example.com/"),
            Ok("https://mail.example.com".to_string())
        );
        assert_eq!(
            validate_public_origin("https://mail.example.com:8443"),
            Ok("https://mail.example.com:8443".to_string())
        );
        for rejected in [
            "",
            "http://mail.example.com",
            "https://user:pass@mail.example.com",
            "https://mail.example.com/track",
            "https://mail.example.com?x=1",
        ] {
            assert!(validate_public_origin(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn a_revoked_or_expired_token_stops_counting() {
        assert_eq!(token_state(at(0), None, at(1)), TokenState::Active);
        assert_eq!(token_state(at(0), Some(at(1)), at(2)), TokenState::Revoked);
        let late = at(TOKEN_TTL_DAYS * 24 * 60 + 1);
        assert_eq!(token_state(at(0), None, late), TokenState::Expired);
    }

    #[test]
    fn scanners_and_prefetches_are_not_eligible_signals() {
        assert!(!classify(Some("Mimecast link scanner"), None, false).is_eligible());
        assert!(!classify(Some("GoogleImageProxy"), None, false).is_eligible());
        assert!(!classify(Some("Mozilla/5.0 Firefox/128"), None, false).is_eligible());
        assert!(classify(Some("Mozilla/5.0 (X11) Firefox/128"), None, true).is_eligible());
        assert_eq!(classify(None, None, true), LoadClass::Unknown);
    }

    #[test]
    fn repeated_loads_from_one_client_are_one_activity() {
        assert!(is_duplicate(Some((at(0), LoadClass::Human)), at(1), LoadClass::Human));
        assert!(!is_duplicate(
            Some((at(0), LoadClass::Human)),
            at(DUPLICATE_WINDOW_SECONDS + 1),
            LoadClass::Human
        ));
        assert!(!is_duplicate(None, at(0), LoadClass::Human));
    }

    #[test]
    fn an_estimate_never_turns_zero_loads_into_unread() {
        let none = estimate(0, 0);
        assert_eq!(none.estimated_opens, None);
        assert!(none.uncertain);
        let mixed = estimate(9, 2);
        assert_eq!(mixed.estimated_opens, Some(2));
        assert_eq!(mixed.unknown_loads, 7);
        assert!(mixed.uncertain);
        let clear = estimate(3, 3);
        assert_eq!(clear.estimated_opens, Some(3));
        assert!(!clear.uncertain);
    }

    #[test]
    fn signed_payloads_are_never_tracked() {
        assert!(is_signed_or_encrypted("<p>-----BEGIN PGP MESSAGE-----</p>"));
        assert!(is_signed_or_encrypted(
            "Content-Type: multipart/signed; boundary=x"
        ));
        assert!(!is_signed_or_encrypted("<p>Hello</p>"));
    }
}
