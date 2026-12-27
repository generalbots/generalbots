//! Pure banking consent and read-only capability rules (#4386, #4388,
//! #4391, #4392, #4393).
//!
//! This module intentionally depends on the standard library only so the
//! invariants can be exercised by the offline Rust `botcheck` harness without
//! a database, Vault or network. The HTTP and persistence layers reuse the
//! same rules before every read, renewal, callback and job.

use std::collections::BTreeSet;
use std::fmt;

/// Providers that feed bank statements into the shared importer.
pub const BANKING_PROVIDER_SLUGS: [&str; 4] = ["pluggy", "plaid", "truelayer", "wise"];

const FORBIDDEN_SCOPE_FRAGMENTS: [&str; 13] = [
    "transfer",
    "payment",
    "payments",
    "pix",
    "mandate",
    "write",
    "create",
    "update",
    "delete",
    "refund",
    "withdraw",
    "funding",
    "money_movement",
];

const FORBIDDEN_ACTION_FRAGMENTS: [&str; 14] = [
    "transfer",
    "payment",
    "pix",
    "mandate",
    "write",
    "create",
    "update",
    "delete",
    "refund",
    "withdraw",
    "cancel",
    "send",
    "initiate",
    "move",
];

const READ_SCOPE_RESOURCES: [&str; 6] = [
    "account",
    "balance",
    "transaction",
    "statement",
    "profile",
    "openid",
];

/// Read-only failures. Every variant maps to a user-facing state without
/// echoing provider secrets or full account identifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BankingError {
    ScopeNotReadOnly(String),
    ConsentNotActive,
    ConsentExpired,
    ConsentRevoked,
    WorkspaceMismatch,
    AccountNotAuthorized,
    AccountExpansionDenied,
    CallbackMismatch,
    CallbackReused,
    CallbackExpired,
    EmptyAccountSelection,
    ActionNotReadOnly(String),
    MissingRequiredScope(String),
    StatementPermissionRequired,
}

impl fmt::Display for BankingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ScopeNotReadOnly(scope) => write!(formatter, "scope is not read-only: {scope}"),
            Self::ConsentNotActive => formatter.write_str("banking consent is not active"),
            Self::ConsentExpired => formatter.write_str("banking consent expired"),
            Self::ConsentRevoked => formatter.write_str("banking consent was revoked"),
            Self::WorkspaceMismatch => formatter.write_str("connection belongs to another workspace"),
            Self::AccountNotAuthorized => formatter.write_str("account is not in the authorized set"),
            Self::AccountExpansionDenied => {
                formatter.write_str("reauthorization cannot expand the selected accounts")
            }
            Self::CallbackMismatch => formatter.write_str("authorization callback does not match"),
            Self::CallbackReused => formatter.write_str("authorization state was already used"),
            Self::CallbackExpired => formatter.write_str("authorization state expired"),
            Self::EmptyAccountSelection => formatter.write_str("select at least one account"),
            Self::ActionNotReadOnly(action) => {
                write!(formatter, "feed action is not read-only: {action}")
            }
            Self::StatementPermissionRequired => {
                formatter.write_str("statement read scope is not authorized")
            }
            Self::MissingRequiredScope(scope) => {
                write!(formatter, "missing required read scope: {scope}")
            }
        }
    }
}

impl std::error::Error for BankingError {}

/// Tenant and owner identity a grant is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBinding {
    pub org_id: String,
    pub branch_id: String,
    pub bot_id: String,
    pub owner_user_id: String,
}

/// Whether the slug is one of the shipped banking feed providers.
pub fn is_banking_provider(slug: &str) -> bool {
    BANKING_PROVIDER_SLUGS
        .iter()
        .any(|provider| provider.eq_ignore_ascii_case(slug.trim()))
}

/// A scope is read-only when it names a read capability and contains no
/// transfer, payment, mandate or mutation fragment.
pub fn is_read_only_scope(scope: &str) -> bool {
    let normalized = scope.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    if FORBIDDEN_SCOPE_FRAGMENTS
        .iter()
        .any(|fragment| normalized.contains(fragment))
    {
        return false;
    }
    let reads = normalized.contains("read")
        || normalized.starts_with("read")
        || normalized.ends_with(":ro")
        || matches!(
            normalized.as_str(),
            "accounts"
                | "account"
                | "balance"
                | "balances"
                | "transaction"
                | "transactions"
                | "offline_access"
        );
    let resource = READ_SCOPE_RESOURCES
        .iter()
        .any(|resource| normalized.contains(resource))
        || normalized == "offline_access";
    reads && resource
}

/// Read-only scopes every banking provider must return before a grant may
/// become active. A provider that omits or downgrades one is never treated as
/// a complete grant.
pub fn required_read_scopes(provider: &str) -> &'static [&'static str] {
    if provider.trim().eq_ignore_ascii_case("wise") {
        &["accounts.read", "statements.read"]
    } else if provider.trim().eq_ignore_ascii_case("truelayer") {
        // TrueLayer Data API v1 read-only consent tokens (#4392).
        &["accounts", "balance", "transactions"]
    } else if is_banking_provider(provider) {
        &["accounts.read", "transactions.read"]
    } else {
        &["accounts.read"]
    }
}

/// Rejects any grant that could move money or mutate provider data.
pub fn validate_read_only_scopes(scopes: &[String]) -> Result<(), BankingError> {
    if scopes.is_empty() {
        return Err(BankingError::ScopeNotReadOnly(
            "at least one read scope is required".to_string(),
        ));
    }
    for scope in scopes {
        if !is_read_only_scope(scope) {
            return Err(BankingError::ScopeNotReadOnly(scope.clone()));
        }
    }
    Ok(())
}

/// Validates read-only scopes and requires every scope the provider needs for
/// the selected read-only feed.
pub fn validate_required_scopes(provider: &str, scopes: &[String]) -> Result<(), BankingError> {
    validate_read_only_scopes(scopes)?;
    for required in required_read_scopes(provider) {
        if !scopes
            .iter()
            .any(|scope| scope.trim().eq_ignore_ascii_case(required))
        {
            return Err(BankingError::MissingRequiredScope((*required).to_string()));
        }
    }
    Ok(())
}

/// Splits a provider `scope` string into normalized scope tokens.
pub fn parse_scope_list(raw: &str) -> Vec<String> {
    raw.split(|character: char| character.is_whitespace() || character == ',' || character == '+')
        .map(str::trim)
        .filter(|scope| !scope.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether every requested account is already part of the authorized set.
pub fn accounts_within_grant(authorized: &[String], requested: &[String]) -> bool {
    requested
        .iter()
        .all(|account| authorized.iter().any(|allowed| allowed == account))
}

/// Whether an action is a read operation safe for a banking feed. The match
/// is deliberately deny-by-default: unknown verbs are not admitted unless
/// they are an explicit read/list/get/status shape.
pub fn is_read_only_action(action: &str) -> bool {
    let normalized = action.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    if FORBIDDEN_ACTION_FRAGMENTS
        .iter()
        .any(|fragment| normalized.contains(fragment))
    {
        return false;
    }
    let last = normalized.rsplit('.').next().unwrap_or(normalized.as_str());
    matches!(
        last,
        "list" | "get" | "search" | "read" | "status" | "accounts" | "balances" | "transactions"
            | "statements"
    )
}

/// Server-side guard used before dispatching a provider action for a banking
/// connection. A read-only feed connection may never inherit a transfer scope.
pub fn action_allowed_for_feed(
    provider: &str,
    action: &str,
    read_only_feed: bool,
) -> Result<(), BankingError> {
    if (read_only_feed || is_banking_provider(provider)) && !is_read_only_action(action) {
        return Err(BankingError::ActionNotReadOnly(action.to_string()));
    }
    Ok(())
}

/// Mask an account label or number, retaining only the last four
/// alphanumeric characters. Very short identifiers are fully masked.
pub fn mask_account(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    if compact.len() <= 4 {
        return "••••".to_string();
    }
    let tail: String = compact
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("•••• {tail}")
}

/// Active state of a consent grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentStatus {
    Pending,
    Active,
    Revoked,
    Expired,
}

impl ConsentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
        }
    }
}

/// Provider authorization evidence supplied by the hosted consent flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentGrant {
    pub institution_id: Option<String>,
    pub institution_name: Option<String>,
    pub accounts: Vec<String>,
    pub scopes: Vec<String>,
    pub expires_at: Option<i64>,
    /// Provider item identifier (for example a Pluggy Item id). Kept distinct
    /// from the connector, consent and selected account identifiers.
    pub item_id: Option<String>,
    /// Provider institution connector identifier.
    pub connector_id: Option<String>,
    /// Provider consent identifier.
    pub consent_id: Option<String>,
}

/// Consent bound to one workspace/bot/owner and a selected account set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankingConsent {
    pub connection_id: String,
    pub binding: WorkspaceBinding,
    pub provider_slug: String,
    pub environment: String,
    pub institution_id: Option<String>,
    pub institution_name: Option<String>,
    pub allowed_accounts: Vec<String>,
    pub granted_scopes: Vec<String>,
    pub expires_at: Option<i64>,
    pub consent_revision: u64,
    pub status: ConsentStatus,
    pub revoked_at: Option<i64>,
    pub last_verified_statement_start: Option<String>,
    pub last_verified_statement_end: Option<String>,
    pub last_verified_statement_currency: Option<String>,
    pub last_verified_statement_at: Option<i64>,
    pub last_statement_outcome: Option<String>,
    pub last_statement_error: Option<String>,
    pub provider_revocation_pending: bool,
    pub provider_item_id: Option<String>,
    pub provider_connector_id: Option<String>,
    pub provider_consent_id: Option<String>,
    pub pending_approval: bool,
}

impl BankingConsent {
    pub fn new_pending(
        connection_id: &str,
        binding: WorkspaceBinding,
        provider_slug: &str,
        environment: &str,
        _now: i64,
    ) -> Self {
        Self {
            connection_id: connection_id.to_string(),
            binding,
            provider_slug: provider_slug.to_ascii_lowercase(),
            environment: environment.to_ascii_lowercase(),
            institution_id: None,
            institution_name: None,
            allowed_accounts: Vec::new(),
            granted_scopes: Vec::new(),
            expires_at: None,
            consent_revision: 0,
            status: ConsentStatus::Pending,
            revoked_at: None,
            provider_revocation_pending: false,
            last_verified_statement_start: None,
            last_verified_statement_end: None,
            last_verified_statement_currency: None,
            last_verified_statement_at: None,
            last_statement_outcome: None,
            last_statement_error: None,
            provider_item_id: None,
            provider_connector_id: None,
            provider_consent_id: None,
            pending_approval: false,
        }
    }

    /// Activates a newly authorized grant. Persisted provider secrets stay in
    /// Vault; this record only holds minimum metadata.
    pub fn activate(&mut self, now: i64, mut grant: ConsentGrant) -> Result<(), BankingError> {
        validate_read_only_scopes(&grant.scopes)?;
        let selected = clean_accounts(std::mem::take(&mut grant.accounts))?;
        apply_provider_refs(
            &mut self.provider_item_id,
            &mut self.provider_connector_id,
            &mut self.provider_consent_id,
            &grant,
        );
        self.institution_id = grant.institution_id.map(|value| value.trim().to_string());
        self.institution_name = grant.institution_name.map(|value| value.trim().to_string());
        self.allowed_accounts = selected;
        self.granted_scopes = grant.scopes;
        self.expires_at = grant.expires_at;
        self.pending_approval = false;
        self.consent_revision = self.consent_revision.saturating_add(1);
        self.status = ConsentStatus::Active;
        self.revoked_at = None;
        if let Some(expiry) = self.expires_at {
            if expiry <= now {
                self.status = ConsentStatus::Expired;
            }
        }
        Ok(())
    }

    /// Renewal/reauthorization: the selected account set may only shrink or
    /// stay the same, never silently expand. A revoked consent needs a fresh
    /// grant instead of renewal.
    pub fn reauthorize(&mut self, now: i64, mut grant: ConsentGrant) -> Result<(), BankingError> {
        if self.status == ConsentStatus::Revoked || self.revoked_at.is_some() {
            return Err(BankingError::ConsentRevoked);
        }
        validate_read_only_scopes(&grant.scopes)?;
        let requested = clean_accounts(std::mem::take(&mut grant.accounts))?;
        let existing: BTreeSet<&str> = self
            .allowed_accounts
            .iter()
            .map(String::as_str)
            .collect();
        if requested
            .iter()
            .any(|account| !existing.contains(account.as_str()))
        {
            return Err(BankingError::AccountExpansionDenied);
        }
        apply_provider_refs(
            &mut self.provider_item_id,
            &mut self.provider_connector_id,
            &mut self.provider_consent_id,
            &grant,
        );
        if let Some(institution_id) = grant.institution_id {
            self.institution_id = Some(institution_id);
        }
        if let Some(institution_name) = grant.institution_name {
            self.institution_name = Some(institution_name);
        }
        self.allowed_accounts = requested;
        self.granted_scopes = grant.scopes;
        self.expires_at = grant.expires_at;
        self.pending_approval = false;
        self.consent_revision = self.consent_revision.saturating_add(1);
        self.status = ConsentStatus::Active;
        self.revoked_at = None;
        if let Some(expiry) = self.expires_at {
            if expiry <= now {
                self.status = ConsentStatus::Expired;
            }
        }
        Ok(())
    }

    pub fn revoke(&mut self, now: i64) {
        if self.status != ConsentStatus::Revoked {
            self.consent_revision = self.consent_revision.saturating_add(1);
        }
        self.status = ConsentStatus::Revoked;
        self.revoked_at = Some(self.revoked_at.unwrap_or(now));
    }

    pub fn effective_status(&self, now: i64) -> ConsentStatus {
        if self.status == ConsentStatus::Revoked || self.revoked_at.is_some() {
            return ConsentStatus::Revoked;
        }
        if let Some(expiry) = self.expires_at {
            if expiry <= now {
                return ConsentStatus::Expired;
            }
        }
        self.status
    }

    pub fn is_active(&self, now: i64) -> bool {
        self.effective_status(now) == ConsentStatus::Active
    }

    /// Every read, renewal and job must pass the exact workspace + owner check.
    pub fn authorize_use(&self, binding: &WorkspaceBinding, now: i64) -> Result<(), BankingError> {
        if self.binding != *binding {
            return Err(BankingError::WorkspaceMismatch);
        }
        match self.effective_status(now) {
            ConsentStatus::Active => Ok(()),
            ConsentStatus::Expired => Err(BankingError::ConsentExpired),
            ConsentStatus::Revoked => Err(BankingError::ConsentRevoked),
            ConsentStatus::Pending => Err(BankingError::ConsentNotActive),
        }
    }

    pub fn authorize_account(
        &self,
        binding: &WorkspaceBinding,
        account_ref: &str,
        now: i64,
    ) -> Result<(), BankingError> {
        self.authorize_use(binding, now)?;
        if self.allowed_accounts.iter().any(|account| account == account_ref) {
            Ok(())
        } else {
            Err(BankingError::AccountNotAuthorized)
        }
    }

    /// Recheck a batch of selected accounts at commit time. Imports must not
    /// commit rows fetched under an older, broader account selection.
    pub fn authorize_accounts(
        &self,
        binding: &WorkspaceBinding,
        account_refs: &[String],
        now: i64,
    ) -> Result<(), BankingError> {
        self.authorize_use(binding, now)?;
        if account_refs.is_empty()
            || account_refs
                .iter()
                .any(|account| !self.allowed_accounts.iter().any(|allowed| allowed == account))
        {
            return Err(BankingError::AccountNotAuthorized);
        }
        Ok(())
    }

    /// Statement reads require their own read-only statement scope. A legacy
    /// balance-only grant stays valid for balance reads but cannot be used to
    /// silently widen into statement history without explicit authorization.
    pub fn authorize_statements(
        &self,
        binding: &WorkspaceBinding,
        now: i64,
    ) -> Result<(), BankingError> {
        self.authorize_use(binding, now)?;
        let has_statement_scope = self.granted_scopes.iter().any(|scope| {
            is_read_only_scope(scope)
                && scope.trim().to_ascii_lowercase().contains("statement")
        });
        if has_statement_scope {
            Ok(())
        } else {
            Err(BankingError::StatementPermissionRequired)
        }
    }
}

#[cfg(test)]
mod selected_account_tests {
    use super::*;

    fn grant(accounts: &[&str]) -> ConsentGrant {
        ConsentGrant {
            institution_id: Some("institution-1".to_string()),
            institution_name: Some("Test Bank".to_string()),
            accounts: accounts.iter().map(|value| (*value).to_string()).collect(),
            scopes: vec!["transactions_read".to_string()],
            expires_at: None,
            item_id: None,
            connector_id: None,
            consent_id: None,
        }
    }

    #[test]
    fn old_import_selection_fails_after_consent_is_narrowed() {
        let binding = WorkspaceBinding {
            org_id: "org-1".to_string(),
            branch_id: "branch-1".to_string(),
            bot_id: "bot-1".to_string(),
            owner_user_id: "owner-1".to_string(),
        };
        let mut consent = BankingConsent::new_pending(
            "connection-1",
            binding.clone(),
            "plaid",
            "sandbox",
            10,
        );
        consent.activate(11, grant(&["checking-a", "checking-b"])).unwrap();
        consent
            .reauthorize(12, grant(&["checking-b"]))
            .unwrap();

        let old_selection = vec!["checking-a".to_string(), "checking-b".to_string()];
        assert_eq!(
            consent.authorize_accounts(&binding, &old_selection, 13),
            Err(BankingError::AccountNotAuthorized)
        );
        assert!(consent.authorize_accounts(&binding, &old_selection[1..], 13).is_ok());
    }
}

fn apply_provider_refs(
    item_id: &mut Option<String>,
    connector_id: &mut Option<String>,
    consent_id: &mut Option<String>,
    grant: &ConsentGrant,
) {
    if let Some(value) = grant.item_id.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        *item_id = Some(value.to_string());
    }
    if let Some(value) = grant
        .connector_id
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        *connector_id = Some(value.to_string());
    }
    if let Some(value) = grant
        .consent_id
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        *consent_id = Some(value.to_string());
    }
}

fn clean_accounts(accounts: Vec<String>) -> Result<Vec<String>, BankingError> {
    let mut seen = BTreeSet::new();
    let mut cleaned = Vec::new();
    for account in accounts {
        let trimmed = account.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            cleaned.push(trimmed.to_string());
        }
    }
    if cleaned.is_empty() {
        return Err(BankingError::EmptyAccountSelection);
    }
    Ok(cleaned)
}

/// Request context carried by a short-lived authorization state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationContext {
    pub session_id: String,
    pub binding: WorkspaceBinding,
    pub provider_slug: String,
}

/// Short-lived authorization request bound to the initiating session, tenant,
/// provider and owner. Consumed exactly once by the callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingAuthorization {
    pub state_id: String,
    pub context: AuthorizationContext,
    pub expires_at: i64,
    pub used: bool,
}

impl PendingAuthorization {
    pub fn new(
        state_id: &str,
        mut context: AuthorizationContext,
        now: i64,
        ttl_seconds: i64,
    ) -> Self {
        context.provider_slug = context.provider_slug.trim().to_ascii_lowercase();
        Self {
            state_id: state_id.to_string(),
            context,
            expires_at: now + ttl_seconds.max(1),
            used: false,
        }
    }

    pub fn consume(
        &mut self,
        now: i64,
        context: &AuthorizationContext,
    ) -> Result<(), BankingError> {
        if self.used {
            return Err(BankingError::CallbackReused);
        }
        if now > self.expires_at {
            return Err(BankingError::CallbackExpired);
        }
        let provider_matches =
            self.context.provider_slug.eq_ignore_ascii_case(&context.provider_slug);
        if self.context.session_id != context.session_id
            || self.context.binding != context.binding
            || !provider_matches
        {
            return Err(BankingError::CallbackMismatch);
        }
        self.used = true;
        Ok(())
    }
}

/// Minimum public metadata for bank feed connections. No token, password,
/// raw statement or full account number is ever represented here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankingProviderInfo {
    pub slug: &'static str,
    pub label: &'static str,
    pub environments: &'static [&'static str],
    pub regions: &'static [&'static str],
    pub currencies: &'static [&'static str],
    pub read_actions: &'static [&'static str],
}

pub const BANKING_PROVIDERS: [BankingProviderInfo; 4] = [
    BankingProviderInfo {
        slug: "pluggy",
        label: "Pluggy Open Finance",
        environments: &["sandbox", "production"],
        regions: &["BR"],
        currencies: &["BRL"],
        read_actions: &["accounts.list", "balances.get", "transactions.list"],
    },
    BankingProviderInfo {
        slug: "plaid",
        label: "Plaid",
        environments: &["sandbox", "production"],
        regions: &["US", "CA"],
        currencies: &["USD", "CAD"],
        read_actions: &["accounts.list", "balances.get", "transactions.list"],
    },
    BankingProviderInfo {
        slug: "truelayer",
        label: "TrueLayer",
        environments: &["sandbox", "production"],
        regions: &[
            "GB", "IE", "FR", "DE", "NL", "BE", "ES", "IT", "PT", "FI", "AT",
        ],
        currencies: &["GBP", "EUR"],
        read_actions: &["accounts.list", "balances.get", "transactions.list"],
    },
    BankingProviderInfo {
        slug: "wise",
        label: "Wise",
        environments: &["live"],
        regions: &["GLOBAL"],
        currencies: &["BRL", "EUR", "GBP", "USD"],
        read_actions: &["accounts.list", "balances.get", "transactions.list", "statements.list"],
    },
];

pub fn provider_info(slug: &str) -> Option<&'static BankingProviderInfo> {
    BANKING_PROVIDERS
        .iter()
        .find(|info| info.slug.eq_ignore_ascii_case(slug.trim()))
}

/// Sanitized connection audit metadata for a consent decision.
pub fn consent_event_metadata(
    consent: &BankingConsent,
    reason: &str,
) -> Vec<(&'static str, String)> {
    vec![
        ("provider", consent.provider_slug.clone()),
        ("environment", consent.environment.clone()),
        (
            "institution",
            consent
                .institution_name
                .clone()
                .or_else(|| consent.institution_id.clone())
                .unwrap_or_default(),
        ),
        ("account_count", consent.allowed_accounts.len().to_string()),
        ("scope_count", consent.granted_scopes.len().to_string()),
        ("consent_revision", consent.consent_revision.to_string()),
        ("status", consent.status.as_str().to_string()),
        ("reason", reason.to_string()),
    ]
}
