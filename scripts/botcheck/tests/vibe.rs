//! Vibe app builder regression suites: preview, VM lifecycle, publish/site, dependency install, verification.
//!
//! Layout: `tests/regressions/<area>/<behavior>.rs` modules; historical issue numbers
//! remain in each module doc comment.

#[path = "regressions/vibe/batch_123/folder_root.rs"]
mod batch_123;
#[path = "regressions/vibe/batch_124/folder_root.rs"]
mod batch_124;
#[path = "regressions/vibe/batch_127/folder_root.rs"]
mod batch_127;
#[path = "regressions/vibe/project_planning_publish_4291.rs"]
mod project_planning_publish_4291;
#[path = "regressions/vibe/vibe_app_run_tier.rs"]
mod vibe_app_run_tier;
#[path = "regressions/vibe/vibe_dependency_install.rs"]
mod vibe_dependency_install;
#[path = "regressions/vibe/vibe_history_totals.rs"]
mod vibe_history_totals;
#[path = "regressions/vibe/vibe_idle_lifecycle.rs"]
mod vibe_idle_lifecycle;
#[path = "regressions/vibe/vibe_import_checkout.rs"]
mod vibe_import_checkout;
#[path = "regressions/vibe/vibe_import_deploy.rs"]
mod vibe_import_deploy;
#[path = "regressions/vibe/vibe_mcp_4338.rs"]
mod vibe_mcp_4338;
#[path = "regressions/vibe/vibe_mcp_scope.rs"]
mod vibe_mcp_scope;
#[path = "regressions/vibe/vibe_mcp_surface.rs"]
mod vibe_mcp_surface;
#[path = "regressions/vibe/vibe_nested_entries.rs"]
mod vibe_nested_entries;
#[path = "regressions/vibe/vibe_preview_readiness.rs"]
mod vibe_preview_readiness;
#[path = "regressions/vibe/vibe_project_slug.rs"]
mod vibe_project_slug;
#[path = "regressions/vibe/vibe_publish_caps_4517.rs"]
mod vibe_publish_caps_4517;
#[path = "regressions/vibe/vibe_read_progress.rs"]
mod vibe_read_progress;
#[path = "regressions/vibe/vibe_restore_source_control.rs"]
mod vibe_restore_source_control;
#[path = "regressions/vibe/vibe_run_logger_reopen_4346.rs"]
mod vibe_run_logger_reopen_4346;
#[path = "regressions/vibe/vibe_run_revisions.rs"]
mod vibe_run_revisions;
#[path = "regressions/vibe/vibe_rust_apps.rs"]
mod vibe_rust_apps;
#[path = "regressions/vibe/vibe_site_caddy.rs"]
mod vibe_site_caddy;
#[path = "regressions/vibe/vibe_verification.rs"]
mod vibe_verification;
#[path = "regressions/vibe/vibe_vm_delete.rs"]
mod vibe_vm_delete;
#[path = "regressions/vibe/vibe_vm_delete_ui.rs"]
mod vibe_vm_delete_ui;
#[path = "regressions/vibe/vm_lifecycle.rs"]
mod vm_lifecycle;
#[path = "regressions/vibe/vm_preview.rs"]
mod vm_preview;

#[path = "regressions/vibe/vibe_pipeline/vibe_pipeline.rs"]
mod vibe_pipeline;

#[path = "regressions/vibe/vibe_chat_consent/vibe_chat_consent.rs"]
mod vibe_chat_consent;
