//! #3330 — standalone harvest primitive.
//!
//! The legacy crawler had a separate "harvest" step: collect only the contact
//! details a page publishes on purpose (e-mail addresses and social profile
//! links). This module keeps that step deterministic and write-free, so the
//! dry-run hunt and the new `/api/xrm/harvest` route share one implementation.
//!
//! Safety: harvesting never bypasses a login, CAPTCHA or checkout. Such pages
//! are still reported, but `requires_human` is set so the caller hands them to
//! a person instead of retrying. Nothing here stores a value or a credential.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::classify;
use super::hunt;

/// Bound the response so one noisy page cannot flood a caller.
pub const MAX_EMAILS: usize = 10;
pub const MAX_SOCIAL_PLATFORMS: usize = 8;
pub const MAX_LINKS_PER_PLATFORM: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarvestedEmail {
    pub email: String,
    pub role: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Harvest {
    pub url: String,
    pub title: String,
    pub kind: String,
    pub vendor: String,
    pub requires_human: bool,
    pub emails: Vec<HarvestedEmail>,
    pub socials: BTreeMap<String, Vec<String>>,
}

/// Pure harvest: URL + HTML in, public contacts out. Never writes and never
/// panics on malformed markup (all selectors and regexes fail closed).
pub fn harvest(url: &str, html: &str) -> Harvest {
    let title = hunt::page_title(html, url);
    let emails = classify::harvest_emails(html)
        .into_iter()
        .take(MAX_EMAILS)
        .map(|email| {
            let role = classify::classify_role(&email, &title);
            HarvestedEmail { email, role }
        })
        .collect();
    let socials = bounded_socials(classify::harvest_socials(html));

    Harvest {
        url: url.to_string(),
        title,
        kind: classify::page_kind(html, url).to_string(),
        vendor: classify::vendor(html, url),
        requires_human: classify::requires_human(html, url),
        emails,
        socials,
    }
}

fn bounded_socials(socials: BTreeMap<String, Vec<String>>) -> BTreeMap<String, Vec<String>> {
    socials
        .into_iter()
        .take(MAX_SOCIAL_PLATFORMS)
        .map(|(platform, mut urls)| {
            urls.truncate(MAX_LINKS_PER_PLATFORM);
            (platform, urls)
        })
        .collect()
}

/// Why a harvest produced nothing useful. `None` means at least one public
/// contact was found; the caller may still decide to hand off when
/// `requires_human` is set.
pub fn discard_reason(harvest: &Harvest) -> Option<&'static str> {
    if harvest.emails.is_empty() && harvest.socials.is_empty() {
        return Some("no_public_contact");
    }
    None
}

/// True when a harvest carries at least one contact the caller may use.
pub fn has_contact(harvest: &Harvest) -> bool {
    discard_reason(harvest).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head><title>Acme Foundation Grants</title></head>
        <body>
          <a href="mailto:Grants@Example.org">Grants team</a>
          <a href="mailto:grants@example.org">Duplicate</a>
          <a href="mailto:press@acme.org">Press</a>
          <a href="https://www.linkedin.com/company/acme">LinkedIn</a>
          <a href="https://x.com/acme">X</a>
          <img src="logo.png">
        </body></html>"#;

    #[test]
    fn harvests_public_contacts_once_and_lower_cased() {
        let result = harvest("https://acme.org/grants", PAGE);
        assert_eq!(result.title, "Acme Foundation Grants");
        assert_eq!(result.kind, "has_email");
        assert!(result.emails.iter().any(|item| item.email == "grants@example.org"));
        assert_eq!(
            result
                .emails
                .iter()
                .filter(|item| item.email == "grants@example.org")
                .count(),
            1
        );
        assert!(result
            .emails
            .iter()
            .any(|item| item.email == "grants@example.org" && item.role == "grants"));
        assert!(result.socials.contains_key("linkedin"));
        assert!(result.socials.contains_key("x"));
        assert!(!result.requires_human);
        assert!(has_contact(&result));
    }

    #[test]
    fn harvest_roles_use_the_address_local_part() {
        let result = harvest(
            "https://acme.org/",
            r#"<title>Acme</title><a href="mailto:press@acme.org">News</a>"#,
        );
        assert_eq!(result.emails.len(), 1);
        assert_eq!(result.emails[0].role, "press");
    }

    #[test]
    fn empty_pages_fail_closed_with_a_reason() {
        let result = harvest("https://acme.org/", "<html><body></body></html>");
        assert!(result.emails.is_empty());
        assert!(result.socials.is_empty());
        assert_eq!(discard_reason(&result), Some("no_public_contact"));
        assert!(!has_contact(&result));
    }

    #[test]
    fn login_and_captcha_pages_are_flagged_for_a_human() {
        let result = harvest(
            "https://acme.org/account",
            r#"<input type="password" name="password"><div class="g-recaptcha"></div>"#,
        );
        assert!(result.requires_human);
    }

    #[test]
    fn asset_paths_are_not_harvested_as_addresses() {
        let result = harvest(
            "https://acme.org/",
            r#"<img src="team@acme.org.png"><script src="bundle@acme.org.js"></script>"#,
        );
        assert!(result.emails.is_empty());
    }

    #[test]
    fn harvest_is_deterministic() {
        let first = harvest("https://acme.org/grants", PAGE);
        let second = harvest("https://acme.org/grants", PAGE);
        assert_eq!(first, second);
    }
}
