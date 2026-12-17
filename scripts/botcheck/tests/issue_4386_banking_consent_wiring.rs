//! Offline Rust botcheck source wiring for #4386 — read-only banking consent
//! bound to the authorized workspace and selected accounts.
//!
//! Verifies the durable migration/botschema pair, hosted consent flow,
//! dispatch/refresh/handoff guards, revocation semantics, UI states and all
//! ten Fluent locale catalogs. Pure consent rules are covered by
//! `issue_4386_banking_consent_binding.rs`.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const CONSENT_KEYS: [&str; 22] = [
    "integrations-banking-consent-panel-title =",
    "integrations-banking-active-detail =",
    "integrations-banking-workspace-context =",
    "integrations-banking-status-active =",
    "integrations-banking-status-pending =",
    "integrations-banking-status-expired =",
    "integrations-banking-status-revoked =",
    "integrations-banking-status-denied =",
    "integrations-banking-status-failed =",
    "integrations-banking-authorize =",
    "integrations-banking-reconnect =",
    "integrations-banking-renew =",
    "integrations-banking-revoke =",
    "integrations-banking-revoke-confirm =",
    "integrations-banking-vault-unavailable =",
    "integrations-banking-provider-revocation-pending =",
    "integrations-banking-expires =",
    "integrations-banking-expired =",
    "integrations-banking-affected-accounts =",
    "integrations-banking-scopes =",
    "integrations-banking-import-permission =",
    "integrations-oauth-partial =",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn durable_migration_and_schema_own_consent_tables() {
    let up = read("botserver/migrations/6.10.7-banking-consent/up.sql");
    for needle in [
        "CREATE TABLE IF NOT EXISTS banking_consents",
        "CREATE TABLE IF NOT EXISTS banking_authorization_requests",
        "connection_id UUID NOT NULL UNIQUE REFERENCES integration_connections(id)",
        "owner_user_id UUID NOT NULL",
        "allowed_accounts JSONB NOT NULL",
        "granted_scopes JSONB NOT NULL",
        "consent_revision BIGINT NOT NULL",
        "provider_revocation_pending BOOLEAN NOT NULL",
        "pkce_verifier TEXT NOT NULL",
        "session_id TEXT NOT NULL",
        "consent_expires_at TIMESTAMPTZ",
        "used_at TIMESTAMPTZ",
        "Rollback:",
    ] {
        contains(&up, needle, "consent migration");
    }
    let down = read("botserver/migrations/6.10.7-banking-consent/down.sql");
    contains(&down, "DROP TABLE IF EXISTS banking_authorization_requests", "rollback requests");
    contains(&down, "DROP TABLE IF EXISTS banking_consents", "rollback consents");
    let schema = read("botschema/src/banking.rs");
    for needle in [
        "banking_consents (id)",
        "banking_authorization_requests (id)",
        "provider_revocation_pending -> Bool",
        "requested_accounts -> Jsonb",
        "pkce_verifier -> Text",
    ] {
        contains(&schema, needle, "botschema consent table");
    }
    let banking = read("botserver/crates/botintegrations/src/banking.rs");
    excludes(&banking, "CREATE TABLE", "no runtime table creation");
    excludes(&banking, "CREATE INDEX", "no runtime index creation");
    contains(&banking, "pub fn ensure_schema", "legacy no-op stays callable");
    contains(&banking, "pub fn load_consent", "owner-scoped consent load");
    contains(&banking, "owner_user_id = $4", "consent reads are owner scoped");
    contains(&banking, "provider_revocation_pending", "revocation cleanup progress persisted");
}

#[test]
fn hosted_flow_enforces_state_pkce_scopes_accounts_and_vault() {
    let flow = read("botserver/crates/botintegrations/src/banking_consent_flow.rs");
    for needle in [
        "AUTHORIZATION_TTL_SECONDS",
        "sign_state",
        "BankingStateClaims",
        "pkce_challenge",
        "insert_request",
        "validate_required_scopes",
        "accounts_within_grant",
        "renew_only && revoked",
        "reauthorization cannot expand the selected accounts",
        "banking.consent_requested",
        "authorization_url",
    ] {
        contains(&flow, needle, "consent start flow");
    }
    let common = read("botserver/crates/botintegrations/src/banking_consent_flow/common.rs");
    for needle in [
        "Permission::IntegrationsCanConnectSources",
        "safe_return_to",
        "Sha256::digest(raw.as_bytes())",
        "URL_SAFE_NO_PAD.encode(digest)",
        "session:",
        "x-forwarded-proto",
    ] {
        contains(&common, needle, "consent flow helpers");
    }
    let state = read("botserver/crates/botintegrations/src/banking_state.rs");
    for needle in [
        "pub struct BankingStateClaims",
        "pub s: String",
        "pub c: Option<Uuid>",
        "constant_time::eq_str",
        "claims.exp <= now || claims.exp < claims.t",
        "pub fn sign_state",
        "pub fn verify_state",
    ] {
        contains(&state, needle, "signed banking state");
    }
    let token = read("botserver/crates/botintegrations/src/banking_consent_flow/token.rs");
    for needle in [
        "\"code_verifier\"",
        "\"authorization_code\"",
        "scopes_from_token_body",
        "accounts_from_value",
        "accounts_from_query",
    ] {
        contains(&token, needle, "provider token exchange");
    }
    let callback = read("botserver/crates/botintegrations/src/banking_consent_flow/callback.rs");
    for needle in [
        "verify_state(raw_state, now.timestamp())",
        "claims.o != scope.org_id",
        "claims.s != session_id",
        "pending.session_id != session_id",
        "consume_request",
        "banking.consent_replay",
        "banking.consent_expired",
        "banking.consent_denied",
        "validate_required_scopes",
        "accounts_within_grant",
        "banking.consent_partial",
        "no authorized account was returned",
        "revoked while authorization was in flight",
        "reauthorization cannot expand the selected accounts",
    ] {
        contains(&callback, needle, "consent callback guard");
    }
    let activate = read("botserver/crates/botintegrations/src/banking_consent_flow/activate.rs");
    for needle in [
        "state.vault.store",
        "state.vault.load_strict",
        "banking.vault_failed",
        "credential_version = credential_version + 1",
        "finish_request(tx, scope, pending.id, \"consumed\"",
        "banking.consent_authorized",
        "provider_revocation_pending = false",
    ] {
        contains(&activate, needle, "consent activation");
    }
    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    for needle in ["banking/consent", "banking/renew", "banking/revoke", "banking/callback"] {
        contains(&routes, needle, "consent route mounted");
    }
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    contains(&inventory, "/banking/callback", "callback route inventoried");
}

#[test]
fn dispatch_refresh_jobs_handoffs_and_revocation_are_guarded() {
    let banking = read("botserver/crates/botintegrations/src/banking.rs");
    for needle in [
        "pub fn authorize_provider_action",
        "action_allowed_for_feed",
        "authorize_use",
        "authorize_account",
        "ERR_ACCOUNT_NOT_AUTHORIZED",
        "pub fn filter_provider_outcome",
        "mask_account_fields",
        "account_number",
        "iban",
        "pub fn active_consent_for_connection",
    ] {
        contains(&banking, needle, "dispatch guard");
    }
    let top = read("botserver/crates/botintegrations/src/banking_consent_flow.rs");
    contains(&top, "UPDATE integration_automations SET enabled = FALSE", "revoke disables automations");
    contains(&top, "banking.consent_revoked", "revoke audited");
    contains(&top, "banking.provider_revocation", "provider revocation progress audited");
    contains(&top, "local grant revoked; provider credential cleanup pending", "vault failure keeps progress");
    let providers = read("botserver/crates/botintegrations/src/providers/scrub_embedded_tokens.rs");
    contains(&providers, "authorize_provider_action(", "action dispatch checks consent");
    contains(&providers, "filter_provider_outcome", "outcome filtered to allowed accounts");
    contains(&providers, "redact_credentials", "credentials scrubbed");
    let mod_rs = read("botserver/crates/botintegrations/src/providers/mod.rs");
    contains(&mod_rs, "ERR_ACCOUNT_NOT_AUTHORIZED", "account denial sentinel");
    let actions = read("botserver/crates/botintegrations/src/handlers_actions.rs");
    contains(&actions, "ERR_ACCOUNT_NOT_AUTHORIZED", "account denial maps to HTTP 403");
    let refresh = read("botserver/crates/botintegrations/src/token_refresh.rs");
    for needle in [
        "pg_try_advisory_lock",
        "pg_advisory_unlock",
        "refresh_still_authorized",
        "credential_version = $3",
        "WHERE id = $1 AND status = 'active'",
        "if !refresh_still_authorized(state, row)",
        "configuration, credential_version",
    ] {
        contains(&refresh, needle, "serialized guarded refresh");
    }
    let runtime = read("botserver/crates/botintegrations/src/runtime_credentials.rs");
    contains(&runtime, "active_consent_for_connection(&mut conn, row.id, now)", "runtime handoff requires consent");
    let mentions = read("botserver/crates/botintegrations/src/handlers_mentions.rs");
    contains(&mentions, "active_consent_for_connection(&mut conn, row.id, now)", "mentions require consent");
    let callback = read("botserver/crates/botintegrations/src/oauth/callback.rs");
    contains(&callback, "validate_token_scopes", "oauth callback rejects write scopes");
    contains(&callback, "record_pending_consent", "oauth callback starts pending consent");
    let helper = read("botserver/crates/botintegrations/src/oauth/banking_callback.rs");
    contains(&helper, "validate_required_scopes", "required read scopes enforced");
    let config = read("botserver/crates/botintegrations/src/oauth/provider_config.rs");
    contains(&config, "accounts balance transactions offline_access", "read-only TrueLayer scopes");
}

#[test]
fn consent_ui_and_all_ten_locales_expose_lifecycle_states() {
    let html = read("botui/ui/suite/integrations/integrations.html");
    contains(&html, "09_banking_consent.js", "consent UI module loaded");
    let ui = read("botui/ui/suite/integrations/modules/09_banking_consent.js");
    for needle in [
        "data-action=\"start-banking-consent\"",
        "data-action=\"revoke-banking-consent\"",
        "data-banking-consent-section",
        "data-banking-consent-state",
        "data-banking-consent-status",
        "role=\"status\" aria-live=\"polite\"",
        "integrations-banking-revoke-confirm",
        "integrations-banking-vault-unavailable",
        "integrations-banking-provider-revocation-pending",
        "bankingEffectiveStatus",
        "bankingStatusLabel",
        "window.gbT",
    ] {
        contains(&ui, needle, "consent UI control");
    }
    for hidden in ["allowed_accounts", "access_token", "pkce_verifier", "session_id"] {
        excludes(&ui, hidden, "UI never reads raw account or credential fields");
    }
    let render = read("botui/ui/suite/integrations/modules/02_render.js");
    contains(&render, "bankingConnectionActions", "connected row uses consent actions");
    let panel = read("botui/ui/suite/integrations/modules/03_details_panel.js");
    contains(&panel, "renderBankingConsentPanel", "details panel renders consent section");
    let detail = read("botui/ui/suite/integrations/modules/03d_banking_detail.js");
    contains(&detail, "start-banking-consent", "banking detail starts consent workflow");
    let state = read("botui/ui/suite/integrations/modules/01_state.js");
    contains(&state, "banking_authorization:", "connected row keeps latest authorization state");
    let events = read("botui/ui/suite/integrations/modules/04_events_b.js");
    contains(&events, "start-banking-consent", "consent action dispatched");
    contains(&events, "revoke-banking-consent", "revoke action dispatched");
    contains(&events, "integrations-oauth-partial", "partial callback outcome shown");
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in CONSENT_KEYS {
            contains(&catalog, key, "localized consent key");
        }
        contains(&catalog, "{ $when }", "expiry placeholder localized");
    }
}
