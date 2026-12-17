//! Offline Rust botcheck regression for issue #4393.
//!
//! Verifies the Wise read-only balance statement connector contract without
//! a server, Vault, database, browser or live provider: bounded statement
//! planning, stable source-key adaptation, fee/conversion classification,
//! read-only consent enforcement, no transfer inheritance, honest catalog
//! availability, localized selectors/status UI and preserved statement history.

use std::fs;
use std::path::PathBuf;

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
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in keys {
            contains(&catalog, key, "Wise locale key");
        }
    }
}
