//! Offline Rust botcheck regression for #4392 (TrueLayer UK/EU bank feeds).
//!
//! Verifies the TrueLayer Data API v1 policy, explicit market allowlist,
//! read-only OAuth scopes, DST-aware day mapping, overlap windows, shared
//! importer normalization, consent expiry handling and connection detail UI.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const BANKING_KEYS: [&str; 16] = [
    "integrations-banking-connection-title =",
    "integrations-banking-institution =",
    "integrations-banking-consent-condition =",
    "integrations-banking-data-freshness =",
    "integrations-banking-freshness-fresh =",
    "integrations-banking-freshness-pending =",
    "integrations-banking-freshness-stale =",
    "integrations-banking-freshness-expired =",
    "integrations-banking-freshness-revoked =",
    "integrations-banking-freshness-never =",
    "integrations-banking-next-action =",
    "integrations-banking-action-sync =",
    "integrations-banking-action-renew =",
    "integrations-banking-action-reconnect =",
    "integrations-banking-action-select-accounts =",
    "integrations-banking-action-none =",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) => format!("__read_error__ {}: {error}", path.display()),
    }
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn excludes(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn truelayer_uses_data_api_v1_with_explicit_markets_and_read_only_scopes() {
    let lib = read("botserver/crates/botbanking/src/lib.rs");
    contains(&lib, "pub mod truelayer;", "TrueLayer policy module declared");
    contains(&lib, "pub mod truelayer_eligibility;", "TrueLayer eligibility declared");
    contains(&lib, "pub mod truelayer_import;", "TrueLayer import normalization declared");

    let policy = read("botserver/crates/botbanking/src/truelayer.rs");
    contains(&policy, "pub const API_VERSION: &str = \"v1\";", "Data API v1 recorded");
    contains(
        &policy,
        "https://api.truelayer.com/data/v1",
        "TrueLayer Data API base URL",
    );
    contains(&policy, "https://auth.truelayer.com/", "hosted consent origin");
    contains(&policy, "\"accounts\"", "accounts read scope present");
    contains(&policy, "\"balance\"", "balance read scope present");
    contains(&policy, "\"transactions\"", "transactions read scope present");
    contains(&policy, "SUPPORTED_COUNTRIES", "explicit deployment allowlist");
    contains(&policy, "\"GB\"", "UK market enabled");
    contains(&policy, "\"FR\"", "EU market enabled");
    contains(&policy, "\"Europe/London\"", "UK reporting timezone");
    contains(&policy, "\"Europe/Berlin\"", "EU reporting timezone");
    excludes(&policy, "regions: &[\"GB\", \"EU\"]", "no blanket EU availability");
    contains(&policy, "chrono_tz::Tz", "DSN-aware timezone conversion");
    contains(&policy, "local_booking_date", "local booking date mapping");
    contains(&policy, "local_day_bounds", "DST-aware day bounds");
    contains(&policy, "retrieval_window", "overlapping retrieval window helper");
    contains(&policy, "overlap", "overlap re-fetches boundary rows");
    contains(&policy, "masked_account", "account masking helper");
    contains(&policy, "mask_text", "transaction reference masking");

    let oauth = read("botserver/crates/botintegrations/src/oauth/provider_config.rs");
    contains(&oauth, "\"truelayer\"", "TrueLayer OAuth provider configured");
    contains(&oauth, "connect/token", "TrueLayer token endpoint configured");
    contains(
        &oauth,
        "accounts balance transactions offline_access",
        "only read-only TrueLayer scopes requested",
    );
}

#[test]
fn truelayer_normalizes_direction_pending_and_shared_importer_identity() {
    let import = read("botserver/crates/botbanking/src/truelayer_import.rs");
    contains(&import, "\"CREDIT\"", "credit direction normalized");
    contains(&import, "\"DEBIT\"", "debit direction normalized");
    contains(&import, "amount.abs()", "direction never double-negates");
    contains(&import, "-amount.abs()", "debit is negative minor units");
    contains(&import, "FeedStatus::Pending", "pending entries kept separate");
    contains(&import, "FeedStatus::Posted", "settled entries default posted");
    contains(&import, "FeedTransaction", "uses shared importer transaction model");
    contains(&import, "environment: normalized_environment", "environment carried into shared importer");
    contains(&import, "connection_id: context.connection_id", "connection id carried into shared importer");
    contains(&import, "booking_date", "local booking date normalized");
    contains(&import, "source_reference", "transaction reference normalized");
    contains(&import, "description_masked", "description masked before persistence");
    contains(&import, "external_id", "stable provider transaction id carried");
    let core = read("botserver/crates/botbanking/src/feed_core.rs");
    contains(&core, "missing external transaction identifier", "missing identity quarantined for review");
    contains(&core, "SourceKey", "stable source key deduplicates overlapping windows");
    contains(&core, "transaction.currency", "currency remains part of source identity");
    contains(&core, "if !consent_active", "revoked/expired consent blocks commits");
}

#[test]
fn truelayer_eligibility_fails_closed_and_never_requests_money_movement() {
    let eligibility = read("botserver/crates/botbanking/src/truelayer_eligibility.rs");
    contains(&eligibility, "provider_enabled", "deployment provider switch enforced");
    contains(&eligibility, "SUPPORTED_COUNTRIES.contains", "unsupported countries denied");
    contains(&eligibility, "business_supported", "business account capability checked");
    contains(&eligibility, "LIMIT_UNSUPPORTED_COUNTRY", "unsupported country reason");
    contains(&eligibility, "LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT", "unsupported business account reason");
    contains(&eligibility, "validate_truelayer_read_scopes", "scope validation helper");
    contains(&eligibility, "LIMIT_ACCOUNT_NOT_GRANTED", "unselected accounts stay unavailable");
    contains(&eligibility, "ensure_ready", "selection must be fully eligible before import");

    let provider = read("botserver/crates/botintegrations/src/providers/truelayer.rs");
    contains(&provider, "TRUELAYER_IMPLEMENTED_ACTIONS", "read actions listed");
    contains(&provider, "truelayer.accounts.list", "account list action");
    contains(&provider, "truelayer.balances.get", "balance read action");
    contains(&provider, "truelayer.transactions.list", "transaction read action");
    contains(&provider, "fn safe_action_catalog", "chat exposure gate present");
    contains(&provider, "Vec::new()", "bank-feed actions are not exposed to chat");
    contains(&provider, "ERR_CONSENT_INACTIVE", "expired/revoked provider access maps to consent inactive");
    contains(&provider, "\"provider_unavailable\"", "provider outages are explicit");
    excludes(&provider, "/payments", "no TrueLayer payments endpoint");
    excludes(&provider, "/mandates", "no TrueLayer mandate endpoint");
    excludes(&provider, "/transfers", "no TrueLayer transfer endpoint");
    assert!(
        !provider.contains("\"truelayer.payments") && !provider.contains("\"truelayer.transfers"),
        "TrueLayer adapter must not advertise payment or transfer actions"
    );

    let registry = read("botserver/crates/botintegrations/src/providers/scrub_embedded_tokens.rs");
    contains(&registry, "truelayer::TruelayerAdapter", "TrueLayer adapter registered");
}

#[test]
fn truelayer_consent_callback_renewal_and_detail_surface_are_wired() {
    let callback = read("botserver/crates/botintegrations/src/oauth/callback.rs");
    let helper = read("botserver/crates/botintegrations/src/oauth/banking_callback.rs");
    contains(&callback, "validate_token_scopes", "callback validates provider scopes");
    contains(&callback, "record_pending_consent", "callback binds grant to pending owner consent");
    contains(&callback, "if let Some(error) = query.error", "cancelled flow still returns before changes");
    contains(&helper, "validate_required_scopes", "required read scopes enforced");
    contains(&helper, "banking_feed", "banking feed flag stored on TrueLayer connection");
    contains(&helper, "api_version", "Data API version stored");
    contains(&helper, "environment", "environment stored explicitly");
    contains(&helper, "binding_from_scope", "pending consent bound to workspace and owner");

    let refresh = read("botserver/crates/botintegrations/src/token_refresh.rs");
    contains(&refresh, "mark_renewal_required", "expired consent surfaces renewal requirement");
    contains(&refresh, "renewal_required", "renewal error code persisted");
    contains(&refresh, "status = 'expired'", "expired grant stops automatic reads");
    contains(&refresh, "banking_consents", "consent row also expires");
    contains(&refresh, "last_error_code = NULL", "successful renewal clears stale error");

    let banking = read("botserver/crates/botintegrations/src/banking.rs");
    contains(&banking, "\"institution\": institution", "public consent exposes institution");
    contains(&banking, "\"masked_account\": masked_account", "public consent exposes masked account");
    contains(&banking, "\"consent_condition\"", "consent condition exposed");
    contains(&banking, "\"next_action\"", "next action exposed");

    let ui = read("botui/ui/suite/integrations/modules/03d_banking_detail.js");
    contains(&ui, "\"use strict\";", "banking detail module strict mode");
    contains(&ui, "renderBankingConnectionDetail", "connection detail renderer exported");
    contains(&ui, "role=\"status\" aria-live=\"polite\"", "updates announced politely");
    contains(&ui, "integrations-banking-institution", "institution localized");
    contains(&ui, "integrations-banking-masked-accounts", "masked account localized");
    contains(&ui, "integrations-banking-consent-condition", "consent condition localized");
    contains(&ui, "integrations-banking-data-freshness", "data freshness localized");
    contains(&ui, "integrations-banking-next-action", "next action localized");
    contains(&ui, "bankingFreshness", "fresh, pending and expired states derived");
    contains(&ui, "bankingNextAction", "next action derived");
    let html = read("botui/ui/suite/integrations/integrations.html");
    contains(&html, "03d_banking_detail.js", "module loaded by integrations page");
    let panel = read("botui/ui/suite/integrations/modules/03_details_panel.js");
    contains(&panel, "renderBankingConnectionDetail", "provider detail renders connection status");
    let source_kind = read("botui/ui/suite/integrations/modules/02_source_kind.js");
    contains(&source_kind, "bankingFreshness", "connected row uses freshness state");
    contains(&source_kind, "bankingNextAction", "connected row shows next action");
}

#[test]
fn truelayer_banking_locale_keys_cover_all_ten_locales() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in BANKING_KEYS {
            contains(&catalog, key, &format!("{locale} banking locale key"));
        }
    }
}
