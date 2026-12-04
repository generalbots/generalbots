/**
 * Offline verification for #2457 Office-fidelity harness and QA lab slice.
 * Run with: node botui/ui/suite/tests/webtest-office-fidelity.js
 *
 * Ordered modules under ./webtest-office-fidelity/:
 *   00_harness.js      counters, assertions, shared-vm loader, coverage print
 *   01_host.js         deterministic Node host; real export IIFEs loaded once
 *   02_zip.js          independent store-only ZIP reader + OOXML primitives
 *   03_features.js     fixed feature schema + deterministic scoring
 *   04_corpus.js       generated + hand-built OOXML corpus fixtures
 *   10_roundtrip.js    structural feature checks + known degradations
 *   11_helpers.js      real render/export/preview helper runtime checks
 *   12_fuzz.js         malformed ZIP and resource-cap checks
 *   20_static.js       [STATIC] production-source assertions
 *   25_recent_fixes.js [STATIC] guards for the #2457 fixes already landed
 *   28_agent_undo.js   [KNOWN BUG] #2448 criterion 4: no batch-identity undo verb
 *   30_coverage.js     matrix derived from recorded results
 *
 * No server, browser, cargo, CDN or i18n change is involved. Nothing is
 * committed by this suite; the driver owns issue closure and deployment.
 */
"use strict";

var harness = require("./webtest-office-fidelity/00_harness");

require("./webtest-office-fidelity/10_roundtrip");
require("./webtest-office-fidelity/11_helpers");
require("./webtest-office-fidelity/12_fuzz");
require("./webtest-office-fidelity/20_static");
require("./webtest-office-fidelity/25_recent_fixes");
require("./webtest-office-fidelity/26_kb_citation");
require("./webtest-office-fidelity/27_kb_backfill");
require("./webtest-office-fidelity/28_agent_undo");
require("./webtest-office-fidelity/29_sheet_scale_guard");
require("./webtest-office-fidelity/30_kb_edit_eviction");
require("./webtest-office-fidelity/31_chat_citation_inject");
require("./webtest-office-fidelity/32_kb_clause_fallback");
require("./webtest-office-fidelity/33_access_audit");
require("./webtest-office-fidelity/34_perf_marks");
require("./webtest-office-fidelity/35_sharing_gaps");
require("./webtest-office-fidelity/36_link_expiry");
require("./webtest-office-fidelity/37_sheet_toolbar_theme");
require("./webtest-office-fidelity/38_chunker_prose");
require("./webtest-office-fidelity/39_admin_verb_rbac");
require("./webtest-office-fidelity/40_agent_parity_gaps");
require("./webtest-office-fidelity/41_consent_preview_ui");
require("./webtest-office-fidelity/42_fidelity_coverage_matrix");
require("./webtest-office-fidelity/43_citation_directive");
require("./webtest-office-fidelity/44_sharing_acl_gaps");
require("./webtest-office-fidelity/45_sheet_scale_fixes");
require("./webtest-office-fidelity/46_export_acl_gate");
require("./webtest-office-fidelity/47_activity_ip_wiring");
require("./webtest-office-fidelity/48_sheet_a11y_live");
require("./webtest-office-fidelity/49_track_changes_admin_gate");
require("./webtest-office-fidelity/50_docs_collab_docid");
require("./webtest-office-fidelity/51_docs_collab_lifecycle");
require("./webtest-office-fidelity/52_docs_blank_collab");
require("./webtest-office-fidelity/53_interop_gaps");
require("./webtest-office-fidelity/54_view_ip_hook");
require("./webtest-office-fidelity/55_link_download_policy");
require("./webtest-office-fidelity/56_clippy_baseline_gate");
require("./webtest-office-fidelity/57_link_inventory");
require("./webtest-office-fidelity/58_agent_undo_gap");
require("./webtest-office-fidelity/59_confirm_cancel_gate");
require("./webtest-office-fidelity/60_transfer_audit_gap");
require("./webtest-office-fidelity/61_db_failure_debt");
require("./webtest-office-fidelity/62_undo_transfer_guard");
require("./webtest-office-fidelity/63_suite_asset_refs");
require("./webtest-office-fidelity/64_settings_fetch_budget");
require("./webtest-office-fidelity/65_collab_backoff");
require("./webtest-office-fidelity/66_theme_single_owner");
require("./webtest-office-fidelity/67_i18n_key_coverage");
require("./webtest-office-fidelity/68_reflow_idle_budget");
require("./webtest-office-fidelity/69_slides_route_contract");
require("./webtest-office-fidelity/70_undo_route_wiring");
require("./webtest-office-fidelity/71_reflow_root_causes");
require("./webtest-office-fidelity/72_ai_endpoints");
require("./webtest-office-fidelity/73_drive_cloud_surface_gate");
require("./webtest-office-fidelity/74_boot_reflow_scope");
require("./webtest-office-fidelity/75_chat_boot_incremental");
require("./webtest-office-fidelity/76_boot_idle_chunks");
require("./webtest-office-fidelity/77_settings_partials_route");
require("./webtest-office-fidelity/78_boot_theme_reflow");
require("./webtest-office-fidelity/79_settings_showtoast_boot");
require("./webtest-office-fidelity/80_deeplink_auth_gate");
require("./webtest-office-fidelity/81_i18n_cache_revision");
require("./webtest-office-fidelity/82_chat_access_failure");
require("./webtest-office-fidelity/82b_chat_access_failure_nonvacuity");
require("./webtest-office-fidelity/83_local_partials_serving");
require("./webtest-office-fidelity/84_export_progress_cancel");
require("./webtest-office-fidelity/85_slides_import_persistence");
require("./webtest-office-fidelity/86_sweep_null_dropdown_resolve");
require("./webtest-office-fidelity/87_tasks_reinit_idempotence");
require("./webtest-office-fidelity/88_calendar_events_normalize");
require("./webtest-office-fidelity/89_cloud_shared_assets");
require("./webtest-office-fidelity/90_session_gated_pollers");
require("./webtest-office-fidelity/91_chrome_idle_task_budget");
require("./webtest-office-fidelity/92_app_scoped_pollers");
require("./webtest-office-fidelity/93_vm_tabs_poller_gate");
require("./webtest-office-fidelity/94_auth_fetch_budget");
require("./webtest-office-fidelity/95_open_close_null_classlist");
require("./webtest-office-fidelity/96_designer_reopen");
require("./webtest-office-fidelity/97_browser_toolbar_resolve");
require("./webtest-office-fidelity/98_integrations_connections_guards");
require("./webtest-office-fidelity/99_monitoring_partials_route");
require("./webtest-office-fidelity/100_tour_app_scope");
require("./webtest-office-fidelity/30_coverage");

harness.finish();
