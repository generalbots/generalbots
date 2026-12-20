//! Offline Rust botcheck regression for #4388 (Pluggy Open Finance pilot with
//! Brazilian business accounts).
//!
//! Static source checks only: no cargo, network, database, Node or browser is
//! used. Covers the fail-closed pilot allowlist, sanitized support matrix,
//! explicit environment and account-type rules, identifier separation, BRL
//! transaction/balance mapping, durable shared-importer wiring, read-only
//! adapter/action surface, localized UI and all ten Fluent locale catalogs.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const PLUGGY_UI_KEYS: [&str; 56] = [
    "integrations-banking-pluggy-title =",
    "integrations-banking-pluggy-env-sandbox =",
    "integrations-banking-pluggy-env-production =",
    "integrations-banking-pluggy-account-types =",
    "integrations-banking-pluggy-account-type-checking =",
    "integrations-banking-pluggy-account-type-savings =",
    "integrations-banking-pluggy-account-type-unsupported =",
    "integrations-banking-pluggy-pending-approval =",
    "integrations-banking-pluggy-approval-pending =",
    "integrations-banking-pluggy-approval-complete =",
    "integrations-banking-pluggy-expiry =",
    "integrations-banking-pluggy-expires =",
    "integrations-banking-pluggy-revoked-at =",
    "integrations-banking-pluggy-limitation =",
    "integrations-banking-pluggy-read-only-note =",
    "integrations-banking-pluggy-production-pending =",
    "integrations-banking-pluggy-load-matrix =",
    "integrations-banking-pluggy-matrix-title =",
    "integrations-banking-pluggy-enabled =",
    "integrations-banking-pluggy-disabled =",
    "integrations-banking-pluggy-discover-institutions =",
    "integrations-banking-pluggy-institution-select =",
    "integrations-banking-pluggy-item-id =",
    "integrations-banking-pluggy-item-required =",
    "integrations-banking-pluggy-connector-id =",
    "integrations-banking-pluggy-consent-id =",
    "integrations-banking-pluggy-check-status =",
    "integrations-banking-pluggy-status-checked =",
    "integrations-banking-pluggy-load-accounts =",
    "integrations-banking-pluggy-accounts-title =",
    "integrations-banking-pluggy-no-accounts =",
    "integrations-banking-pluggy-activate =",
    "integrations-banking-pluggy-activated =",
    "integrations-banking-pluggy-refresh =",
    "integrations-banking-pluggy-refreshed =",
    "integrations-banking-pluggy-sync =",
    "integrations-banking-pluggy-syncing =",
    "integrations-banking-pluggy-sync-verified =",
    "integrations-banking-pluggy-sync-partial =",
    "integrations-banking-pluggy-select-account =",
    "integrations-banking-pluggy-revoke =",
    "integrations-banking-pluggy-pilot-denied =",
    "integrations-banking-pluggy-invalid-request =",
    "integrations-banking-pluggy-provider-unavailable =",
    "integrations-banking-pluggy-failed =",
    "integrations-banking-pluggy-limitation-pending-authorization =",
    "integrations-banking-pluggy-limitation-pending-approval =",
    "integrations-banking-pluggy-limitation-consent-revoked =",
    "integrations-banking-pluggy-limitation-consent-expired =",
    "integrations-banking-pluggy-limitation-unsupported-account-type =",
    "integrations-banking-pluggy-limitation-unsupported-currency =",
    "integrations-banking-pluggy-limitation-production-permissions-pending =",
    "integrations-banking-pluggy-limitation-transactions-not-verified =",
    "integrations-banking-pluggy-limitation-connector-not-reported =",
    "integrations-banking-pluggy-limitation-authorization-failed =",
    "integrations-banking-pluggy-limitation-generic =",
];

const PLUGGY_ROUTES: [&str; 7] = [
    "banking/pluggy/matrix",
    "banking/pluggy/institutions",
    "banking/pluggy/accounts",
    "banking/pluggy/pending",
    "banking/pluggy/activate",
    "banking/pluggy/refresh",
    "banking/pluggy/sync",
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
fn pluggy_pilot_is_wired_into_routes_inventory_and_migration() {
    let lib = read("botserver/crates/botintegrations/src/lib.rs");
    for module in [
        "pub mod banking_pluggy;",
        "pub mod banking_pluggy_consent;",
        "pub mod banking_pluggy_handlers;",
        "pub mod banking_pluggy_sync;",
    ] {
        contains(&lib, module, "Pluggy module declared");
    }
    let provider_mod = read("botserver/crates/botintegrations/src/providers/mod.rs");
    contains(&provider_mod, "pub mod pluggy;", "Pluggy provider module declared");
    let registry = read("botserver/crates/botintegrations/src/providers/scrub_embedded_tokens.rs");
    contains(&registry, "pluggy::PluggyAdapter", "Pluggy adapter registered");
    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    for route in PLUGGY_ROUTES {
        contains(&routes, route, "Pluggy route mounted");
        contains(&inventory, route, "Pluggy route inventoried");
    }
    let up = read("botserver/migrations/6.10.9-banking-pluggy-pilot/up.sql");
    for column in [
        "provider_item_id",
        "provider_connector_id",
        "provider_consent_id",
        "pending_approval",
    ] {
        contains(&up, column, "Pluggy consent reference column");
    }
    let down = read("botserver/migrations/6.10.9-banking-pluggy-pilot/down.sql");
    for column in ["provider_item_id", "provider_connector_id", "provider_consent_id", "pending_approval"] {
        contains(&down, column, "Pluggy migration rollback column");
    }
    let consent = read("botserver/crates/botintegrations/src/banking_consent_flow.rs");
    contains(&consent, "pilot_enabled_for", "generic Pluggy consent start is pilot gated");
    contains(&consent, "IntegrationError::PilotDisabled", "disabled pilot fails closed");
}

#[test]
fn pilot_allowlist_fails_closed_and_matrix_covers_brazilian_banks() {
    let policy = read("botserver/crates/botintegrations/src/banking_pluggy.rs");
    contains(&policy, "GB_PLUGGY_PILOT_WORKSPACES", "pilot allowlist environment variable");
    contains(&policy, "PLUGGY_PILOT_WORKSPACES", "pilot allowlist alias");
    contains(&policy, "if self.tokens.is_empty()", "empty allowlist denies all workspaces");
    contains(&policy, "return false;", "empty allowlist fails closed");
    for bank in ["Banco do Brasil", "Itaú", "Bradesco", "Santander", "Nubank"] {
        contains(&policy, bank, "Brazilian bank support matrix candidate");
    }
    contains(&policy, "production_permissions_pending", "production stays pending verification");
    contains(&policy, "business_checking", "sandbox business checking capability");
    contains(&policy, "business_savings", "business savings matrix entry");
    contains(&policy, "env_static == \"production\"", "production matrix branch");
    contains(&policy, "pilot_enabled_for", "workspace pilot helper");
    contains(&policy, "normalize_environment", "environment normalization");
    contains(&policy, "validate_pluggy_identifiers", "identifier validation");
    contains(
        &policy,
        "item, connector and consent identifiers must stay distinct",
        "distinct opaque provider references",
    );
    let accounts = read("botserver/crates/botintegrations/src/banking_pluggy/accounts.rs");
    contains(&accounts, "consent_state_from_item", "provider-managed item state mapping");
    contains(&accounts, "pending_approval", "pending approval state retained");
    contains(&accounts, "additionalApprovalRequired", "additional approval provider field");
}

#[test]
fn pluggy_accounts_are_brl_business_only_and_masked() {
    let accounts = read("botserver/crates/botintegrations/src/banking_pluggy/accounts.rs");
    contains(&accounts, "currency != \"BRL\"", "only BRL accounts are eligible");
    contains(&accounts, "unsupported_currency", "non-BRL limitation");
    contains(&accounts, "unsupported_account_type", "unsupported account type limitation");
    contains(&accounts, "mask_account", "account labels are masked");
    contains(&accounts, "masked_label", "masked label returned");
    contains(&accounts, "filter_authorized_accounts", "selected account filtering");
    contains(&accounts, "allowed_accounts", "grant-bound selected accounts");
    contains(&accounts, "isBusiness", "business account marker checked");
    excludes(&accounts, "raw_number: String", "raw account number is never returned");
}

#[test]
fn pluggy_transactions_map_brl_posted_pending_and_cursor_paging() {
    let transactions = read("botserver/crates/botintegrations/src/banking_pluggy/transactions.rs");
    for needle in [
        "FeedTransaction",
        "FeedBalance",
        "FeedStatus::Pending",
        "FeedStatus::parse",
        "currency != \"BRL\"",
        "booking_date",
        "booking_time",
        "value_date",
        "source_reference",
        "reversal_of",
        "description_masked",
        "bank_reference",
        "fee_minor",
        "pix_receipt_id",
        "sanitize_description",
        "parse_transaction_page",
        "nextPage",
        "PluggyCursorGuard",
        "provider_cursor_loop",
        "provider_cursor_page_limit",
    ] {
        contains(&transactions, needle, "Pluggy transaction mapping");
    }
    contains(&transactions, "available_minor", "available balance kept separate");
    contains(&transactions, "booked_minor", "booked balance kept separate");
    let client = read("botserver/crates/botintegrations/src/providers/pluggy/client.rs");
    for path in [
        "/institutions?country=BR",
        "/items/",
        "/accounts",
        "/balance",
        "/transactions?",
        "pageSize",
        "cursor",
        "x-api-key",
        "clientId",
        "clientSecret",
    ] {
        contains(&client, path, "Pluggy read-only REST client");
    }
    excludes(&client, "/transfers", "no transfer endpoint");
    excludes(&client, "/payments", "no payment initiation endpoint");
    excludes(&client, "/pix", "no Pix initiation endpoint");
}

#[test]
fn pluggy_sync_uses_shared_durable_importer_and_never_posts_billing() {
    let sync = read("botserver/crates/botintegrations/src/banking_pluggy_sync.rs");
    for needle in [
        "StagedImport::begin",
        "stage_page",
        "stage_final_page",
        "stage_balance",
        "persist_staged_import",
        "load_ledger",
        "record_run_failure",
        "PluggyCursorGuard",
        ".authorize_use(&binding, now)",
        "validate_required_scopes",
        "eligible_receipt_credits",
        "\"billing_posting\"",
        "\"none\"",
        "skipped_unsupported_currency",
    ] {
        contains(&sync, needle, "Pluggy sync importer wiring");
    }
    excludes(&sync, "record_payment", "bank import never records a payment");
    excludes(&sync, "billing_payments", "bank import never writes billing payments");
    let adapter = read("botserver/crates/botintegrations/src/providers/pluggy/mod.rs");
    for action in [
        "\"pluggy.accounts.list\"",
        "\"pluggy.balances.get\"",
        "\"pluggy.transactions.list\"",
        "\"pluggy.transactions.search\"",
        "\"pluggy.statements.list\"",
    ] {
        contains(&adapter, action, "read-only Pluggy adapter action");
    }
    contains(&adapter, "fn safe_action_catalog", "chat exposure gate present");
    contains(&adapter, "Vec::new()", "banking feed actions stay out of chat");
    excludes(&adapter, "\"pluggy.transfers", "no transfer action key");
    excludes(&adapter, "\"pluggy.payments", "no payment initiation action key");
    excludes(&adapter, "\"pluggy.pix", "no Pix initiation action key");
}

#[test]
fn pluggy_ui_environment_labels_and_locales_are_complete() {
    let auth = read("botserver/src/apps/integration_catalog/auth.rs");
    contains(&auth, "PLUGGY_CONSENT", "Pluggy auth profile");
    for field in ["\"client_id\"", "\"client_secret\"", "\"environment\""] {
        contains(&auth, field, "Pluggy auth field");
    }
    let steps = read("botserver/src/apps/integration_catalog/auth_steps.rs");
    contains(&steps, "PLUGGY_CONSENT_STEPS", "Pluggy setup steps");
    let catalog = read("botserver/src/apps/integration_catalog/providers/banking.rs");
    contains(&catalog, "auth: &PLUGGY_CONSENT", "Pluggy catalog uses its profile");
    contains(&catalog, "actions: BANKING_FEED_ACTIONS", "Pluggy advertises read-only actions");

    let render = read("botui/ui/suite/integrations/modules/03d_banking_pluggy.js");
    for needle in [
        "data-pluggy-pilot",
        "role=\"status\" aria-live=\"polite\"",
        "renderBankingConnectionDetail",
        "environmentLabel",
        "accountTypeLabel",
        "limitationLabel",
        "data-action=\"pluggy-load-matrix\"",
        "data-action=\"pluggy-discover-institutions\"",
        "data-action=\"pluggy-check-status\"",
        "data-action=\"pluggy-load-accounts\"",
        "data-action=\"pluggy-activate\"",
        "data-action=\"pluggy-refresh\"",
        "data-action=\"pluggy-sync\"",
        "data-action=\"revoke-banking-consent\"",
        "pending_approval",
        "expires_at",
        "revoked_at",
        "gbT",
    ] {
        contains(&render, needle, "Pluggy detail UI");
    }
    let actions = read("botui/ui/suite/integrations/modules/03d_banking_pluggy_actions.js");
    for route in ["/matrix", "/institutions", "/accounts", "/pending", "/activate", "/refresh", "/sync"] {
        contains(&actions, route, "Pluggy UI action endpoint");
    }
    let html = read("botui/ui/suite/integrations/integrations.html");
    contains(&html, "03d_banking_pluggy.js", "Pluggy detail module loaded");
    contains(&html, "03d_banking_pluggy_actions.js", "Pluggy action module loaded");
    let connect = read("botui/ui/suite/integrations/modules/03b_connect_form.js");
    contains(&connect, "usesHostedOAuth", "Pluggy skips hosted OAuth start link");
    contains(&connect, "if (authKind === \"oauth2\") {", "existing connect branch preserved");
    contains(&connect, "return oauth + credentialForm(", "existing credential form preserved");

    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in PLUGGY_UI_KEYS {
            contains(&catalog, key, "Pluggy locale key");
        }
        contains(&catalog, "{ $when }", "Pluggy expiry placeholder");
        contains(&catalog, "{ $added }", "Pluggy sync placeholder");
        contains(&catalog, "integrations-banking-masked-accounts =", "existing banking key retained");
        contains(&catalog, "integrations-banking-consent-status =", "existing consent key retained");
    }
}

#[test]
fn pluggy_owned_files_stay_under_the_450_line_limit() {
    let paths = [
        "botserver/crates/botintegrations/src/banking_pluggy.rs",
        "botserver/crates/botintegrations/src/banking_pluggy/accounts.rs",
        "botserver/crates/botintegrations/src/banking_pluggy/transactions.rs",
        "botserver/crates/botintegrations/src/banking_pluggy_handlers.rs",
        "botserver/crates/botintegrations/src/banking_pluggy_consent.rs",
        "botserver/crates/botintegrations/src/banking_pluggy_sync.rs",
        "botserver/crates/botintegrations/src/providers/pluggy/mod.rs",
        "botserver/crates/botintegrations/src/providers/pluggy/client.rs",
        "botui/ui/suite/integrations/modules/03d_banking_pluggy.js",
        "botui/ui/suite/integrations/modules/03d_banking_pluggy_actions.js",
    ];
    for path in paths {
        let lines = read(path).lines().count();
        assert!(lines <= 450, "{path} has {lines} lines (limit 450)");
    }
}
