//! LinkedIn organic author discovery and target selection (#4578).
//!
//! Organic publishing happens either as the connected member
//! (`urn:li:person:{id}`) or as an organization page the member administers
//! (`urn:li:organization:{id}`). Author ids are non-secret target selectors;
//! the OAuth access token stays in the Vault envelope.

use serde::{Deserialize, Serialize};

use crate::publishing::PublishRequest;

pub const PERSON_URN_PREFIX: &str = "urn:li:person:";
pub const ORGANIZATION_URN_PREFIX: &str = "urn:li:organization:";
const MAX_AUTHOR_ID_LEN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorKind {
    Member,
    Organization,
}

impl AuthorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AuthorKind::Member => "member",
            AuthorKind::Organization => "organization",
        }
    }

    pub fn urn_prefix(self) -> &'static str {
        match self {
            AuthorKind::Member => PERSON_URN_PREFIX,
            AuthorKind::Organization => ORGANIZATION_URN_PREFIX,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedInAuthor {
    pub kind: AuthorKind,
    pub id: String,
    pub urn: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub vanity_name: Option<String>,
}

impl LinkedInAuthor {
    pub fn new(kind: AuthorKind, id: &str) -> Result<Self, String> {
        let id = normalize_author_id(id, kind)?;
        Ok(Self {
            kind,
            urn: format!("{}{}", kind.urn_prefix(), id),
            id,
            name: None,
            vanity_name: None,
        })
    }
}

fn clean_id(raw: &str) -> &str {
    raw.trim()
}

fn validate_id_chars(id: &str, kind: AuthorKind) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_AUTHOR_ID_LEN {
        return Err(format!(
            "linkedin_organic {} id must be 1..={MAX_AUTHOR_ID_LEN} characters",
            kind.as_str()
        ));
    }
    let valid = id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'));
    if !valid {
        return Err(format!(
            "linkedin_organic {} id contains unsupported characters",
            kind.as_str()
        ));
    }
    Ok(())
}

/// Canonicalizes a raw id or URN for `kind` and returns the id segment.
pub fn normalize_author_id(raw: &str, kind: AuthorKind) -> Result<String, String> {
    let trimmed = clean_id(raw);
    let stripped = match kind {
        AuthorKind::Member => trimmed
            .strip_prefix(PERSON_URN_PREFIX)
            .or_else(|| trimmed.strip_prefix("urn:li:member:"))
            .unwrap_or(trimmed),
        AuthorKind::Organization => trimmed
            .strip_prefix(ORGANIZATION_URN_PREFIX)
            .or_else(|| trimmed.strip_prefix("urn:li:organization:"))
            .unwrap_or(trimmed),
    };
    validate_id_chars(stripped, kind)?;
    if kind == AuthorKind::Organization && !stripped.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("linkedin_organic organization id must contain digits only".to_string());
    }
    Ok(stripped.to_string())
}

pub fn urn_for(kind: AuthorKind, raw: &str) -> Result<String, String> {
    let id = normalize_author_id(raw, kind)?;
    Ok(format!("{}{}", kind.urn_prefix(), id))
}

/// Infers the author kind from a URN or explicit kind string.
pub fn parse_kind(raw: &str) -> Option<AuthorKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "member" | "person" | "account" | "user" => Some(AuthorKind::Member),
        "organization" | "page" | "company" => Some(AuthorKind::Organization),
        _ => None,
    }
}

/// Parses `/v2/userinfo` into the connected member author.
pub fn parse_userinfo(body: &serde_json::Value) -> Result<LinkedInAuthor, String> {
    let sub = body
        .get("sub")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "invalid_response: linkedin userinfo missing sub".to_string())?;
    let mut author = LinkedInAuthor::new(AuthorKind::Member, sub)?;
    let name = body
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let given = body
                .get("given_name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let family = body
                .get("family_name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let combined = format!("{} {}", given.trim(), family.trim()).trim().to_string();
            (!combined.is_empty()).then_some(combined)
        });
    author.name = name;
    Ok(author)
}

/// Parses the organization ACL listing returned by LinkedIn
/// `organizationAcls?q=roleAssignee` into deduplicated organization authors.
pub fn parse_organization_acls(body: &serde_json::Value) -> Vec<LinkedInAuthor> {
    let mut authors = Vec::new();
    let Some(elements) = body.get("elements").and_then(serde_json::Value::as_array) else {
        return authors;
    };
    for element in elements {
        let state = element
            .get("state")
            .and_then(serde_json::Value::as_str)
            .map(str::trim);
        if state.is_some_and(|value| !value.eq_ignore_ascii_case("APPROVED")) {
            continue;
        }
        let organization = element.get("organization").and_then(serde_json::Value::as_object);
        let raw_id = organization.and_then(|object| {
            object
                .get("id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    object
                        .get("id")
                        .and_then(serde_json::Value::as_u64)
                        .map(|value| value.to_string())
                })
                .or_else(|| {
                    object
                        .get("organization")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
        })
        .or_else(|| {
            element
                .get("organization")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        });
        let Some(raw_id) = raw_id else { continue };
        let Ok(mut author) = LinkedInAuthor::new(AuthorKind::Organization, &raw_id) else {
            continue;
        };
        if let Some(name) = organization
            .and_then(|object| object.get("localizedName"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            author.name = Some(name.to_string());
        }
        if let Some(vanity) = element
            .get("vanityName")
            .and_then(serde_json::Value::as_str)
            .or_else(|| {
                organization
                    .and_then(|object| object.get("vanityName"))
                    .and_then(serde_json::Value::as_str)
            })
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            author.vanity_name = Some(vanity.to_string());
        }
        if !authors.iter().any(|existing: &LinkedInAuthor| existing.urn == author.urn) {
            authors.push(author);
        }
    }
    authors.sort_by(|left, right| left.id.cmp(&right.id));
    authors
}

/// Selected target plus whether it came from the request or connection default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedAuthor {
    pub kind: AuthorKind,
    pub id: String,
    pub urn: String,
}

fn cleaned(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

fn requested_author(request: &PublishRequest) -> Result<Option<SelectedAuthor>, String> {
    let account = cleaned(request.target_account.as_deref());
    let page = cleaned(request.target_page.as_deref());
    if account.is_some() && page.is_some() {
        return Err(
            "linkedin_organic publish accepts either a member author or an organization page, not both"
                .to_string(),
        );
    }
    let select = |kind: AuthorKind, raw: &str| -> Result<SelectedAuthor, String> {
        let id = normalize_author_id(raw, kind)?;
        Ok(SelectedAuthor {
            urn: format!("{}{}", kind.urn_prefix(), id),
            kind,
            id,
        })
    };
    if let Some(page) = page {
        return select(AuthorKind::Organization, page).map(Some);
    }
    if let Some(account) = account {
        return select(AuthorKind::Member, account).map(Some);
    }
    Ok(None)
}

/// Resolves the author for a publish request against stored connection
/// selectors. Returns `Ok(None)` when no selector is configured so the caller
/// can discover the member from the OAuth token.
pub fn select_requested_author(
    request: &PublishRequest,
    member_id: Option<&str>,
    organization_id: Option<&str>,
    author_type: Option<&str>,
) -> Result<Option<SelectedAuthor>, String> {
    let configured_member = member_id
        .and_then(|raw| normalize_author_id(raw, AuthorKind::Member).ok())
        .map(|id| SelectedAuthor {
            urn: format!("{PERSON_URN_PREFIX}{id}"),
            kind: AuthorKind::Member,
            id,
        });
    let configured_org = organization_id
        .and_then(|raw| normalize_author_id(raw, AuthorKind::Organization).ok())
        .map(|id| SelectedAuthor {
            urn: format!("{ORGANIZATION_URN_PREFIX}{id}"),
            kind: AuthorKind::Organization,
            id,
        });
    if let Some(requested) = requested_author(request)? {
        match requested.kind {
            AuthorKind::Member => {
                if let Some(configured) = configured_member.as_ref() {
                    if configured.id != requested.id {
                        return Err(
                            "target_account does not match the selected LinkedIn member".to_string(),
                        );
                    }
                }
            }
            AuthorKind::Organization => {
                if let Some(configured) = configured_org.as_ref() {
                    if configured.id != requested.id {
                        return Err(
                            "target_page does not match the selected LinkedIn organization"
                                .to_string(),
                        );
                    }
                }
            }
        }
        return Ok(Some(requested));
    }
    let kind = author_type.and_then(parse_kind);
    let selected = match kind {
        Some(AuthorKind::Organization) => configured_org.or(configured_member),
        Some(AuthorKind::Member) => configured_member.or(configured_org),
        None => configured_member.or(configured_org),
    };
    Ok(selected)
}

pub fn author_from_selected(selected: SelectedAuthor) -> LinkedInAuthor {
    LinkedInAuthor {
        kind: selected.kind,
        id: selected.id,
        urn: selected.urn,
        name: None,
        vanity_name: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urn_canonicalization_accepts_raw_ids_and_urns() {
        assert_eq!(
            normalize_author_id("urn:li:person:42", AuthorKind::Member).ok(),
            Some("42".to_string())
        );
        assert_eq!(
            normalize_author_id("urn:li:member:77", AuthorKind::Member).ok(),
            Some("77".to_string())
        );
        assert_eq!(
            normalize_author_id("urn:li:organization:9001", AuthorKind::Organization).ok(),
            Some("9001".to_string())
        );
        assert_eq!(
            urn_for(AuthorKind::Organization, "9001").ok(),
            Some("urn:li:organization:9001".to_string())
        );
        assert!(normalize_author_id("bad id", AuthorKind::Member).is_err());
        assert!(normalize_author_id("abc", AuthorKind::Organization).is_err());
    }

    #[test]
    fn organization_acl_parser_skips_non_approved_and_deduplicates() {
        let body = serde_json::json!({
            "elements": [
                {"state": "APPROVED", "organization": {"id": 123, "localizedName": "Acme"}},
                {"state": "REVOKED", "organization": {"id": 456, "localizedName": "Old"}},
                {"state": "APPROVED", "organization": {"id": 123, "localizedName": "Acme"}}
            ]
        });
        let parsed = parse_organization_acls(&body);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].urn, "urn:li:organization:123");
        assert_eq!(parsed[0].name.as_deref(), Some("Acme"));
    }
}
