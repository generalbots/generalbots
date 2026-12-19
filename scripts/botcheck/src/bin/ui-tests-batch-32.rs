//! Offline Rust port of the issue #3542–#3550 UI contract tests (batch 32).

#[path = "ui_tests_batch_32/common.rs"]
mod common;
#[path = "ui_tests_batch_32/issue_3542.rs"]
mod issue_3542;
#[path = "ui_tests_batch_32/issue_3543.rs"]
mod issue_3543;
#[path = "ui_tests_batch_32/issue_3544.rs"]
mod issue_3544;
#[path = "ui_tests_batch_32/issue_3545.rs"]
mod issue_3545;
#[path = "ui_tests_batch_32/issue_3546.rs"]
mod issue_3546;
#[path = "ui_tests_batch_32/issue_3547.rs"]
mod issue_3547;
#[path = "ui_tests_batch_32/issue_3549.rs"]
mod issue_3549;
#[path = "ui_tests_batch_32/issue_3550.rs"]
mod issue_3550;
#[path = "ui_tests_batch_32/timer_model.rs"]
mod timer_model;

macro_rules! ported_checks {
    ($(($test_name:ident, $module:ident :: $check:ident, $label:expr)),* $(,)?) => {
        fn all_checks() -> Vec<(&'static str, fn() -> Result<(), String>)> {
            vec![$(( $label, $module::$check as fn() -> Result<(), String> )),*]
        }
        #[cfg(test)]
        mod tests {
            $(#[test]
            fn $test_name() -> Result<(), String> {
                super::$module::$check()
            })*
        }
    };
}

ported_checks![
    (issue_3542_offline_retired_endpoint, issue_3542::issue_3542_retired_endpoint_removed, "issue_3542_offline: retired endpoint gone"),
    (issue_3542_offline_chat_empty_scripts, issue_3542::issue_3542_chat_empty_and_scripts, "issue_3542_offline: chat empty action and scripts"),
    (issue_3542_offline_goal_handoff, issue_3542::issue_3542_goal_handoff, "issue_3542_offline: goal handoff"),
    (issue_3542_offline_legacy_routes, issue_3542::issue_3542_legacy_routes, "issue_3542_offline: legacy routes"),
    (issue_3542_offline_goal_resolver, issue_3542::issue_3542_goal_resolver_contract, "issue_3542_offline: goal resolver"),
    (issue_3542_offline_locales, issue_3542::issue_3542_locale_strings, "issue_3542_offline: locale strings"),
    (issue_3542_offline_handoff_draft, issue_3542::issue_3542_goal_handoff_draft_and_panel, "issue_3542_offline: goal draft and panel"),
    (issue_3542_offline_unavailable, issue_3542::issue_3542_goal_unavailable, "issue_3542_offline: unavailable chat"),
    (issue_3543_offline_snap, issue_3543::issue_3543_snap_nearest_grid_and_edges, "issue_3543_offline: snap grid and edges"),
    (issue_3543_offline_delete, issue_3543::issue_3543_delete_recoverable, "issue_3543_offline: delete recoverable"),
    (issue_3543_offline_edit, issue_3543::issue_3543_edit_recoverable, "issue_3543_offline: edit recoverable"),
    (issue_3543_offline_arrange, issue_3543::issue_3543_arrange_grid_and_undo, "issue_3543_offline: arrange grid and undo"),
    (issue_3543_offline_view, issue_3543::issue_3543_list_view_and_hide_board, "issue_3543_offline: list view and hide board"),
    (issue_3543_offline_surfaces, issue_3543::issue_3543_modules_order_and_surfaces, "issue_3543_offline: module order and surfaces"),
    (issue_3543_offline_locales, issue_3543::issue_3543_locale_strings, "issue_3543_offline: locale strings"),
    (issue_3543_offline_guide, issue_3543::issue_3543_user_guide, "issue_3543_offline: user guide"),
    (issue_3544_offline_glossary, issue_3544::issue_3544_glossary_in_place, "issue_3544_offline: glossary in place"),
    (issue_3544_offline_dirty, issue_3544::issue_3544_dirty_segment_rules, "issue_3544_offline: dirty segment rules"),
    (issue_3544_offline_retry, issue_3544::issue_3544_unresolved_retry_and_edit, "issue_3544_offline: unresolved retry and edit"),
    (issue_3544_offline_estimate, issue_3544::issue_3544_paid_estimate_and_approval, "issue_3544_offline: paid estimate and approval"),
    (issue_3544_offline_aligned, issue_3544::issue_3544_aligned_rows, "issue_3544_offline: aligned rows"),
    (issue_3545_offline_ingest, issue_3545::issue_3545_job_envelope_ingest, "issue_3545_offline: job envelope ingest"),
    (issue_3545_offline_changes, issue_3545::issue_3545_change_summary, "issue_3545_offline: change summary"),
    (issue_3545_offline_dirty, issue_3545::issue_3545_mark_dirty_invalidates_dry_run, "issue_3545_offline: mark dirty invalidates dry run"),
    (issue_3545_offline_review, issue_3545::issue_3545_plan_review_render, "issue_3545_offline: plan review render"),
    (issue_3545_offline_context, issue_3545::issue_3545_contextual_chat_scope, "issue_3545_offline: contextual chat scope"),
    (issue_3545_offline_panel, issue_3545::issue_3545_mapping_panel_html, "issue_3545_offline: mapping panel html"),
    (issue_3545_offline_modes, issue_3545::issue_3545_dry_run_execution_labels, "issue_3545_offline: dry-run and execution labels"),
    (issue_3545_offline_preview, issue_3545::issue_3545_preview_blocks_writes, "issue_3545_offline: preview blocks writes"),
    (issue_3545_offline_locales, issue_3545::issue_3545_locale_keys, "issue_3545_offline: locale keys"),
    (issue_3546_offline_preview, issue_3546::issue_3546_preview_fit_fill_and_apply, "issue_3546_offline: preview fit/fill and apply"),
    (issue_3546_offline_undo_builtin, issue_3546::issue_3546_undo_restores_builtin, "issue_3546_offline: undo restores builtin"),
    (issue_3546_offline_undo_photo, issue_3546::issue_3546_undo_restores_photo_and_account_isolation, "issue_3546_offline: undo restores photo and account isolation"),
    (issue_3546_offline_bundled_preview, issue_3546::issue_3546_bundled_preview_fit_crop, "issue_3546_offline: bundled preview fit/crop"),
    (issue_3546_offline_sources, issue_3546::issue_3546_sources_never_write_image, "issue_3546_offline: sources never write image"),
    (issue_3547_offline_normal, issue_3547::issue_3547_normal_completion, "issue_3547_offline: normal completion"),
    (issue_3547_offline_sleep, issue_3547::issue_3547_sleep_completion, "issue_3547_offline: sleep completion"),
    (issue_3547_offline_reopen_legacy, issue_3547::issue_3547_reopen_and_legacy_zero, "issue_3547_offline: reopen and legacy zero"),
    (issue_3547_offline_start_break, issue_3547::issue_3547_start_and_break_completion, "issue_3547_offline: start and break completion"),
    (issue_3547_offline_destroy_locales, issue_3547::issue_3547_destroy_and_locale_keys, "issue_3547_offline: destroy and locale keys"),
    (issue_3549_offline_item_name, issue_3549::issue_3549_item_name, "issue_3549_offline: item name"),
    (issue_3549_offline_confirm, issue_3549::issue_3549_confirm_dialog, "issue_3549_offline: confirm dialog"),
    (issue_3549_offline_restore, issue_3549::issue_3549_restore_contracts, "issue_3549_offline: restore contracts"),
    (issue_3549_offline_empty, issue_3549::issue_3549_empty_trash_contracts, "issue_3549_offline: empty trash contracts"),
    (issue_3549_offline_partial, issue_3549::issue_3549_partial_empty_contracts, "issue_3549_offline: partial empty contracts"),
    (issue_3550_offline_late_get, issue_3550::issue_3550_late_get_dropped, "issue_3550_offline: late editor GET dropped"),
    (issue_3550_offline_debounced, issue_3550::issue_3550_debounced_save_page_bound, "issue_3550_offline: debounced save page bound"),
    (issue_3550_offline_sources, issue_3550::issue_3550_source_contracts, "issue_3550_offline: source contracts"),
];

fn main() -> std::process::ExitCode {
    let mut failed = 0usize;
    for (label, check) in all_checks() {
        match check() {
            Ok(()) => println!("ok - {label}"),
            Err(error) => {
                failed += 1;
                eprintln!("FAIL - {label}: {error}");
            }
        }
    }
    if failed == 0 {
        println!("ui-tests-batch-32: all checks passed");
        std::process::ExitCode::SUCCESS
    } else {
        eprintln!("ui-tests-batch-32: {failed} check(s) failed");
        std::process::ExitCode::from(1)
    }
}
