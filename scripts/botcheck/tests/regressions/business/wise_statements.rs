//! Offline Rust botcheck regression for issue #4393.
//!
//! Verifies the Wise read-only balance statement connector contract without
//! a server, Vault, database, browser or live provider: bounded statement
//! planning, stable source-key adaptation, fee/conversion classification,
//! read-only consent enforcement, no transfer inheritance, honest catalog
//! availability, localized selectors/status UI and preserved statement history.

use std::fs;
use std::path::PathBuf;

#[path = "../../../../../botserver/crates/botintegrations/src/banking_capability.rs"]
mod banking_capability;

use banking_capability::{
    capability_allows_action, disable_statement_capability, effective_statement_capability,
    parse_statement_capability_flag, statement_capability, StatementCapability,
    StatementEvidenceSnapshot,
};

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

#[test]
fn wise_statement_planner_is_bounded_and_read_only() {
    let logic = read("botserver/crates/botintegrations/src/wise_statements.rs");
    contains(&logic, "pub const WISE_STATEMENT_MAX_DAYS: i64 = 469;", "Wise 469-day bound");
    contains(&logic, "statement.json", "Wise balance statement JSON endpoint");
    contains(&logic, "intervalStart", "Wise interval start query parameter");
    contains(&logic, "intervalEnd", "Wise interval end query parameter");
    contains(&logic, "type", "Wise statement type");
    contains(&logic, "COMPACT", "fee-retaining compact statement type");
    contains(&logic, "balance-statements", "Wise balance statement path");
    contains(&logic, "profile_id must be a Wise numeric identifier", "profile validation");
    contains(&logic, "balance_id must be a Wise numeric identifier", "balance validation");
    contains(&logic, "WISE_STATEMENT_MAX_DAYS", "bounded statement interval constant");
}

#[test]
fn wise_adapter_classifies_statement_outcomes_distinctly() {
    let logic = read("botserver/crates/botintegrations/src/wise_statements.rs");
    for code in [
        "statement_permission_missing",
        "statement_reauthorization_required",
        "statement_access_unsupported",
        "statement_response_partial",
        "statement_response_invalid",
        "statement_request_invalid",
        "statement_rate_limited",
        "statement_provider_unavailable",
    ] {
        contains(&logic, code, "distinct Wise statement outcome");
    }
    contains(&logic, "requires_authorization", "authorization requirement is explicit");
    contains(&logic, "classify_http_failure", "provider failure classification");

    let adapter = read("botserver/crates/botintegrations/src/providers/wise.rs");
    contains(&adapter, "wise.statements.list", "read-only statement action");
    contains(&adapter, "WISE_IMPLEMENTED_ACTIONS", "Wise action registry");
    contains(&adapter, "wise.transfers.create", "legacy transfer action remains callable");
    contains(
        &adapter,
        "actions.retain(|action| action.name != \"wise.transfers.create\")",
        "assistant-safe catalog never inherits transfer",
    );
    contains(&adapter, "plan_from_params", "statement parameters validated before network");
    contains(&adapter, "adapt_statement", "statement response normalized before returning");
    contains(&adapter, "PartialResponse", "partial response is distinguished");
    contains(&logic, "ReauthorizationRequired", "renewed authorization is distinguished");
    contains(&logic, "PermissionMissing", "balance-only permission gap is distinguished");
    absent(&adapter, "#[allow", "no lint suppressions");
}

#[test]
fn wise_statement_rows_retain_currency_fees_conversion_and_direction() {
    let logic = read("botserver/crates/botintegrations/src/wise_statements_adapt.rs");
    for field in [
        "original_currency",
        "original_amount_minor",
        "fee_minor",
        "fee_currency",
        "conversion_link",
        "conversion_rate",
        "movement_kind",
        "is_internal_movement",
        "is_fee",
        "is_customer_receipt",
        "amount_minor",
        "direction",
        "source_key",
    ] {
        contains(&logic, field, "retained Wise statement field");
    }
    contains(&logic, "INCOMING_CROSS_BALANCE", "internal cross-balance classification");
    contains(&logic, "OUTGOING_CROSS_BALANCE", "internal cross-balance classification");
    contains(&logic, "CONVERSION", "conversion classification");
    contains(&logic, "internal_balance_movement", "internal movement classification");
    contains(&logic, "customer_receipt", "external customer receipt classification");
    contains(&logic, "pub fn merge_statement_pages", "statement page merge");
    contains(&logic, "duplicates_skipped", "overlapping windows deduplicated");
    contains(&logic, "wise:{balance_id}:{normalized_currency}:{value}", "stable source key");
    contains(&logic, "mask_description", "statement text masked");
    contains(&logic, "complete: true", "complete pages marked");
    contains(&logic, "WiseStatementError::PartialResponse", "incomplete provider payload rejected");
}

#[test]
fn wise_feed_path_is_server_enforced_and_never_inherits_transfer() {
    let handler = read("botserver/crates/botintegrations/src/banking_wise.rs");
    contains(&handler, "authorize_statements(&binding, now)", "statement scope checked server-side");
    contains(&handler, "authorize_account(&binding, &selection.balance_id, now)", "selected balances checked against grant");
    contains(&handler, "action_allowed_for_feed(\"wise\", \"wise.statements.list\", true)", "feed action guard");
    contains(&handler, "persist_staged_import", "normalized rows committed through shared importer");
    contains(&handler, "StagedImport::begin", "staged import path");
    contains(&handler, "last_verified_statement_start", "verified statement period recorded");
    contains(&handler, "last_verified_statement_currency", "verified currency recorded");
    absent(&handler, "wise.transfers.create", "statement sync path never calls transfers");
    absent(&handler, "transfers.create", "statement sync path never calls transfers");
    let support = read("botserver/crates/botintegrations/src/banking_wise_support.rs");
    contains(&support, "last_statement_outcome = Some(code.to_string())", "failed outcome recorded without advancing verified history");
    absent(&support, "wise.transfers.create", "statement support path never calls transfers");

    let core = read("botserver/crates/botintegrations/src/banking_core.rs");
    contains(&core, "authorize_statements", "consent-level statement authorization");
    contains(&core, "read-only statement scope", "explicit statement scope rule");
    contains(&core, "MissingRequiredScope", "insufficient existing grant remains distinct");

    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    contains(&routes, "/banking/wise/statements", "Wise statement sync route mounted");
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    contains(&inventory, "/banking/wise/statements", "Wise statement route inventoried");

    let banking = read("botserver/crates/botintegrations/src/banking.rs");
    contains(&banking, "last_verified_statement_start", "persisted statement period");
    contains(&banking, "last_statement_error", "persisted statement failure");
    contains(&banking, "last_verified_statement_period", "public last verified statement period");
    contains(&banking, "last_verified_currency", "public selected currency");
    assert!(
        banking.matches("last_verified_statement_start").count() >= 3,
        "statement period must be loaded, saved and exposed"
    );
    let migration = read("botserver/migrations/6.10.7-banking-consent/up.sql");
    for column in [
        "last_verified_statement_start",
        "last_verified_statement_end",
        "last_verified_statement_currency",
        "last_verified_statement_at",
        "last_statement_outcome",
        "last_statement_error",
    ] {
        contains(&migration, column, "consent statement history column");
    }
    let actions = read("botserver/crates/botintegrations/src/handlers_actions.rs");
    for code in [
        "ERR_STATEMENT_PERMISSION_MISSING",
        "ERR_STATEMENT_REAUTHORIZATION_REQUIRED",
        "ERR_STATEMENT_ACCESS_UNSUPPORTED",
        "ERR_STATEMENT_RESPONSE_PARTIAL",
    ] {
        contains(&actions, code, "statement action error maps to distinct HTTP outcome");
    }
}

#[test]
fn wise_internal_and_fee_rows_are_never_customer_receipt_credits() {
    let feed_model = read("botserver/crates/botbanking/src/feed_model.rs");
    contains(&feed_model, "is_non_receipt_provider_movement", "non-receipt provider movement guard");
    contains(&feed_model, "wise:conversion:", "conversion rows excluded from receipt review");
    contains(&feed_model, "wise:cross-balance:", "cross-balance rows excluded from receipt review");
    contains(&feed_model, "wise:fee:", "fee rows excluded from receipt review");
    contains(&feed_model, "&& !is_non_receipt_provider_movement(&stored.transaction)", "eligibility filter applies guard");
    let support = read("botserver/crates/botintegrations/src/banking_wise_support.rs");
    contains(&support, "row.is_internal_movement", "internal movement marker retained on feed rows");
    contains(&support, "row.is_fee", "fee marker retained on feed rows");
    contains(&support, "row.conversion_link", "conversion link retained on feed rows");
}

#[test]
fn wise_catalog_matches_implemented_read_actions_without_duplicates() {
    let catalog = read("botserver/src/apps/integration_catalog/providers/banking.rs");
    contains(&catalog, "\"wise\"", "single Wise Banking entry");
    contains(&catalog, "actions: BANKING_FEED_ACTIONS", "Wise advertises read-only feed profile");
    let finance = read("botserver/src/apps/integration_catalog/providers/finance.rs");
    absent(&finance, "\"wise\"", "Wise not duplicated under Finance");
    let actions = read("botserver/src/apps/integration_catalog/actions/transactions.rs");
    contains(&actions, "statements.list", "statement action advertised");
    let generic = read("botserver/crates/botintegrations/src/providers/generic/finance.rs");
    contains(&generic, "wise.statements.list", "statement action implemented in adapter key set");
    contains(&generic, "balance-statements/{balance_id}/statement.json", "statement endpoint path");
    let scrub = read("botserver/crates/botintegrations/src/providers/scrub_embedded_tokens.rs");
    contains(&scrub, "wise::WiseAdapter::new(&generic::finance::WISE_SPEC)", "Wise adapter registered under stable slug");
    let registry = read("botserver/crates/botintegrations/src/providers/mod.rs");
    contains(&registry, "pub mod wise;", "Wise adapter module declared");
}

#[test]
fn wise_ui_displays_currency_period_selectors_and_states_in_all_locales() {
    let module = read("botui/ui/suite/integrations/modules/03f_wise_statements.js");
    contains(&module, "data-wise-profile", "profile selector");
    contains(&module, "data-wise-balance", "balance selector");
    contains(&module, "data-wise-currency", "selected currency display");
    contains(&module, "data-wise-period", "last verified statement period display");
    contains(&module, "data-wise-status", "live status region");
    contains(&module, "role=\"status\" aria-live=\"polite\"", "polite live announcement");
    contains(&module, "/banking/wise/statements", "UI calls read-only statement endpoint");
    contains(&module, "wise.accounts.list", "profile lookup through action registry");
    contains(&module, "wise.balances.get", "balance lookup through action registry");
    contains(&module, "statement_permission_missing", "missing permission outcome shown");
    contains(&module, "statement_reauthorization_required", "renewed authorization outcome shown");
    contains(&module, "statement_response_partial", "partial response outcome shown");
    contains(&module, "integrations-banking-wise-currency", "localized currency label");
    contains(&module, "integrations-banking-wise-period", "localized period label");
    contains(&module, "data-wise-statement-summary", "connected row shows Wise statement summary");
    contains(&module, "statement_capability_enabled", "disabled capability state is read from the connection");
    contains(&module, "statement_capability_disabled", "disabled capability outcome is mapped");
    contains(&module, "integrations-banking-wise-capability-disabled", "disabled capability text is localized");
    contains(&module, "/banking/wise/capability", "UI toggles the statement capability endpoint");
    contains(&module, "wise-toggle-capability", "UI exposes the statement capability toggle");
    absent(&module, "wise.transfers.create", "UI never invokes transfers");
    absent(&module, "transfers.create", "UI never invokes transfers");

    let html = read("botui/ui/suite/integrations/integrations.html");
    contains(&html, "03f_wise_statements.js", "Wise statement module loaded");
    contains(&html, "integrations-wise-statements.css", "Wise statement stylesheet loaded");
    let css = read("botui/ui/suite/integrations/integrations-wise-statements.css");
    contains(&css, "box-shadow: var(--id-focus)", "keyboard focus uses identity focus token");
    contains(&css, "var(--integrations-border)", "styles use identity tokens");
    absent(&css, "outline: var(--id-focus)", "focus token used as shadow");
    absent(&css, "http://", "no remote assets");
    absent(&css, "https://", "no remote assets");

    let keys = [
        "integrations-banking-wise-title =",
        "integrations-banking-wise-profile =",
        "integrations-banking-wise-balance =",
        "integrations-banking-wise-currency =",
        "integrations-banking-wise-period =",
        "integrations-banking-wise-period-start =",
        "integrations-banking-wise-period-end =",
        "integrations-banking-wise-load-profiles =",
        "integrations-banking-wise-load-balances =",
        "integrations-banking-wise-select-profile =",
        "integrations-banking-wise-select-balance =",
        "integrations-banking-wise-sync =",
        "integrations-banking-wise-syncing =",
        "integrations-banking-wise-verified =",
        "integrations-banking-wise-permission-missing =",
        "integrations-banking-wise-reauthorization-required =",
        "integrations-banking-wise-access-unsupported =",
        "integrations-banking-wise-partial-response =",
        "integrations-banking-wise-consent-required =",
        "integrations-banking-wise-account-not-authorized =",
        "integrations-banking-wise-sync-failed =",
        "integrations-banking-wise-no-profiles =",
        "integrations-banking-wise-no-balances =",
        "integrations-banking-wise-safety-note =",
        "integrations-banking-wise-capability-disabled =",
        "integrations-banking-wise-capability-enabled =",
        "integrations-banking-wise-capability-disable =",
        "integrations-banking-wise-capability-enable =",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in keys {
            contains(&catalog, key, "Wise locale key");
        }
    }
}

#[test]
fn wise_statement_capability_disables_feed_only_and_preserves_evidence() {
    assert_eq!(statement_capability(None, None), StatementCapability::Enabled);
    assert_eq!(parse_statement_capability_flag("  "), None);
    assert_eq!(parse_statement_capability_flag("true"), Some(true));
    assert_eq!(parse_statement_capability_flag("off"), Some(false));
    assert_eq!(parse_statement_capability_flag("unexpected-token"), Some(false));
    assert_eq!(effective_statement_capability("wise", Some("on"), None), StatementCapability::Enabled);
    assert_eq!(effective_statement_capability("wise", Some("off"), None), StatementCapability::Disabled);
    assert_eq!(effective_statement_capability("wise", None, Some("disabled")), StatementCapability::Disabled);
    assert_eq!(effective_statement_capability("pluggy", Some("off"), None), StatementCapability::Enabled);
    assert_eq!(effective_statement_capability("pluggy", None, Some("off")), StatementCapability::Disabled);
    let disabled = effective_statement_capability("wise", Some("off"), None);
    assert!(!capability_allows_action(disabled, "wise.statements.list"));
    assert!(capability_allows_action(disabled, "wise.accounts.list"));
    assert!(capability_allows_action(disabled, "wise.balances.get"));
    assert!(capability_allows_action(disabled, "wise.transfers.create"));

    let evidence = StatementEvidenceSnapshot {
        statement_scope_count: 2,
        last_verified_statement_start: Some("2026-01-01T00:00:00Z".to_string()),
        last_verified_statement_end: Some("2026-02-01T00:00:00Z".to_string()),
        last_verified_statement_currency: Some("USD, EUR".to_string()),
        statement_transaction_count: 3,
        allocation_count: 1,
    };
    let (capability, preserved) = disable_statement_capability(Some("off"), Some("false"), &evidence);
    assert_eq!(capability, StatementCapability::Disabled);
    assert_eq!(preserved, evidence);

    let capability_module = read("botserver/crates/botintegrations/src/banking_capability.rs");
    for needle in [
        "WISE_STATEMENT_CAPABILITY_ENV", "WISE_STATEMENT_CAPABILITY_CONFIG_KEY",
        "ERR_STATEMENT_CAPABILITY_DISABLED", "statement_capability_disabled",
        "effective_statement_capability", "capability_allows_action", "StatementEvidenceSnapshot",
    ] {
        contains(&capability_module, needle, "Wise statement capability policy");
    }
    let handler = read("botserver/crates/botintegrations/src/banking_wise.rs");
    contains(&handler, "statement_capability_enabled_for_row(&row)", "statement sync checks capability");
    contains(&handler, "capability_disabled_view(existing_consent.as_ref(), now)", "disabled capability keeps evidence");
    let disabled_gate = handler.find("capability_disabled_view(existing_consent.as_ref(), now)").unwrap_or(usize::MAX);
    let statement_auth = handler.find("consent.authorize_statements(&binding, now)").unwrap_or(0);
    assert!(disabled_gate < statement_auth, "disabled capability stops before consent mutation or provider dispatch");
    absent(&handler, "billing_payment_allocations", "statement sync never deletes allocations");
    absent(&handler, "DELETE FROM", "statement sync never deletes stored evidence");
    let support = read("botserver/crates/botintegrations/src/banking_wise_support.rs");
    contains(&support, "capability_disabled_view", "disabled capability view helper");
    contains(&support, "ERR_STATEMENT_CAPABILITY_DISABLED", "disabled capability error code");
    absent(&support, "billing_payment_allocations", "support never touches allocations");
    absent(&support, "DELETE FROM", "support never deletes stored evidence");

    let toggle = read("botserver/crates/botintegrations/src/banking_wise_capability.rs");
    contains(&toggle, "pub async fn set_capability", "capability disable handler exists");
    contains(&toggle, "repository::set_configuration_flag", "disable only updates capability flag");
    contains(&toggle, "WISE_STATEMENT_CAPABILITY_CONFIG_KEY", "capability flag key reused");
    contains(&toggle, "public_consent_view(value, now)", "statement evidence remains visible");
    for forbidden in [
        "billing_payment_allocations", "billing_receipt_traces", "banking_feed_transaction_history",
        "banking_consents", "DELETE FROM", "vault.delete",
    ] {
        absent(&toggle, forbidden, "capability toggle preserves stored records and credentials");
    }
    let repo = read("botserver/crates/botintegrations/src/repository.rs");
    contains(&repo, "pub fn set_configuration_flag", "configuration flag helper");
    contains(&repo, "jsonb_build_object($5::text, $6::jsonb)", "capability flag keeps configuration");
    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    contains(&routes, "/banking/wise/capability", "capability toggle route mounted");
    contains(&routes, "banking_wise_capability::set_capability", "capability toggle handler wired");
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    contains(&inventory, "/banking/wise/capability", "capability toggle inventoried");
    let banking = read("botserver/crates/botintegrations/src/banking.rs");
    contains(&banking, "statement_capability_for_configuration", "capability parsed from connection config");
    contains(&banking, "capability_allows_action(statement_capability, action)", "dispatch blocks only statements");
    contains(&banking, "ERR_STATEMENT_CAPABILITY_DISABLED", "disabled capability dispatch outcome");
    let actions = read("botserver/crates/botintegrations/src/handlers_actions.rs");
    contains(&actions, "ERR_STATEMENT_CAPABILITY_DISABLED", "disabled capability HTTP outcome");
    let connected = read("botserver/crates/botintegrations/src/banking_handlers.rs");
    contains(&connected, "\"statement_capability_enabled\"", "connection view exposes capability state");
    let wise = read("botserver/crates/botintegrations/src/providers/wise.rs");
    contains(&wise, "effective_statement_capability", "assistant-safe catalog honors disabled capability");
    let lib = read("botserver/crates/botintegrations/src/lib.rs");
    contains(&lib, "pub mod banking_capability;", "capability module declared");
    contains(&lib, "pub mod banking_wise_capability;", "capability handler module declared");
}
