//! Offline Rust botcheck regression for #4391 — Plaid read-only feeds for
//! supported US and Canadian accounts.
//!
//! Source-only checks (no Node, Python, browser, database or live provider):
//! institution/product/account eligibility, hosted Link token flow, Item-scoped
//! cursor with account grants, mutation-safe pagination, pending-to-posted
//! supersession, removed/modified correction evidence, webhook verification and
//! coalescing, read-only action boundaries and all ten Fluent locale catalogs.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const PLAID_KEYS: [&str; 35] = [
    "integrations-banking-institution-eligibility",
    "integrations-banking-eligible",
    "integrations-banking-ineligible",
    "integrations-banking-missing-transactions-product",
    "integrations-banking-missing-permission",
    "integrations-banking-unsupported-account",
    "integrations-banking-account-not-granted",
    "integrations-banking-selected-accounts",
    "integrations-banking-reauthorize",
    "integrations-banking-sync-now",
    "integrations-banking-sync-queued",
    "integrations-banking-pending-review",
    "integrations-banking-reauth-required",
    "integrations-banking-institution-unavailable",
    "integrations-banking-rate-limited",
    "integrations-banking-checklist-title",
    "integrations-banking-plaid-coverage",
    "integrations-banking-account-separate",
    "integrations-banking-plaid-panel-title",
    "integrations-banking-plaid-country",
    "integrations-banking-plaid-institution-id",
    "integrations-banking-plaid-institution-name",
    "integrations-banking-plaid-granted-accounts",
    "integrations-banking-plaid-accounts",
    "integrations-banking-plaid-business",
    "integrations-banking-plaid-transactions-product",
    "integrations-banking-plaid-public-token",
    "integrations-banking-plaid-check-eligibility",
    "integrations-banking-plaid-link",
    "integrations-banking-plaid-exchange",
    "integrations-banking-plaid-sync",
    "integrations-banking-plaid-disconnect",
    "integrations-banking-plaid-ready",
    "integrations-banking-plaid-not-ready",
    "integrations-banking-plaid-sync-result",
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

fn absent(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

fn line_count(text: &str) -> usize {
    text.lines().count()
}

#[test]
fn plaid_provider_is_wired_once_into_catalog_registry_and_modules() {
    let lib = read("botserver/crates/botbanking/src/lib.rs");
    contains(&lib, "pub mod plaid;", "Plaid policy module");
    contains(&lib, "pub mod plaid_sync;", "Plaid sync module");
    let integrations_lib = read("botserver/crates/botintegrations/src/lib.rs");
    contains(&integrations_lib, "pub mod banking_plaid;", "Plaid facade module");
    contains(&integrations_lib, "pub mod plaid_handlers;", "Plaid handlers module");
    let providers = read("botserver/crates/botintegrations/src/providers/mod.rs");
    contains(&providers, "pub mod plaid;", "Plaid adapter module");
    let registry = read("botserver/crates/botintegrations/src/providers/scrub_embedded_tokens.rs");
    contains(&registry, "plaid::PlaidAdapter", "Plaid adapter registered");
    let catalog = read("botserver/src/apps/integration_catalog/providers/banking.rs");
    contains(&catalog, "\"plaid\"", "Plaid Banking catalog entry");
    contains(&catalog, "Banking", "Plaid remains in the Banking category");
    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    for route in [
        "/banking/plaid/eligibility",
        "/banking/plaid/link-token",
        "/banking/plaid/exchange",
        "/banking/plaid/sync",
        "/banking/plaid/disconnect",
        "/api/integrations/plaid/webhook",
    ] {
        contains(&routes, route, "Plaid route mounted");
    }
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    for route in [
        "/integration-connections/:connection_id/banking/plaid/eligibility",
        "/integration-connections/:connection_id/banking/plaid/link-token",
        "/integration-connections/:connection_id/banking/plaid/exchange",
        "/integration-connections/:connection_id/banking/plaid/sync",
        "/integration-connections/:connection_id/banking/plaid/disconnect",
        "/api/integrations/plaid/webhook",
    ] {
        contains(&inventory, route, "Plaid route inventoried");
    }
}

#[test]
fn plaid_eligibility_keeps_us_and_canada_separate_and_reports_exact_limits() {
    let policy = read("botserver/crates/botbanking/src/plaid.rs");
    let eligibility = read("botserver/crates/botbanking/src/plaid_eligibility.rs");
    let import = read("botserver/crates/botbanking/src/plaid_import.rs");
    contains(&policy, "SUPPORTED_COUNTRIES: [&str; 2] = [\"US\", \"CA\"]", "US and CA allowlist");
    contains(&policy, "SUPPORTED_CURRENCIES: [&str; 2] = [\"USD\", \"CAD\"]", "currencies kept separate");
    contains(&policy, "BUSINESS_ACCOUNT_TYPES", "business account types");
    contains(&policy, "LIMIT_MISSING_TRANSACTIONS_PRODUCT", "Transactions product limit");
    contains(&policy, "LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT", "business account limit");
    contains(&policy, "LIMIT_UNSUPPORTED_COUNTRY", "country limit");
    contains(&policy, "LIMIT_UNSUPPORTED_ACCOUNT_TYPE", "account type limit");
    contains(&policy, "\"US\" => Some(\"USD\")", "US currency mapping");
    contains(&policy, "\"CA\" => Some(\"CAD\")", "Canadian currency mapping independent");
    contains(&eligibility, "if !requested_in_country", "institution country checked");
    contains(&eligibility, "business_requested && !business_accounts_supported", "business support checked");
    contains(&eligibility, "!transactions_product", "Transactions product checked");
    contains(&eligibility, "does not list the Transactions product", "actionable product limitation");
    contains(&eligibility, "LIMIT_MISSING_TRANSACTIONS_PRODUCT", "product reason code");
    contains(&eligibility, "does not support business accounts", "actionable business limitation");
    contains(&import, "pub fn identity_key(&self) -> String", "account identity key");
    contains(&import, "self.institution_id.as_deref().unwrap_or(\"\")", "institution separated");
    contains(&import, "self.country", "country separated");
    contains(&import, "self.currency", "currency separated");
    contains(&import, "self.provider_account_id", "account identity separated");
    contains(&import, "UnsupportedMarket {", "unsupported account limitation");
    contains(&import, "account_type: mask_text(&raw_type, 40)", "sanitized account type in limitation");
    // No static promises of coverage: eligibility comes from the institution payload.
    absent(&policy, "Chase", "no static institution promise");
    absent(&eligibility, "Bank of America", "no static institution promise");
    let selection = read("botserver/crates/botintegrations/src/providers/plaid/eligibility.rs");
    contains(&selection, "evaluate_plaid_selection", "selection report");
    contains(&selection, "ensure_ready", "selection blocks unsupported before import");
    contains(&selection, "missing_read_permission", "actionable missing permission");
    contains(&selection, "account_not_granted", "ungranted account excluded");
    contains(&selection, "eligible_accounts", "only eligible selected accounts connected");
}

#[test]
fn plaid_link_is_hosted_read_only_and_tokens_stay_in_vault() {
    let policy = read("botserver/crates/botbanking/src/plaid.rs");
    let client = read("botserver/crates/botintegrations/src/providers/plaid/client.rs");
    let handlers = read("botserver/crates/botintegrations/src/plaid_handlers.rs");
    contains(&policy, "HOSTED_LINK_BASE_URL: &str = \"https://hosted.plaid.com/link\"", "approved hosted flow");
    contains(&policy, "READ_ONLY_PRODUCTS: [&str; 1] = [\"transactions\"]", "only Transactions requested");
    contains(&policy, "READ_ONLY_SCOPES", "read-only scopes");
    contains(&policy, "\"products\": READ_ONLY_PRODUCTS", "Link payload requests only Transactions");
    contains(&policy, "country_codes", "country code explicit");
    contains(&policy, "redirect_uri", "approved redirect URI");
    contains(&policy, "webhook", "webhook registration");
    contains(&policy, "urlencoding_encode(link_token)", "link token encoded");
    let adapter = read("botserver/crates/botintegrations/src/providers/plaid.rs");
    for forbidden in ["transfer", "payment_initiation", "account_funding"] {
        contains(&adapter, forbidden, "forbidden products listed for rejection");
    }
    contains(&client, "\"/link/token/create\"", "link token endpoint");
    contains(&client, "\"/item/public_token/exchange\"", "public token exchange endpoint");
    contains(&client, "\"/accounts/get\"", "accounts read endpoint");
    contains(&client, "\"/accounts/balance/get\"", "balances read endpoint");
    contains(&client, "\"/transactions/sync\"", "Transactions Sync endpoint");
    contains(&client, "\"/item/remove\"", "item removal on disconnect");
    contains(&client, "PLAID_ALLOWED_PATHS", "endpoint allowlist");
    absent(&client, "/transfer/create", "no transfer endpoint");
    absent(&client, "/payment_initiation", "no payment initiation endpoint");
    absent(&client, "/account_funding", "no account funding endpoint");
    contains(&handlers, "state.vault.store(&scope, connection_uuid, &merged).await?", "durable token in ConnectionVault");
    contains(&handlers, "merged[\"access_token\"] = Value::String(exchanged.access_token)", "access token persisted");
    absent(&handlers, "exchanged.access_token,", "access token never returned");
    contains(&handlers, "\"item_id\": exchanged.item_id", "only Item id returned");
    contains(&handlers, "banking.plaid_link_token_created", "sanitized audit event");
}

#[test]
fn plaid_sync_keeps_item_cursor_grants_atomic_restart_and_replay() {
    let state = read("botserver/crates/botbanking/src/plaid_state.rs");
    let sync = read("botserver/crates/botbanking/src/plaid_sync.rs");
    let provider_sync = read("botserver/crates/botintegrations/src/providers/plaid/sync.rs");
    let feed = read("botserver/crates/botbanking/src/feed_core.rs");
    let model = read("botserver/crates/botbanking/src/feed_model.rs");
    contains(&state, "pub item_id: Option<String>", "Item-scoped cursor state");
    contains(&state, "bind_item(&mut self, item_id: &str)", "Item scope binding");
    contains(&state, "InvalidItemScope", "foreign Item rejected");
    contains(&state, "TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION", "mutation error classified");
    contains(&state, "canonical_ids", "pending-to-posted alias map");
    contains(&state, "pending_transaction_id", "pending reference used");
    contains(&state, "remember_pending_link", "posted remembers pending reference");
    contains(&state, "canonical_external_id", "posted update supersedes pending row");
    contains(&sync, "drain_plaid_sync_pages", "drain all pages");
    contains(&sync, "original_cursor", "restart from original cursor");
    contains(&sync, "PlaidError::MutationDuringPagination", "mutation triggers restart");
    contains(&sync, "restarts_left", "bounded restart attempts");
    contains(&sync, "previous_cursor.as_deref() == Some(next)", "cursor loop rejected");
    contains(&sync, "page_has_more", "has_more respected");
    contains(&sync, "StagedImport::begin", "shared importer used");
    contains(&sync, "stage_final_page", "final page marks complete");
    contains(&sync, "staged.commit(ledger, consent_active)", "atomic commit through feed_core");
    contains(&sync, "FeedError::ConsentRevoked => PlaidError::ConsentRevoked", "revoked consent blocks commit");
    contains(&sync, "processed_notifications", "replayed notifications tracked");
    contains(&sync, "plaid_notification_run_id", "deterministic replay run id");
    contains(&sync, "removed_transaction_for_context", "removed events applied");
    contains(&sync, "known_rows", "prior row supplied for removed event");
    contains(&provider_sync, "PLAID_SYNC_ENDPOINT: &str = \"/transactions/sync\"", "Transactions Sync path");
    contains(&provider_sync, "PLAID_SYNC_MUTATION_ERROR", "mutation sentinel");
    contains(&provider_sync, "apply_plaid_sync_pages", "provider adapter calls shared importer");
    contains(&provider_sync, "sync_plaid_transactions", "provider sync wrapper");
    // Shared importer identity/checkpoint/correction evidence.
    contains(&model, "pub struct SourceKey", "stable source key");
    contains(&feed, "ledger.committed_runs.iter().any(|run| *run == self.run_id)", "replay deduplicated");
    contains(&feed, "if !self.complete", "incomplete page sequence rejected");
    contains(&feed, "if !consent_active", "revoked consent blocks checkpoint");
    contains(&feed, "let verified = summary.failed == 0;", "checkpoint advances only on verified commit");
    contains(&feed, "correction_review_required = true", "modified/removed confirmed entry needs review");
    contains(&feed, "stored.history.push(previous_evidence)", "previous decision preserved");
    contains(&feed, "let confirmed_credit = current.status == FeedStatus::Posted && current.amount_minor > 0;", "posted credits eligible only");
}

#[test]
fn plaid_notifications_are_verified_deduplicated_and_coalesced() {
    let webhook = read("botserver/crates/botintegrations/src/providers/plaid/webhook.rs");
    let handlers = read("botserver/crates/botintegrations/src/plaid_handlers.rs");
    let webhook_handler = read("botserver/crates/botintegrations/src/plaid_webhook_handler.rs");
    let webhook_key = read("botserver/crates/botintegrations/src/providers/plaid/webhook_key.rs");
    contains(&webhook, "PLAID_VERIFICATION_HEADER: &str = \"plaid-verification\"", "Plaid verification header");
    contains(&webhook, "algorithm != \"ES256\"", "algorithm pinned");
    contains(&webhook, "request_body_sha256", "body digest claim");
    contains(&webhook, "claimed_digest != sha256_hex(body)", "body digest verified");
    contains(&webhook, "StaleVerificationToken", "stale delivery rejected");
    contains(&webhook, "InvalidSignature", "signature verified via injectable verifier");
    contains(&webhook, "PlaidRefreshQueue", "refresh coalescing queue");
    contains(&webhook, "PlaidRefreshDecision::Duplicate", "replay returns duplicate");
    contains(&webhook, "coalesced_count", "burst coalesced count");
    contains(&webhook, "PlaidNotificationAction::SyncRequested", "sync notification accepted");
    contains(&webhook, "ReauthorizationRequired", "item error requires reauth");
    contains(&webhook, "ProductUnavailable", "product unavailable classified");
    contains(&webhook, "writes financial events", "notification does not advance checkpoint");
    contains(&webhook_handler, "verify_plaid_verification", "webhook handler verifies deliveries");
    contains(&webhook_handler, "Plaid webhook verification failed", "unverified delivery fails closed");
    contains(&webhook_handler, "parse_plaid_notification", "webhook parses verified notification");
    contains(&webhook_handler, "state.plaid_refresh", "refresh queue wired into integration state");
    contains(&webhook_handler, "queue.enqueue", "notification coalesced in queue");
    contains(&webhook_handler, "banking_feed_events", "notification replay deduplicated durably");
    contains(&webhook_handler, "fetch_webhook_verification_key", "pinned verification key fetched");
    contains(&webhook_handler, "verify_webhook_signature", "ES256 signature verified");
    contains(&webhook_key, "ECDSA_P256_SHA256_FIXED", "P-256 fixed signature verifier");
    contains(&webhook_key, "/webhook_verification_key/get", "verification key endpoint allowlisted");
    contains(&handlers, "crate::plaid_webhook_handler::handle_webhook", "webhook route delegates to verified handler");
}

#[test]
fn plaid_errors_and_ui_states_are_actionable_and_localized() {
    let state = read("botserver/crates/botbanking/src/plaid_state.rs");
    for (code, label) in [
        ("ITEM_LOGIN_REQUIRED", "reauth"),
        ("INSTITUTION_DOWN", "downtime"),
        ("RATE_LIMIT_EXCEEDED", "rate limit"),
        ("PRODUCTS_NOT_SUPPORTED", "product unavailable"),
        ("TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION", "mutation"),
    ] {
        contains(&state, code, &format!("Plaid error code {label}"));
    }
    let client = read("botserver/crates/botintegrations/src/providers/plaid/client.rs");
    subtle_sanitized(&client);
    let state_js = read("botui/ui/suite/integrations/modules/01_state.js");
    contains(&state_js, "consent.eligible === false || blocked", "unsupported account never shown connected");
    contains(&state_js, "consent.blocked_reason || consent.missing_reason", "blocked reason honored");
    let source_js = read("botui/ui/suite/integrations/modules/02_source_kind.js");
    contains(&source_js, "data-banking-consent", "connected row exposes banking metadata");
    contains(&source_js, "role=\"status\" aria-live=\"polite\"", "status announced");
    contains(&source_js, "integrations-banking-ineligible", "actionable ineligible reason localized");
    contains(&source_js, "integrations-banking-reauth-required", "reauth reason localized");
    let plaid_js = read("botui/ui/suite/integrations/modules/03g_banking_plaid.js");
    for needle in [
        "/eligibility",
        "/link-token",
        "/exchange",
        "/sync",
        "/disconnect",
        "data-plaid-status",
        "role=\"status\" aria-live=\"polite\"",
        "integrations-banking-plaid-sync-result",
    ] {
        contains(&plaid_js, needle, "Plaid UI action wired");
    }
    let integrations_html = read("botui/ui/suite/integrations/integrations.html");
    contains(&integrations_html, "03g_banking_plaid.js", "Plaid UI module loaded");
    let details_js = read("botui/ui/suite/integrations/modules/03_details_fields.js");
    contains(&details_js, "renderBankingEligibility", "provider detail shows eligibility");
    contains(&details_js, "integrations-banking-plaid-coverage", "Plaid coverage is dynamic and localized");
    contains(&details_js, "integrations-banking-missing-transactions-product", "missing product reason");
    contains(&details_js, "integrations-banking-missing-permission", "missing permission reason");
    contains(&details_js, "integrations-banking-account-separate", "identity/currency separation explained");
    contains(&details_js, "data-banking-eligibility", "eligibility section marked");
    contains(&details_js, "role=\"status\" aria-live=\"polite\"", "eligibility updates announced");
    let detail_js = read("botui/ui/suite/integrations/modules/03d_banking_detail.js");
    contains(&detail_js, "data-banking-reason", "connection detail shows missing reason");
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in PLAID_KEYS {
            contains(&catalog, &format!("{key} ="), &format!("{locale} Plaid locale key"));
        }
        contains(&catalog, "{ $reason }", &format!("{locale} reason placeholder"));
        contains(&catalog, "{ $accounts }", &format!("{locale} accounts placeholder"));
        contains(&catalog, "integrations-banking-masked-accounts =", &format!("{locale} existing banking key retained"));
        contains(&catalog, "integrations-banking-consent-status =", &format!("{locale} existing consent key retained"));
        contains(&catalog, "{ $status }", &format!("{locale} status placeholder retained"));
        contains(&catalog, "{ $when }", &format!("{locale} sync placeholder retained"));
    }
}

#[test]
fn plaid_sync_disconnect_fixtures_and_behavioral_tests_are_wired() {
    let feed = read("botserver/crates/botintegrations/src/plaid_feed_handlers.rs");
    for needle in [
        "load_ledger",
        "fetch_transactions_page",
        "drain_pages_async",
        "PlaidError::MutationDuringPagination",
        "stage_plaid_sync_pages",
        "persist_staged_import",
        "plaid_sync_contexts",
        "consent_revoked_before_commit",
        "record_run_failure",
        "take_pending",
        "plaid_notification_run_id",
        "PLAID_PROVIDER",
    ] {
        contains(&feed, needle, "Plaid sync runtime wiring");
    }
    let http = read("botserver/crates/botintegrations/src/plaid_http.rs");
    contains(&http, "load_plaid_connection_for_item", "webhook item lookup wired");
    contains(&http, "revoke_plaid_item", "provider item removal helper");
    let disconnect = read("botserver/crates/botintegrations/src/plaid_disconnect.rs");
    contains(&disconnect, "revoke_plaid_item", "disconnect calls /item/remove helper");
    contains(&disconnect, "banking_consent_flow::revoke", "disconnect revokes local grant");
    let connections = read("botserver/crates/botintegrations/src/handlers_connections.rs");
    contains(&connections, "revoke_plaid_item", "connection delete removes Plaid Item");
    let providers = read("botserver/crates/botintegrations/src/banking_providers.rs");
    contains(&providers, "ensure_default_adapters", "default feed adapters registered");
    contains(&providers, "PlaidFeedAdapter", "Plaid BankFeedProvider registered");
    let feed_adapter = read("botserver/crates/botintegrations/src/providers/plaid/feed.rs");
    contains(&feed_adapter, "impl BankFeedProvider for PlaidFeedAdapter", "Plaid BankFeedProvider impl");
    contains(&feed_adapter, "allowed_accounts", "adapter enforces account grants");
    let tests = read("botserver/crates/botintegrations/src/plaid_tests.rs");
    let sync_tests = read("botserver/crates/botintegrations/src/plaid_tests/sync.rs");
    for needle in [
        "us_and_canadian_examples_keep_identity_separate_and_report_exact_limits",
        "notifications_are_deduplicated_coalesced_and_verification_checks_digest_and_freshness",
        "verify_plaid_verification",
    ] {
        contains(&tests, needle, "Plaid behavioral test present");
    }
    for needle in [
        "interruption_and_mutation_between_pages_recover_to_clean_run_and_replay_is_idempotent",
        "pending_to_posted_yields_one_credit_and_corrections_require_review_preserving_history",
        "reauthorize_with_fewer_grants_excludes_accounts_from_future_refreshes",
        "correction_review_required",
        "eligible_receipt_credits",
    ] {
        contains(&sync_tests, needle, "Plaid sync behavioral test present");
    }
    let base = "scripts/botcheck/tests/fixtures/plaid_fixtures/";
    for file in [
        "us_institution.json",
        "ca_institution.json",
        "unsupported_business_institution.json",
        "missing_transactions_institution.json",
        "accounts.json",
        "sync_pages.json",
        "webhook_sync_updates.json",
        "webhook_item_error.json",
        "webhook_product_unavailable.json",
    ] {
        let fixture = read(&format!("{base}{file}"));
        assert!(!fixture.trim().is_empty(), "empty Plaid fixture {file}");
    }
    let accounts = read(&format!("{base}accounts.json"));
    contains(&accounts, "acc_us_checking_1", "controlled US account");
    contains(&accounts, "\"USD\"", "US currency");
    contains(&accounts, "acc_ca_checking_1", "controlled Canadian account");
    contains(&accounts, "\"CAD\"", "Canadian currency");
    contains(&accounts, "ins_controlled_us", "US institution identity");
    contains(&accounts, "ins_controlled_ca", "Canadian institution identity");
    let sync_pages = read(&format!("{base}sync_pages.json"));
    contains(&sync_pages, "tx-pending-credit", "pending fixture row");
    contains(&sync_pages, "tx-posted-credit", "posted supersession fixture");
    contains(&sync_pages, "pending_transaction_id", "pending reference fixture");
    contains(&sync_pages, "\"removed\"", "removed event fixture");
}

fn subtle_sanitized(client: &str) {
    contains(client, "secrets and raw account numbers never enter outcomes", "sanitized client");
    contains(client, "normalized.masked_account", "masked account output");
    absent(client, "access_token = Value", "access token not logged");
}

#[test]
fn plaid_owned_files_stay_under_the_450_line_limit() {
    for path in [
        "botserver/crates/botbanking/src/plaid.rs",
        "botserver/crates/botbanking/src/plaid_eligibility.rs",
        "botserver/crates/botbanking/src/plaid_import.rs",
        "botserver/crates/botbanking/src/plaid_state.rs",
        "botserver/crates/botbanking/src/plaid_sync.rs",
        "botserver/crates/botintegrations/src/banking_plaid.rs",
        "botserver/crates/botintegrations/src/plaid_handlers.rs",
        "botserver/crates/botintegrations/src/providers/plaid.rs",
        "botserver/crates/botintegrations/src/providers/plaid/actions.rs",
        "botserver/crates/botintegrations/src/providers/plaid/client.rs",
        "botserver/crates/botintegrations/src/providers/plaid/eligibility.rs",
        "botserver/crates/botintegrations/src/providers/plaid/sync.rs",
        "botserver/crates/botintegrations/src/providers/plaid/webhook.rs",
        "botserver/crates/botintegrations/src/providers/plaid/feed.rs",
        "botserver/crates/botintegrations/src/providers/plaid/webhook_key.rs",
        "botserver/crates/botintegrations/src/plaid_http.rs",
        "botserver/crates/botintegrations/src/plaid_feed_handlers.rs",
        "botserver/crates/botintegrations/src/plaid_disconnect.rs",
        "botserver/crates/botintegrations/src/plaid_webhook_handler.rs",
        "botserver/crates/botintegrations/src/plaid_tests.rs",
        "botserver/crates/botintegrations/src/plaid_tests/sync.rs",
        "botui/ui/suite/integrations/modules/03g_banking_plaid.js",
    ] {
        let count = line_count(&read(path));
        assert!(count <= 450, "{path} has {count} lines (limit 450)");
    }
}
