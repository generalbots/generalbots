use crate::collaboration::{
    handle_get_collaborators, handle_get_mentions, handle_get_presence, handle_get_selections,
    handle_get_typing, handle_sheet_websocket,
};
use crate::handlers::advanced::{
    handle_add_external_link, handle_list_external_links, handle_lock_cells, handle_protect_sheet,
    handle_refresh_external_link, handle_remove_external_link, handle_unprotect_sheet,
};
use crate::handlers::advanced_ranges::{
    handle_array_formula, handle_create_named_range, handle_delete_array_formula,
    handle_delete_named_range, handle_list_named_ranges, handle_update_named_range,
};
use crate::handlers::ai::{handle_batch_evaluate_ai, handle_evaluate_ai_prompt, handle_sheet_ai};
use crate::handlers::cash_flow::handle_create_cash_flow;
use crate::handlers::cell_ops::{handle_evaluate_formula, handle_format_cells, handle_update_cell};
use crate::handlers::cells_batch::handle_update_cells_batch;
use crate::handlers::cell_structure::{
    handle_freeze_panes, handle_get_range, handle_merge_cells, handle_unmerge_cells,
    handle_worksheet_meta,
};
use crate::handlers::comments::{
    handle_add_comment, handle_delete_comment, handle_list_comments, handle_reply_comment,
    handle_resolve_comment,
};
use crate::handlers::credentials::handle_resolve_credential;
use crate::handlers::create::handle_set_cells;
use crate::handlers::create_sheet::handle_create_sheet;
use crate::handlers::crud::{
    handle_delete_sheet, handle_get_sheet_by_id, handle_list_sheets, handle_load_from_drive,
    handle_new_sheet, handle_save_sheet, handle_search_sheets,
    handle_share_sheet, handle_sheet_ops, handle_sheet_version,
};
use crate::handlers::data_ops::{
    handle_clear_filter, handle_conditional_format, handle_create_chart, handle_delete_chart,
    handle_filter_data, handle_move_chart, handle_sort_range, handle_update_chart,
};
use crate::handlers::export_import::{
    handle_export_sheet, handle_import_sheet, handle_print_preview,
};
use crate::handlers::find_replace::handle_find_replace;
use crate::handlers::grid_ops::{
    handle_paste, handle_table_create, handle_table_delete, handle_table_list,
};
use crate::handlers::named_ranges_csv::{
    handle_export_named_ranges_csv, handle_import_named_ranges_csv,
};
use crate::handlers::pivot::handle_pivot;
use crate::handlers::policy::{handle_append_audit, handle_get_policy, handle_update_policy};
use crate::handlers::policy_snapshot::{handle_create_snapshot, handle_verify_snapshot};
use crate::handlers::print_report::handle_print_report;
use crate::handlers::report_schedules::{
    handle_delete_report_schedule, handle_download_report_run, handle_list_report_runs,
    handle_list_report_schedules, handle_load_sheet_with_schedules, handle_run_report_schedule,
    handle_save_report_schedule, handle_tick_report_schedules,
};
use crate::handlers::resize::handle_resize;
use crate::handlers::save_copy::handle_save_copy;
use crate::handlers::save_status::handle_save_status;
use crate::handlers::scenarios::{
    handle_delete_scenario, handle_list_scenarios, handle_save_scenario,
};
use crate::handlers::validation::{handle_add_note, handle_data_validation, handle_validate_cell};
use crate::handlers::window::handle_sheet_window;
use crate::handlers::worksheets::{
    add_worksheet, delete_worksheet, rename_worksheet, switch_worksheet,
};
use axum::{
    routing::{delete, get, post},
    Router,
};
use botsecurity_core::upload_policy;
use botsheet_core::state::SheetState;
use std::sync::Arc;

pub fn configure_sheet_routes() -> Router<Arc<SheetState>> {
    Router::new()
        .merge(crate::ui_fragments::configure())
        .route("/api/sheet/list", get(handle_list_sheets))
        .route("/api/sheet/search", get(handle_search_sheets))
        .route("/api/sheet/load", get(handle_load_sheet_with_schedules))
        // #4774 — deterministic Q3 Sales fixture in the caller's Drive sheets.
        .route(
            "/api/sheet/fixture",
            post(crate::handlers::fixture::handle_sheet_fixture),
        )
        .route("/api/sheet/find-replace", post(handle_find_replace))
        .route("/api/sheet/print-preview", post(handle_print_preview))
        // #3200 — the print-and-report workspace downloads a real PDF: one
        // print area, page setup and repeated titles, rendered by the server.
        .route("/api/sheet/print-report", post(handle_print_report))
        // #4841 — server-persisted scheduled workbook PDF reports.
        .route(
            "/api/sheet/report-schedules",
            get(handle_list_report_schedules)
                .post(handle_save_report_schedule)
                .delete(handle_delete_report_schedule),
        )
        .route(
            "/api/sheet/report-schedules/tick",
            post(handle_tick_report_schedules),
        )
        .route(
            "/api/sheet/report-schedules/run",
            post(handle_run_report_schedule),
        )
        .route(
            "/api/sheet/report-schedules/deliveries",
            get(handle_list_report_runs),
        )
        .route(
            "/api/sheet/report-schedules/runs/:run_id/pdf",
            get(handle_download_report_run),
        )
        .route(
            "/api/sheet/schedules",
            get(handle_list_report_schedules)
                .post(handle_save_report_schedule)
                .delete(handle_delete_report_schedule),
        )
        .route(
            "/api/sheet/schedules/tick",
            post(handle_tick_report_schedules),
        )
        .route("/api/sheet/schedules/run", post(handle_run_report_schedule))
        .route("/api/sheet/load-from-drive", post(handle_load_from_drive))
        // #3272 — after a save whose file write failed or is retrying, the
        // editor asks this endpoint for the typed write-back state.
        .route("/api/sheet/save-status", get(handle_save_status))
        // #4690 — read-only source refusal: write the verified candidate to
        // the exact sibling destination named by `source_update.copy_action`.
        .route("/api/sheet/save-copy", post(handle_save_copy))
        .route(
            "/api/sheet/save",
            post(handle_save_sheet).layer(botsecurity_core::upload_policy::body_limit(
                botsecurity_core::upload_policy::UploadClass::SpreadsheetImport,
            )),
        )
        .route("/api/sheet/delete", post(handle_delete_sheet))
        .route("/api/sheet/cell", post(handle_update_cell))
        .route("/api/sheet/cells/batch", post(handle_update_cells_batch))
        .route("/api/sheet/format", post(handle_format_cells))
        .route("/api/sheet/formula", post(handle_evaluate_formula))
        .route("/api/sheet/range", post(handle_get_range))
        .route("/api/sheet/worksheet-meta", post(handle_worksheet_meta))
        .route("/api/sheet/worksheets/add", post(add_worksheet))
        .route("/api/sheet/worksheets/switch", post(switch_worksheet))
        .route("/api/sheet/worksheets/delete", post(delete_worksheet))
        .route("/api/sheet/worksheets/rename", post(rename_worksheet))
        .route("/api/sheet/pivot", post(handle_pivot))
        .route("/api/sheet/export", post(handle_export_sheet))
        .route("/api/sheet/share", post(handle_share_sheet))
        .route(
            "/api/sheet/new",
            get(handle_new_sheet).post(handle_create_sheet),
        )
        .route("/api/sheet/cash-flow", post(handle_create_cash_flow))
        .route("/api/sheet/cells", post(handle_set_cells))
        .route("/api/sheet/cells/set", post(handle_set_cells))
        .route("/api/sheet/merge", post(handle_merge_cells))
        .route("/api/sheet/unmerge", post(handle_unmerge_cells))
        .route("/api/sheet/freeze", post(handle_freeze_panes))
        .route("/api/sheet/sort", post(handle_sort_range))
        .route("/api/sheet/filter", post(handle_filter_data))
        .route("/api/sheet/filter/clear", post(handle_clear_filter))
        .route("/api/sheet/chart", post(handle_create_chart))
        .route("/api/sheet/chart/update", post(handle_update_chart))
        .route("/api/sheet/chart/delete", post(handle_delete_chart))
        .route("/api/sheet/chart/position", post(handle_move_chart))
        .route(
            "/api/sheet/conditional-format",
            post(handle_conditional_format),
        )
        .route("/api/sheet/data-validation", post(handle_data_validation))
        .route("/api/sheet/validate-cell", post(handle_validate_cell))
        .route("/api/sheet/note", post(handle_add_note))
        .route(
            "/api/sheet/import",
            post(handle_import_sheet).layer(upload_policy::body_limit(
                upload_policy::UploadClass::SpreadsheetImport,
            )),
        )
        .route("/api/sheet/ai", post(handle_sheet_ai))
        .route(
            "/api/sheet/ai/evaluate-prompt",
            post(handle_evaluate_ai_prompt),
        )
        .route(
            "/api/sheet/ai/batch-evaluate",
            post(handle_batch_evaluate_ai),
        )
        .route("/api/sheet/:id", get(handle_get_sheet_by_id))
        .route("/api/sheet/:id/window", get(handle_sheet_window))
        .route("/api/sheet/:id/ops", get(handle_sheet_ops))
        .route("/api/sheet/:id/version", get(handle_sheet_version))
        .route(
            "/api/sheet/:id/collaborators",
            get(handle_get_collaborators),
        )
        .route("/api/sheet/comment", post(handle_add_comment))
        .route("/api/sheet/comment/reply", post(handle_reply_comment))
        .route("/api/sheet/comment/resolve", post(handle_resolve_comment))
        .route("/api/sheet/comment/delete", post(handle_delete_comment))
        .route("/api/sheet/comments", post(handle_list_comments))
        .route("/api/sheet/protect", post(handle_protect_sheet))
        .route("/api/sheet/unprotect", post(handle_unprotect_sheet))
        // #3197 — the enterprise policy the sheet UI previews is stored in the
        // workbook JSON and enforced by the handlers, not by the browser.
        .route(
            "/api/sheet/policy",
            get(handle_get_policy).post(handle_update_policy),
        )
        .route("/api/sheet/scenarios", get(handle_list_scenarios))
        .route("/api/sheet/scenarios/save", post(handle_save_scenario))
        .route(
            "/api/sheet/scenarios/delete",
            post(handle_delete_scenario),
        )
        .route("/api/sheet/policy/audit", post(handle_append_audit))
        // #3198 — snapshots are signed and verified by the server; `vault://`
        // references are resolved server-side and only a redacted summary
        // crosses the wire.
        .route(
            "/api/sheet/policy/snapshot",
            post(handle_create_snapshot),
        )
        .route(
            "/api/sheet/policy/snapshot/verify",
            post(handle_verify_snapshot),
        )
        .route(
            "/api/sheet/credential/resolve",
            post(handle_resolve_credential),
        )
        .route("/api/sheet/lock-cells", post(handle_lock_cells))
        .route("/api/sheet/external-link", post(handle_add_external_link))
        .route(
            "/api/sheet/external-link/refresh",
            post(handle_refresh_external_link),
        )
        .route(
            "/api/sheet/external-link/remove",
            post(handle_remove_external_link),
        )
        .route("/api/sheet/external-links", get(handle_list_external_links))
        .route("/api/sheet/array-formula", post(handle_array_formula))
        .route(
            "/api/sheet/array-formula/delete",
            post(handle_delete_array_formula),
        )
        .route("/api/sheet/resize", post(handle_resize))
        .route("/api/sheet/paste", post(handle_paste))
        .route("/api/sheet/tables", post(handle_table_list))
        .route("/api/sheet/table", post(handle_table_create))
        .route("/api/sheet/table/delete", post(handle_table_delete))
        .route("/api/sheet/named-range", post(handle_create_named_range))
        .route(
            "/api/sheet/named-range/update",
            post(handle_update_named_range),
        )
        .route(
            "/api/sheet/named-range/delete",
            post(handle_delete_named_range),
        )
        .route("/api/sheet/named-ranges", get(handle_list_named_ranges))
        .route(
            "/api/sheet/named-ranges/export",
            get(handle_export_named_ranges_csv),
        )
        .route(
            "/api/sheet/named-ranges/import",
            post(handle_import_named_ranges_csv),
        )
        .route("/api/sheet/:sheet_id/presence", get(handle_get_presence))
        .route("/api/sheet/:sheet_id/typing", get(handle_get_typing))
        .route(
            "/api/sheet/:sheet_id/selections",
            get(handle_get_selections),
        )
        .route("/api/sheet/mentions/:user_id", get(handle_get_mentions))
        .route("/ws/sheet/:sheet_id", get(handle_sheet_websocket))
}
