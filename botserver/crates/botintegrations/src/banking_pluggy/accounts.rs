use serde::Serialize;
use serde_json::Value;

use crate::banking_core::{mask_account, BankingConsent, ConsentStatus};

use super::{item_list, normalize_account_type_value, truthy_field};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluggyAccount {
    pub account_id: String,
    pub masked_label: String,
    pub account_type: Option<String>,
    pub currency: String,
    pub institution_id: Option<String>,
    pub item_id: Option<String>,
    pub eligible: bool,
    pub selected: bool,
    pub limitation: Option<&'static str>,
}

pub(crate) fn optional_text(raw: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| raw.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Normalize accounts returned for a Pluggy item. Only BRL business accounts
/// can become eligible; raw account numbers are masked before returning.
pub fn discover_accounts(
    raw: &Value,
    institution: Option<&str>,
    consent: Option<&BankingConsent>,
) -> Vec<PluggyAccount> {
    let allowed: &[String] = consent.map(|value| value.allowed_accounts.as_slice()).unwrap_or(&[]);
    let mut accounts = Vec::new();
    for item in item_list(raw) {
        let Some(account_id) = optional_text(item, &["id", "accountId", "account_id"]) else {
            continue;
        };
        let currency = optional_text(item, &["currencyCode", "currency"])
            .unwrap_or_default()
            .to_ascii_uppercase();
        let type_text = optional_text(
            item,
            &["accountType", "account_type", "subtype", "type"],
        )
        .unwrap_or_default();
        let account_type = normalize_account_type_value(&type_text);
        let is_personal = optional_text(
            item,
            &["ownerType", "holderType", "customerType", "personType"],
        )
        .map(|value| {
            let lower = value.to_ascii_lowercase();
            lower.contains("person") || lower.contains("individual") || lower.contains("cpf")
        })
        .unwrap_or(false)
            || item.get("isBusiness").and_then(Value::as_bool) == Some(false);
        let item_id = optional_text(item, &["itemId", "item_id"]);
        let institution_id = optional_text(item, &["institutionId", "institution_id", "connectorId"])
            .or_else(|| institution.map(str::to_string));
        let raw_number = optional_text(
            item,
            &[
                "number",
                "accountNumber",
                "account_number",
                "bankAccountNumber",
                "displayName",
            ],
        )
        .unwrap_or_else(|| account_id.clone());
        let limitation = if currency != "BRL" {
            Some("unsupported_currency")
        } else if is_personal || account_type.as_deref() != Some("business_checking") {
            Some("unsupported_account_type")
        } else {
            None
        };
        let eligible = limitation.is_none();
        let selected = allowed.iter().any(|value| value == &account_id);
        accounts.push(PluggyAccount {
            account_id,
            masked_label: mask_account(&raw_number),
            account_type,
            currency,
            institution_id,
            item_id,
            eligible,
            selected,
            limitation,
        });
    }
    accounts
}

/// After account selection, only accounts in the active grant are returned;
/// unsupported corporate accounts never appear in the selected set.
pub fn filter_authorized_accounts(
    accounts: Vec<PluggyAccount>,
    consent: Option<&BankingConsent>,
) -> Vec<PluggyAccount> {
    match consent {
        Some(consent) if !consent.allowed_accounts.is_empty() => accounts
            .into_iter()
            .filter(|account| {
                account.eligible
                    && !account.account_id.is_empty()
                    && consent.allowed_accounts.contains(&account.account_id)
            })
            .map(|mut account| {
                account.selected = true;
                account
            })
            .collect(),
        _ => accounts,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluggyItemState {
    pub status: ConsentStatus,
    pub pending_approval: bool,
    pub expires_at: Option<i64>,
    pub limitation: Option<&'static str>,
}

fn parse_expiry(raw: &Value) -> Option<i64> {
    let value = raw
        .get("consent")
        .and_then(|consent| consent.get("expiresAt"))
        .or_else(|| raw.get("expiresAt"))
        .or_else(|| raw.get("consentExpiresAt"))?;
    match value {
        Value::String(text) => chrono::DateTime::parse_from_rfc3339(text.trim())
            .ok()
            .map(|parsed| parsed.timestamp()),
        Value::Number(number) => number.as_i64(),
        _ => None,
    }
}

/// Map the provider-managed item/consent status into the local consent state.
/// Pending authorization and additional business approvals stay pending.
pub fn consent_state_from_item(raw: &Value, now: i64) -> PluggyItemState {
    let item = raw.get("item").filter(|value| value.is_object()).unwrap_or(raw);
    let mut statuses = Vec::new();
    for key in ["status", "executionStatus", "consentStatus", "connectionStatus", "state"] {
        if let Some(value) = item.get(key).and_then(Value::as_str) {
            statuses.push(value.trim().to_ascii_lowercase());
        }
    }
    if let Some(value) = item
        .get("consent")
        .and_then(|consent| consent.get("status"))
        .and_then(Value::as_str)
    {
        statuses.push(value.trim().to_ascii_lowercase());
    }
    let joined = statuses.join(" ");
    let additional_approval = truthy_field(
        item,
        &[
            "additionalApprovalRequired",
            "requiresAdditionalApproval",
            "awaitingAdditionalApproval",
            "pendingApproval",
        ],
    ) || item
        .get("consent")
        .and_then(|consent| {
            consent
                .get("approvalStatus")
                .or_else(|| consent.get("status"))
                .and_then(Value::as_str)
        })
        .map(|value| {
            let lower = value.to_ascii_lowercase();
            lower.contains("awaiting") || lower.contains("approval") || lower.contains("pending")
        })
        .unwrap_or(false);
    let expires_at = parse_expiry(item);
    let mut state = if joined.contains("revok") || joined.contains("cancel") {
        PluggyItemState {
            status: ConsentStatus::Revoked,
            pending_approval: false,
            expires_at,
            limitation: Some("consent_revoked"),
        }
    } else if joined.contains("expir") || joined.contains("outdated") {
        PluggyItemState {
            status: ConsentStatus::Expired,
            pending_approval: false,
            expires_at,
            limitation: Some("consent_expired"),
        }
    } else if additional_approval
        || joined.contains("pending")
        || joined.contains("awaiting")
        || joined.contains("waiting")
        || joined.contains("connecting")
    {
        PluggyItemState {
            status: ConsentStatus::Pending,
            pending_approval: additional_approval
                || joined.contains("awaiting")
                || joined.contains("waiting"),
            expires_at,
            limitation: Some("pending_authorization"),
        }
    } else if joined.contains("error")
        || joined.contains("fail")
        || joined.contains("reject")
        || joined.contains("denied")
    {
        PluggyItemState {
            status: ConsentStatus::Pending,
            pending_approval: false,
            expires_at,
            limitation: Some("authorization_failed"),
        }
    } else if joined.contains("success")
        || joined.contains("updated")
        || joined.contains("active")
        || joined.contains("authoriz")
        || joined.contains("complet")
    {
        PluggyItemState {
            status: ConsentStatus::Active,
            pending_approval: false,
            expires_at,
            limitation: None,
        }
    } else {
        PluggyItemState {
            status: ConsentStatus::Pending,
            pending_approval: additional_approval,
            expires_at,
            limitation: Some("pending_authorization"),
        }
    };
    if state.expires_at.is_some_and(|expiry| expiry <= now)
        && state.status != ConsentStatus::Revoked
    {
        state.status = ConsentStatus::Expired;
        state.pending_approval = false;
        state.limitation = Some("consent_expired");
    }
    state
}

pub fn apply_item_state(consent: &mut BankingConsent, state: &PluggyItemState, now: i64) {
    consent.pending_approval = state.pending_approval;
    if state.expires_at.is_some() {
        consent.expires_at = state.expires_at;
    }
    match state.status {
        ConsentStatus::Revoked => consent.revoke(now),
        ConsentStatus::Expired => {
            consent.status = ConsentStatus::Expired;
            if consent.expires_at.is_none() {
                consent.expires_at = Some(now);
            }
        }
        ConsentStatus::Pending => {
            consent.status = ConsentStatus::Pending;
        }
        ConsentStatus::Active => {
            if consent.allowed_accounts.is_empty() {
                consent.status = ConsentStatus::Pending;
                consent.pending_approval = false;
            } else {
                consent.status = ConsentStatus::Active;
                consent.revoked_at = None;
            }
        }
    }
}

