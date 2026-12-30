//! Offline Rust botcheck regressions for the QA/audit issues #4318-#4326.
//!
//! These checks read the shipped sources and assert the concrete contracts
//! without spawning Node, Python, Cargo sub-builds or a browser.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn monitoring_pause_compare_and_selected_detail_resume() {
    let telemetry = read("botui/ui/suite/monitoring/live-telemetry.js");
    let compare = read("botui/ui/suite/monitoring/telemetry-compare.js");
    let drill = read("botui/ui/suite/monitoring/live-drilldown.js");

    contains(&telemetry, "if (live && live.isPaused()) state.compare && state.compare.offer(snapshot)", "paused compare feed");
    contains(&telemetry, "live.offer(offlinePayload())", "paused offline stays queued");
    contains(&telemetry, "state.compare.markUnavailable()", "paused offline comparison unavailable");
    contains(&telemetry, "state.compare.clear()", "resume clears comparison");
    contains(&telemetry, "state.compare.captureBaseline(state.displayedSnapshot)", "pause captures frozen readings");
    contains(&compare, "if (!latest)", "missing latest metric unavailable");
    contains(&compare, "if (!before)", "missing paused metric unavailable");
    contains(&compare, "monitoring-compare-unit-changed", "unit changes unavailable");
    contains(&compare, "monitoring-compare-offline", "offline comparison state");
    contains(&telemetry, "window.__gbLiveDrilldown.refresh()", "resume refreshes open selected detail");
    contains(&drill, "window.__gbLiveDrilldown.refresh = refresh", "drilldown exposes selected-detail refresh");
    contains(&drill, "if (!state.current || !state.panel || state.panel.hidden) return;", "refresh only when selected panel open");
}

#[test]
fn goals_template_rename_preserves_key_result_metadata() {
    let editor = read("botui/ui/suite/goals/modules/08_templates.js");
    let server = read("botserver/crates/botanalytics/src/goals/templates.rs");

    contains(&editor, "form.__templateKeyResults = originalKeyResults", "editor keeps original key result entries");
    contains(&editor, "form.__initialKeyResults = keyResults", "editor tracks untouched key result text");
    contains(&editor, "if (!id || rawKeyResults !== form.__initialKeyResults) payload.key_results = keyResults;", "metadata-only edit omits key_results");
    contains(&editor, "Object.assign({}, original,", "edited rows inherit hidden metadata");
    contains(&editor, "rest.lastIndexOf(\" | \")", "pipe in title is parsed from the right");
    contains(&editor, "optionalNumber", "intentional zero baselines/targets parse numerically");
    contains(&server, ".unwrap_or_else(|| stored.key_results.clone())", "server merge keeps stored key results when omitted");
    contains(&server, "draft.description,", "normalization keeps description");
    contains(&server, "start_value: Some(draft.start_value)", "normalization keeps start_value");
    contains(&server, "unit: draft.unit", "normalization keeps unit");
}

#[test]
fn goals_automation_permission_test_recognizes_scoped_admin_constant() {
    let port = read("scripts/botcheck/tests/regressions/business/batch_16/automation_states.rs");
    let automation = read("botserver/src/main_module/routes/goal_runs/automation.rs");
    let roles = read("botserver/src/security/user_role.rs");
    let fallback = read("scripts/botcheck/tests/regressions/business/batch_16/deep_link.rs");
    let consent = read("scripts/botcheck/tests/regressions/apps-ui/batch_23/autotask_consent_contracts_and_bound_selection.rs");

    contains(&port, "server_source.contains(\"if user == scope.owner_id\")", "port checks owner rule");
    contains(&port, "server_source.contains(\"resolve_user_role_for_bot(\")", "port checks bot-scoped role resolver");
    contains(
        &port,
        "server_source\n            .contains(\"role.eq_ignore_ascii_case(crate::security::user_role::ROLE_ADMIN)\")",
        "port checks canonical admin constant",
    );
    contains(&port, "server_source.contains(\"StatusCode::FORBIDDEN\")", "port checks refusal rule");
    contains(&port, "server_source.contains(\"error-goals-automation-forbidden\")", "port checks forbidden code");
    assert!(
        !port.contains("\\\"admin\\\""),
        "port no longer relies on the stale literal admin comparison"
    );
    contains(&automation, "role.eq_ignore_ascii_case(crate::security::user_role::ROLE_ADMIN)", "server admin branch intact");
    contains(&automation, "fn bind_decision(is_owner: bool, role: Option<&str>) -> bool", "isolated bind decision seam");
    contains(&automation, "bind_decision(true, None)", "owner acceptance fixture");
    contains(&automation, "bind_decision(false, Some(\"admin\"))", "admin acceptance fixture");
    contains(&automation, "bind_decision(false, Some(\"viewer\"))", "viewer refusal fixture");
    contains(&roles, "pub const ROLE_ADMIN: &str = \"admin\";", "canonical role is admin");
    contains(&fallback, "fn fallback_lands_on_runs_tab_and_keeps_key_result_context()", "3228 fallback test present");
    contains(&consent, "fn autotask_consent_contracts_and_bound_selection()", "3372 consent test present");
}

#[test]
fn goals_duplicate_checkins_are_guarded_and_retry_safe() {
    let inline = read("botui/ui/suite/goals/goals-inline.js");
    let server = read("botserver/crates/botanalytics/src/goals/check_in.rs");
    let requests = read("botserver/crates/botanalytics/src/goals_types/requests.rs");

    contains(&inline, "if (form.__checkInInFlight) return;", "duplicate submit guarded per form");
    contains(&inline, "function originatingFormIsCurrent()", "late response tied to originating form");
    contains(&inline, "host.contains(form)", "newer draft cannot be closed");
    contains(&inline, "payload.idempotency_key = form.__checkInKey;", "retry carries stable logical key");
    contains(&inline, "form.__checkInKey = null;", "accepted submission rotates key");
    contains(&requests, "pub idempotency_key: Option<String>", "check-in request accepts retry key");
    contains(&server, ".for_update()", "concurrent check-ins lock prior value");
    contains(&server, "goals-checkin:{org_id}:{branch_id}:{key_result_id}:{key}", "logical key maps to one row");
    contains(&server, ".on_conflict(okr_checkins::id)", "duplicate retry does not insert twice");
    contains(&server, "if let Some(existing) = existing", "stored check-in returned for retry");
}

#[test]
fn pos_quantity_totals_undo_and_recovery_are_preserved() {
    let recovery = read("botui/ui/suite/pos/pos-recovery.js");
    let quantity = read("botui/ui/suite/pos/pos-quantity.js");
    let pos = read("botui/ui/suite/pos/pos.js");

    contains(&recovery, "function storageUndo(entries)", "undo history sanitized for storage");
    contains(&recovery, "undo: storageUndo(undo)", "undo persisted with recovery record");
    contains(&recovery, "if (Array.isArray(data.undo))", "undo restored after reopen");
    contains(&recovery, "if (!Number.isSafeInteger(qty) || qty <= 0) return null;", "restored quantities never silently round");
    contains(&quantity, "if (max !== null && next > max)", "stock changes reject instead of capping");
    contains(&recovery, "baseUpdate.call(this, id, delta);", "refused quantity step adds no undo snapshot");
    contains(&pos, "lineCents(i.price, i.qty)", "cart totals use committed whole quantities");
}

#[test]
fn banking_filter_totals_and_statement_format_are_honest() {
    let transactions = read("botui/ui/suite/banking/modules/02_transactions_accounts.js");
    let statements = read("botui/ui/suite/banking/modules/04_pix_statements.js");
    let core = read("botui/ui/suite/banking/modules/01_core.js");
    let html = read("botui/ui/suite/banking/banking.html");
    let server = read("botserver/crates/botbanking/src/accounts_pix/default_statement_format.rs");

    contains(&html, "id=\"bankingAccountFilter\"", "account filter exists");
    contains(&core, "transactionRange", "date range state wired");
    contains(&core, "transactionAccount", "account filter state wired");
    contains(&transactions, "filteredTransactions()", "list and totals share one filter");
    contains(&transactions, "const list = txs || this.filteredTransactions();", "summary uses filtered transactions");
    contains(&transactions, "String(t.account_id || '') !== account", "other accounts excluded");
    contains(&transactions, "transactionInRange(t, range)", "out-of-range dates excluded");
    contains(&statements, "const pdf = contentType.includes('application/pdf');", "extension follows response type");
    contains(&statements, "fileName = fileName.replace(/\\.pdf$/i, '.txt');", "text never gets a PDF extension");
    contains(&statements, "if (seq !== this._statementDownloadSeq) return;", "late download cannot fire after switch");
    contains(&statements, "if (seq !== this._statementSubmitSeq) return;", "late response cannot close newer modal");
    contains(&statements, "const format = formatField && formatField.value === 'text' ? 'text' : 'txt';", "statement format normalized to supported txt/text");
    contains(&statements, "JSON.stringify({ account_id: accountId, period: period, format: format })", "statement asks for supported txt");
    contains(&server, "text/plain; charset=utf-8", "server returns readable text");
}

#[test]
fn automations_retry_switches_and_persisted_enabled_state() {
    let state = read("botui/ui/suite/automations/automations-state.js");
    let render = read("botui/ui/suite/automations/automations-render.js");

    contains(&state, "if (AutoState.saveInFlight || (saveBtn && saveBtn.disabled)) return;", "second submit cannot duplicate create");
    contains(&state, "enabled: existing ? existing.enabled !== false : true", "editing preserves paused/enabled state");
    contains(&state, "AutoState.saveInFlight = false;", "failed create re-enables save for retry");
    contains(&render, "if (AutoState.toggleInFlight[scheduleId]) return;", "toggle has in-flight guard");
    contains(&render, "delete AutoState.toggleInFlight[scheduleId];", "failed toggle can retry");
    contains(&render, "body: JSON.stringify({ enabled: !schedule.enabled })", "toggle sends confirmed inverse once");
}

#[test]
fn events_replay_refresh_count_and_status_agree() {
    let api = read("botui/ui/suite/events/00_api.js");
    let admin = read("botui/ui/suite/events/02_admin.js");
    let stream = read("botui/ui/suite/events/04_stream.js");

    contains(&api, "if (!key || seen[key]) return;", "refresh dedupes dead-letter rows");
    contains(&api, "ApiDelivery.prototype.isDelivered", "client records delivered event status");
    contains(&api, "sharedOutcomes[idempotencyKey] = outcome;", "confirmed receipt stored outside list refresh");
    contains(&api, "outcome.stale = true;", "failed refresh marks the list stale");
    contains(&api, "return outcome;", "failed refresh keeps the confirmed replay outcome");
    contains(&admin, "if (NS.delivery && NS.delivery.lastKey) return NS.delivery.lastKey;", "repeat replay keeps original key");
    contains(&admin, "NS.admin.setState(\"denied\"", "restricted replay transitions to denied");
    contains(&stream, "events-delivery-delivered", "timeline status reflects delivery");
    contains(&stream, "var nextStatus = document.getElementById(\"events-inspector-status\");", "inspector status survives rerender");
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let ftl = read(&format!("botlib/locales/{locale}/ui-events.ftl"));
        contains(&ftl, "events-delivery-delivered =", "delivered status locale");
    }
}

#[test]
fn goals_run_policy_strict_persisted_modes_and_permissive_conversion() {
    let policy = read("botserver/crates/botanalytics/src/goals/run_policy.rs");
    let tests = read("botserver/crates/botanalytics/src/goals/run_policy_tests.rs");
    let module = read("botserver/crates/botanalytics/src/goals/mod.rs");
    let ci = read(".github/workflows/ci.yml");

    contains(&policy, "match label {\n            \"real\" => Some(Self::Real),\n            \"demo\" => Some(Self::Demo),\n            _ => None,\n        }", "stored labels stay canonical");
    contains(&policy, "label.trim().to_ascii_lowercase().as_str()", "permissive conversion separate");
    contains(&policy, "pub fn from_label(label: &str) -> Self", "permissive conversion named");
    contains(&tests, "assert!(!demo_flag(Some(\"0\")));", "demo flag off for unexpected values");
    contains(&tests, "assert!(demo_flag(Some(\" TRUE \")));", "demo flag accepts normalized truthy value");
    contains(&tests, "assert_eq!(RunMode::from_label(\" DeMo \"), RunMode::Demo);", "permissive conversion normalizes case and whitespace");
    contains(&tests, "assert_eq!(RunMode::from_label(\" REAL \"), RunMode::Real);", "permissive real conversion covered");
    contains(&tests, "RunMode::from_label(\"anything-else\"), RunMode::Real", "permissive conversion covered");
    contains(&tests, "assert_eq!(RunMode::parse_label(\"real\"), Some(RunMode::Real));", "canonical real accepted");
    contains(&tests, "assert_eq!(RunMode::parse_label(\"demo\"), Some(RunMode::Demo));", "canonical demo accepted");
    contains(&tests, "for label in [\"\", \"REAL\", \"DEMO\", \" real \", \" DeMo \", \"demo \", \"future\", \"real-mode\"]", "stored variants rejected");
    contains(&tests, "assert_eq!(RunMode::parse_label(label), None, \"label: {label:?}\");", "rejected variants asserted");
    assert!(!tests.contains("parse_label(\" real \")"), "stale permissive stored expectation removed");
    assert!(!tests.contains("parse_label(\" DEMO \")"), "stale uppercase stored expectation removed");
    contains(&tests, "fn a_program_reports_its_value_as_json_or_a_bare_number()", "JSON parser test included in module");
    contains(&module, "#[path = \"run_policy_tests.rs\"]\nmod run_policy_tests;", "run policy module wired into botanalytics tests");
    contains(&ci, "          - botanalytics", "CI unit test matrix includes botanalytics");
}
