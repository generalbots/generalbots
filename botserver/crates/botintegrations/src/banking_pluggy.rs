//! Pluggy Open Finance pilot rules (#4388).
//!
//! Pure policy and normalization for Brazilian business accounts: environment
//! labelling, explicit pilot workspace allowlist, sanitized support matrix,
//! institution/account filtering, cursor paging and transaction mapping into
//! the shared `botbanking::feed_core` importer. No network, Vault or database
//! access happens here and no raw provider payload is ever logged.

mod accounts;
mod transactions;

pub use accounts::{
    apply_item_state, consent_state_from_item, discover_accounts, filter_authorized_accounts,
    PluggyAccount, PluggyItemState,
};
pub use transactions::{
    map_balance, map_transaction, parse_transaction_page, MappedPluggyTransaction,
    PluggyCursorGuard, PluggyMapError, PluggyMappingContext, PluggyTransactionPage,
};

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

use crate::banking_core::WorkspaceBinding;

pub const PLUGGY_PROVIDER: &str = "pluggy";
pub const PLUGGY_API_ORIGIN: &str = "https://api.pluggy.ai";
pub const PLUGGY_PILOT_ENV: &str = "GB_PLUGGY_PILOT_WORKSPACES";
pub const PLUGGY_ENVIRONMENTS: [&str; 2] = ["sandbox", "production"];
pub const PLUGGY_READ_SCOPES: [&str; 3] = [
    "accounts.read",
    "balances.read",
    "transactions.read",
];
pub const PLUGGY_BUSINESS_ACCOUNT_TYPES: [&str; 2] = ["business_checking", "business_savings"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluggyCandidate {
    pub slug: &'static str,
    pub name: &'static str,
    pub aliases: &'static [&'static str],
}

pub const PLUGGY_CANDIDATES: [PluggyCandidate; 5] = [
    PluggyCandidate {
        slug: "banco-do-brasil",
        name: "Banco do Brasil",
        aliases: &["banco do brasil", "bb"],
    },
    PluggyCandidate {
        slug: "itau",
        name: "Itaú",
        aliases: &["itau", "itaú", "itau unibanco", "itaú unibanco"],
    },
    PluggyCandidate {
        slug: "bradesco",
        name: "Bradesco",
        aliases: &["bradesco"],
    },
    PluggyCandidate {
        slug: "santander",
        name: "Santander",
        aliases: &["santander"],
    },
    PluggyCandidate {
        slug: "nubank",
        name: "Nubank",
        aliases: &["nubank", "nu pagamentos"],
    },
];

/// Normalize sandbox/live labels. `live` is accepted as an alias for the
/// explicit `production` environment stored on the consent.
pub fn normalize_environment(raw: Option<&str>) -> Result<String, String> {
    let value = raw.unwrap_or("sandbox").trim().to_ascii_lowercase();
    match value.as_str() {
        "" | "sandbox" => Ok("sandbox".to_string()),
        "production" | "live" => Ok("production".to_string()),
        _ => Err("environment must be sandbox or live".to_string()),
    }
}

pub fn environment_is_production(environment: &str) -> bool {
    normalize_environment(Some(environment)).is_ok_and(|value| value == "production")
}

/// Explicitly selected pilot workspaces. An empty allowlist denies every
/// workspace so Pluggy can never enable itself by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PilotAllowlist {
    tokens: Vec<String>,
}

impl PilotAllowlist {
    pub fn parse(raw: &str) -> Self {
        let mut tokens = Vec::new();
        for token in raw.split(|character: char| {
            character == ',' || character == ';' || character.is_whitespace()
        }) {
            let trimmed = token.trim().to_ascii_lowercase();
            if !trimmed.is_empty() && !tokens.contains(&trimmed) {
                tokens.push(trimmed);
            }
        }
        Self { tokens }
    }

    pub fn from_env() -> Self {
        let raw = std::env::var(PLUGGY_PILOT_ENV)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| std::env::var("PLUGGY_PILOT_WORKSPACES").ok())
            .unwrap_or_default();
        Self::parse(&raw)
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    pub fn allows(&self, binding: &WorkspaceBinding) -> bool {
        if self.tokens.is_empty() {
            return false;
        }
        let org = binding.org_id.trim().to_ascii_lowercase();
        let branch = binding.branch_id.trim().to_ascii_lowercase();
        let bot = binding.bot_id.trim().to_ascii_lowercase();
        let owner = binding.owner_user_id.trim().to_ascii_lowercase();
        let composites = [
            format!("{org}/{branch}/{bot}"),
            format!("{org}:{branch}:{bot}"),
            format!("{org}/{branch}"),
            format!("{branch}/{bot}"),
            format!("{org}:{branch}"),
            format!("{branch}:{bot}"),
        ];
        self.tokens.iter().any(|token| {
            token == &org
                || token == &branch
                || token == &bot
                || token == &owner
                || composites.iter().any(|candidate| candidate == token)
        })
    }
}

pub fn pilot_enabled_for(binding: &WorkspaceBinding) -> bool {
    PilotAllowlist::from_env().allows(binding)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluggySupportEntry {
    pub institution: &'static str,
    pub institution_name: &'static str,
    pub environment: &'static str,
    pub account_type: &'static str,
    pub capability: &'static str,
    pub enabled: bool,
    pub limitation: Option<&'static str>,
}

/// Sanitized support matrix by institution, account type and environment.
/// Production stays pending until the contracted provider confirms it; only
/// verified sandbox business-checking accounts are enabled.
pub fn support_matrix(environment: &str) -> Result<Vec<PluggySupportEntry>, String> {
    let env = normalize_environment(Some(environment))?;
    let env_static = if env == "production" {
        "production"
    } else {
        "sandbox"
    };
    let mut entries = Vec::with_capacity(PLUGGY_CANDIDATES.len() * 2);
    for candidate in PLUGGY_CANDIDATES.iter() {
        for account_type in PLUGGY_BUSINESS_ACCOUNT_TYPES.iter() {
            let (enabled, limitation) = if env_static == "production" {
                (false, Some("production_permissions_pending"))
            } else if *account_type == "business_checking" {
                (true, None)
            } else {
                (false, Some("unsupported_account_type"))
            };
            entries.push(PluggySupportEntry {
                institution: candidate.slug,
                institution_name: candidate.name,
                environment: env_static,
                account_type: *account_type,
                capability: "transactions.list",
                enabled,
                limitation,
            });
        }
    }
    Ok(entries)
}

pub fn institution_account_enabled(slug: &str, environment: &str, account_type: &str) -> bool {
    let env = normalize_environment(Some(environment)).unwrap_or_else(|_| "sandbox".to_string());
    if env == "production" {
        return false;
    }
    let account_type = normalize_account_type_value(account_type);
    account_type.as_deref() == Some("business_checking")
        && PLUGGY_CANDIDATES
            .iter()
            .any(|candidate| candidate.slug == slug)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluggyInstitution {
    pub slug: String,
    pub name: String,
    pub connector_id: Option<String>,
    pub environment: String,
    pub account_types: Vec<String>,
    pub read_actions: Vec<String>,
    pub enabled: bool,
    pub limitation: Option<String>,
}

pub(crate) fn match_candidate(name: &str) -> Option<&'static PluggyCandidate> {
    let lowered = name.trim().to_ascii_lowercase();
    PLUGGY_CANDIDATES.iter().find(|candidate| {
        candidate
            .aliases
            .iter()
            .any(|alias| lowered.as_str() == *alias || lowered.contains(*alias))
            || candidate.name.to_ascii_lowercase() == lowered
    })
}

fn collect_tokens(value: &Value, output: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            let normalized = text.trim().to_ascii_lowercase();
            if !normalized.is_empty() {
                output.push(normalized);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_tokens(item, output);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                output.push(key.trim().to_ascii_lowercase());
                collect_tokens(item, output);
            }
        }
        _ => {}
    }
}

fn item_list(raw: &Value) -> Vec<&Value> {
    raw.get("results")
        .and_then(Value::as_array)
        .or_else(|| raw.as_array())
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn normalize_account_type_value(raw: &str) -> Option<String> {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("credit") || lower.contains("cartao") {
        return None;
    }
    if lower.contains("saving") || lower.contains("poup") {
        return Some("business_savings".to_string());
    }
    if lower.contains("checking")
        || lower.contains("current")
        || lower.contains("corrente")
        || lower.contains("bank")
        || lower.contains("transaction")
    {
        return Some("business_checking".to_string());
    }
    None
}

fn derive_account_types(tokens: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for token in tokens {
        if let Some(normalized) = normalize_account_type_value(token) {
            if seen.insert(normalized.clone()) {
                result.push(normalized);
            }
        }
    }
    result
}

fn truthy_field(raw: &Value, keys: &[&str]) -> bool {
    keys.iter().any(|key| raw.get(*key).and_then(Value::as_bool) == Some(true))
}

/// Discover Brazilian business institutions from a Pluggy institution list.
/// Items without confirmed business-account and transaction capabilities stay
/// disabled and carry a sanitized limitation code.
pub fn discover_institutions(
    raw: &Value,
    environment: &str,
) -> Result<Vec<PluggyInstitution>, String> {
    let env = normalize_environment(Some(environment))?;
    let mut discovered = Vec::new();
    let mut seen = BTreeSet::new();
    for item in item_list(raw) {
        let name = ["name", "displayName", "institutionName"]
            .iter()
            .find_map(|key| item.get(*key).and_then(Value::as_str))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let country = ["country", "countryCode"]
            .iter()
            .find_map(|key| item.get(*key).and_then(Value::as_str))
            .map(|value| value.trim().to_ascii_uppercase());
        if country.as_deref().is_some_and(|value| value != "BR") {
            continue;
        }
        let institution_type = ["type", "institutionType", "category"]
            .iter()
            .find_map(|key| item.get(*key).and_then(Value::as_str))
            .map(|value| value.trim().to_ascii_lowercase());
        if institution_type.as_deref().is_some_and(|value| {
            value.contains("personal") || value.contains("individual") || value == "pf"
        }) {
            continue;
        }
        let Some(candidate) = match_candidate(name) else {
            continue;
        };
        if !seen.insert(candidate.slug) {
            continue;
        }
        let connector_id = item
            .get("id")
            .or_else(|| item.get("connectorId"))
            .or_else(|| item.get("connector_id"))
            .and_then(|value| match value {
                Value::String(text) => Some(text.trim().to_string()),
                Value::Number(number) => Some(number.to_string()),
                _ => None,
            })
            .filter(|value| !value.is_empty());
        let mut tokens = Vec::new();
        for key in [
            "products",
            "capabilities",
            "accountTypes",
            "account_types",
            "supports",
        ] {
            if let Some(value) = item.get(key) {
                collect_tokens(value, &mut tokens);
            }
        }
        let has_transactions = tokens.iter().any(|token| token.contains("transaction"));
        let account_types = {
            let derived = derive_account_types(&tokens);
            if derived.is_empty() {
                vec!["business_checking".to_string()]
            } else {
                derived
            }
        };
        let limitation = if env == "production" {
            Some("production_permissions_pending")
        } else if connector_id.is_none() {
            Some("connector_not_reported")
        } else if !has_transactions {
            Some("transactions_not_verified")
        } else if !account_types
            .iter()
            .any(|kind| institution_account_enabled(candidate.slug, &env, kind))
        {
            Some("unsupported_account_type")
        } else {
            None
        };
        let enabled = limitation.is_none();
        let read_actions = if has_transactions {
            vec![
                "accounts.list".to_string(),
                "balances.get".to_string(),
                "transactions.list".to_string(),
            ]
        } else {
            vec!["accounts.list".to_string()]
        };
        discovered.push(PluggyInstitution {
            slug: candidate.slug.to_string(),
            name: candidate.name.to_string(),
            connector_id,
            environment: env.clone(),
            account_types,
            read_actions,
            enabled,
            limitation: limitation.map(str::to_string),
        });
    }
    Ok(discovered)
}

/// Validate that item, connector and consent identifiers stay distinct opaque
/// provider references.
pub fn validate_pluggy_identifiers(
    item_id: Option<&str>,
    connector_id: Option<&str>,
    consent_id: Option<&str>,
) -> Result<(String, String, Option<String>), String> {
    let clean = |value: &str| -> bool {
        !value.is_empty()
            && value.len() <= 128
            && value
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
    };
    let item = item_id
        .map(str::trim)
        .filter(|value| clean(value))
        .ok_or_else(|| "item_id must be an opaque provider identifier".to_string())?
        .to_string();
    let connector = connector_id
        .map(str::trim)
        .filter(|value| clean(value))
        .ok_or_else(|| "connector_id must be an opaque provider identifier".to_string())?
        .to_string();
    let consent = match consent_id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) if clean(value) => Some(value.to_string()),
        Some(_) => return Err("consent_id must be an opaque provider identifier".to_string()),
        None => None,
    };
    if item == connector
        || consent.as_deref().is_some_and(|value| value == item || value == connector)
    {
        return Err("item, connector and consent identifiers must stay distinct".to_string());
    }
    Ok((item, connector, consent))
}
