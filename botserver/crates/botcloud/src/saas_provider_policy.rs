//! Pure provider-registry policy for `/api/cloud/admin/saas-providers`
//! (#4224). Keeping normalization, membership checks, version conflicts and
//! offer readiness here lets the HTTP handlers stay thin and gives the rules
//! deterministic synthetic-fixture tests.

use botbilling::commercial::{
    CommercialRefusal, CommercialRefusalCode, ProviderStatus,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const RESERVED_PROVIDER_SLUGS: &[&str] = &[
    "admin", "api", "app", "cloud", "docs", "login", "mail", "store", "www",
];

/// Compute adapters that actually provision machines in
/// `compute_provisioning.rs` / `botproviders::registry`. They are upstream
/// suppliers and cannot also sell as a SaaS provider.
pub const COMPUTE_PROVIDER_SLUGS: &[&str] = &[
    "contabo", "digitalocean", "do", "hetzner", "oracle", "oci", "ovh",
    "ovhcloud", "runpod", "vast", "vastai", "vast-ai", "vultr",
];

/// LLM providers exposed by `/api/cloud/llm-providers`.
pub const LLM_PROVIDER_SLUGS: &[&str] = &[
    "alibaba", "anthropic", "deepseek", "generalbots", "google", "groq",
    "minimax", "openai", "yi", "zhipu",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchRef {
    pub id: Uuid,
    pub org_id: Uuid,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgRef {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderRecord {
    pub id: Uuid,
    pub installation_id: Uuid,
    pub operating_org_id: Uuid,
    pub commercial_branch_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub status: ProviderStatus,
    pub revision: i64,
    pub settlement_status: String,
    pub offers_published: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainRecord {
    pub provider_id: Uuid,
    pub normalized_host: String,
    pub verified: bool,
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderRegistrySnapshot {
    pub installation_id: Uuid,
    pub default_provider_id: Option<Uuid>,
    pub revision: i64,
    pub organizations: Vec<OrgRef>,
    pub branches: Vec<BranchRef>,
    pub providers: Vec<ProviderRecord>,
    pub domains: Vec<DomainRecord>,
}

impl ProviderRegistrySnapshot {
    #[must_use]
    pub fn provider(&self, id: Uuid) -> Option<&ProviderRecord> {
        self.providers
            .iter()
            .find(|p| p.id == id && p.installation_id == self.installation_id)
    }

    #[must_use]
    pub fn branch(&self, id: Uuid) -> Option<&BranchRef> {
        self.branches.iter().find(|b| b.id == id)
    }

    #[must_use]
    pub fn organization(&self, id: Uuid) -> Option<&OrgRef> {
        self.organizations.iter().find(|o| o.id == id)
    }

    #[must_use]
    pub fn active_provider_count(&self) -> usize {
        self.providers
            .iter()
            .filter(|p| p.installation_id == self.installation_id && p.status == ProviderStatus::Active)
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterProviderInput {
    pub installation_id: Uuid,
    pub operating_org_id: Uuid,
    pub commercial_branch_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub requested_status: ProviderStatus,
    pub make_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedProviderRegistration {
    pub installation_id: Uuid,
    pub operating_org_id: Uuid,
    pub commercial_branch_id: Uuid,
    pub slug: String,
    pub display_name: String,
    pub status: ProviderStatus,
    pub make_default: bool,
}

fn lookup_matches(normalized: &str, list: &[&str]) -> bool {
    let compact: String = normalized
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    list.iter().any(|slug| {
        *slug == normalized
            || slug.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>() == compact
    })
}

#[must_use]
pub fn is_upstream_infrastructure_provider(raw: &str) -> Option<&'static str> {
    let normalized = normalize_lookup_key(raw);
    if lookup_matches(&normalized, COMPUTE_PROVIDER_SLUGS) {
        return Some("compute");
    }
    if lookup_matches(&normalized, LLM_PROVIDER_SLUGS) {
        return Some("llm");
    }
    None
}

fn normalize_lookup_key(raw: &str) -> String {
    let mut out = String::new();
    let mut previous_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        let mapped = if ch.is_ascii_alphanumeric() {
            Some(ch)
        } else if matches!(ch, ' ' | '_' | '.' | '-') {
            Some('-')
        } else {
            None
        };
        if let Some(ch) = mapped {
            if ch == '-' {
                if out.is_empty() || previous_dash {
                    continue;
                }
                previous_dash = true;
            } else {
                previous_dash = false;
            }
            out.push(ch);
        }
    }
    out.trim_matches('-').to_string()
}

pub fn normalize_provider_slug(raw: &str) -> Result<String, CommercialRefusal> {
    let input = raw.trim();
    if input.is_empty() || input.len() > 120 {
        return Err(invalid("The provider slug must be 1 to 120 characters."));
    }
    let mut slug = String::with_capacity(input.len());
    for ch in input.to_ascii_lowercase().chars() {
        let mapped = if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            Some(ch)
        } else if matches!(ch, '-' | ' ' | '_' | '.') {
            Some('-')
        } else {
            return Err(invalid(
                "The provider slug may contain only letters, digits and hyphens.",
            ));
        };
        if let Some(ch) = mapped {
            if ch == '-' {
                if slug.is_empty() || slug.ends_with('-') {
                    continue;
                }
            }
            slug.push(ch);
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() || slug.len() > 120 {
        return Err(invalid("The provider slug is empty after normalization."));
    }
    if RESERVED_PROVIDER_SLUGS.contains(&slug.as_str()) {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "The provider slug is reserved by the platform.",
        ));
    }
    if let Some(kind) = is_upstream_infrastructure_provider(&slug) {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UpstreamProviderCannotSell,
            format!("A {kind} infrastructure provider cannot be registered as a SaaS seller."),
        ));
    }
    Ok(slug)
}

pub fn normalize_offer_slug(raw: &str) -> Result<String, CommercialRefusal> {
    let input = raw.trim().to_ascii_lowercase();
    if input.is_empty() || input.len() > 120 {
        return Err(invalid("The offer slug must be 1 to 120 characters."));
    }
    let mut slug = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            Some(ch)
        } else if matches!(ch, '-' | ' ' | '_' | '.') {
            Some('-')
        } else {
            return Err(invalid(
                "The offer slug may contain only letters, digits and hyphens.",
            ));
        };
        if let Some(ch) = mapped {
            if ch == '-' {
                if slug.is_empty() || slug.ends_with('-') {
                    continue;
                }
            }
            slug.push(ch);
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() || slug.len() > 120 {
        return Err(invalid("The offer slug is empty after normalization."));
    }
    Ok(slug)
}

pub fn normalize_provider_host(raw: &str) -> Result<String, CommercialRefusal> {
    let trimmed = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err(invalid("The domain host must be 1 to 253 characters."));
    }
    if trimmed.contains("://")
        || trimmed.contains('/')
        || trimmed.contains(':')
        || trimmed.contains('@')
        || trimmed.contains('*')
        || trimmed.contains('_')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(invalid(
            "The domain host must be a bare hostname without scheme, port, path or wildcard.",
        ));
    }
    let labels: Vec<&str> = trimmed.split('.').collect();
    if labels.len() < 2 {
        return Err(invalid("The domain host must contain at least two labels."));
    }
    for label in &labels {
        if label.is_empty() || label.len() > 63 {
            return Err(invalid("Each domain label must be 1 to 63 characters."));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(invalid("Domain labels cannot start or end with a hyphen."));
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(invalid("Domain labels contain an invalid character."));
        }
    }
    let last = labels.last().copied().unwrap_or_default();
    if last.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid("The public suffix cannot be an IP address."));
    }
    Ok(trimmed)
}

pub(crate) fn invalid(message: &str) -> CommercialRefusal {
    CommercialRefusal::new(CommercialRefusalCode::InvalidInput, message)
}

pub fn validate_branch_membership(
    snapshot: &ProviderRegistrySnapshot,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<(), CommercialRefusal> {
    let Some(org) = snapshot.organization(org_id) else {
        return Err(invalid("The operating organization does not exist in this installation."));
    };
    if !org.is_active {
        return Err(invalid("The operating organization is not active."));
    }
    let Some(branch) = snapshot.branch(branch_id) else {
        return Err(invalid("The commercial branch does not exist."));
    };
    if branch.org_id != org_id {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::Conflict,
            "The commercial branch does not belong to the operating organization.",
        ));
    }
    if !branch.is_active {
        return Err(invalid("The commercial branch is not active."));
    }
    Ok(())
}

pub fn validate_seller_not_upstream(
    snapshot: &ProviderRegistrySnapshot,
    org_id: Uuid,
    slug: &str,
) -> Result<(), CommercialRefusal> {
    if let Some(org) = snapshot.organization(org_id) {
        if let Some(kind) = is_upstream_infrastructure_provider(&org.slug) {
            return Err(CommercialRefusal::new(
                CommercialRefusalCode::UpstreamProviderCannotSell,
                format!("The operating organization is a {kind} provider and cannot act as a seller."),
            ));
        }
    }
    if let Some(kind) = is_upstream_infrastructure_provider(slug) {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::UpstreamProviderCannotSell,
            format!("A {kind} infrastructure provider cannot act as a seller."),
        ));
    }
    Ok(())
}

pub fn validate_registration(
    input: &RegisterProviderInput,
    snapshot: &ProviderRegistrySnapshot,
) -> Result<NormalizedProviderRegistration, CommercialRefusal> {
    if input.installation_id != snapshot.installation_id {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InstallationMismatch,
            "Registration must target the current installation.",
        ));
    }
    let slug = normalize_provider_slug(&input.slug)?;
    let display_name = input.display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 255 {
        return Err(invalid("The provider display name must be 1 to 255 characters."));
    }
    validate_branch_membership(
        snapshot,
        input.operating_org_id,
        input.commercial_branch_id,
    )?;
    validate_seller_not_upstream(snapshot, input.operating_org_id, &slug)?;
    if snapshot
        .providers
        .iter()
        .filter(|p| p.installation_id == snapshot.installation_id)
        .any(|p| p.slug == slug)
    {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::ProviderSlugConflict,
            "Another provider in this installation already uses that public slug.",
        ));
    }
    if input.requested_status == ProviderStatus::Active
        && snapshot.providers.iter().any(|p| {
            p.installation_id == snapshot.installation_id
                && p.operating_org_id == input.operating_org_id
                && p.status == ProviderStatus::Active
        })
    {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::ProviderOrgConflict,
            "This organization already has an active provider registration in this installation.",
        ));
    }
    if input.make_default && input.requested_status != ProviderStatus::Active {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::InvalidStatusTransition,
            "Only an active provider can become the installation default.",
        ));
    }
    Ok(NormalizedProviderRegistration {
        installation_id: input.installation_id,
        operating_org_id: input.operating_org_id,
        commercial_branch_id: input.commercial_branch_id,
        slug,
        display_name: display_name.to_string(),
        status: input.requested_status,
        make_default: input.make_default,
    })
}


pub use crate::saas_provider_readiness::*;
pub use crate::saas_provider_update_policy::*;


pub fn validate_domain_claim(
    snapshot: &ProviderRegistrySnapshot,
    provider_id: Uuid,
    raw_host: &str,
    verify: bool,
) -> Result<String, CommercialRefusal> {
    let host = normalize_provider_host(raw_host)?;
    if snapshot.provider(provider_id).is_none() {
        return Err(invalid("The provider does not belong to this installation."));
    }
    if verify
        && snapshot.domains.iter().any(|d| {
            d.provider_id != provider_id
                && d.normalized_host == host
                && d.verified
                && !d.revoked
        })
    {
        return Err(CommercialRefusal::new(
            CommercialRefusalCode::DomainConflict,
            "Another provider already owns this verified host.",
        ));
    }
    Ok(host)
}

#[cfg(test)]
#[path = "saas_provider_policy_tests.rs"]
mod saas_provider_policy_tests;
