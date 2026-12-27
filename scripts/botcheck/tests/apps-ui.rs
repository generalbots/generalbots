//! Apps/UI regression suites: chat, canvas, editor, docs, mail, calendar, settings, QA, accessibility, desktop/mobile contracts.
//!
//! Layout: `tests/regressions/<area>/<behavior>.rs` modules; historical issue numbers
//! remain in each module doc comment.

#[path = "regressions/apps-ui/about_qa.rs"]
mod about_qa;
#[path = "regressions/apps-ui/acceleration.rs"]
mod acceleration;
#[path = "regressions/apps-ui/batch_01/folder_root.rs"]
mod batch_01;
#[path = "regressions/apps-ui/batch_02/folder_impl_src.rs"]
mod batch_02;
#[path = "regressions/apps-ui/batch_03/folder_root.rs"]
mod batch_03;
#[path = "regressions/apps-ui/batch_04/folder_impl_src.rs"]
mod batch_04;
#[path = "regressions/apps-ui/batch_05/folder_root.rs"]
mod batch_05;
#[path = "regressions/apps-ui/batch_07/folder_root.rs"]
mod batch_07;
#[path = "regressions/apps-ui/batch_08/folder_impl_src.rs"]
mod batch_08;
#[path = "regressions/apps-ui/batch_09/folder_impl_src.rs"]
mod batch_09;
#[path = "regressions/apps-ui/batch_10/batch_common.rs"]
mod batch_10;
#[path = "regressions/apps-ui/batch_101/folder_root.rs"]
mod batch_101;
#[path = "regressions/apps-ui/batch_11/folder_impl_src.rs"]
mod batch_11;
#[path = "regressions/apps-ui/batch_110/folder_root.rs"]
mod batch_110;
#[path = "regressions/apps-ui/batch_115/folder_root.rs"]
mod batch_115;
#[path = "regressions/apps-ui/batch_116/folder_root.rs"]
mod batch_116;
#[path = "regressions/apps-ui/batch_117/folder_root.rs"]
mod batch_117;
#[path = "regressions/apps-ui/batch_118/folder_root.rs"]
mod batch_118;
#[path = "regressions/apps-ui/batch_119/folder_root.rs"]
mod batch_119;
#[path = "regressions/apps-ui/batch_12/folder_root.rs"]
mod batch_12;
#[path = "regressions/apps-ui/batch_120/folder_root.rs"]
mod batch_120;
#[path = "regressions/apps-ui/batch_121/folder_root.rs"]
mod batch_121;
#[path = "regressions/apps-ui/batch_126/folder_root.rs"]
mod batch_126;
#[path = "regressions/apps-ui/batch_128/folder_root.rs"]
mod batch_128;
#[path = "regressions/apps-ui/batch_129/folder_root.rs"]
mod batch_129;
#[path = "regressions/apps-ui/batch_130/folder_root.rs"]
mod batch_130;
#[path = "regressions/apps-ui/batch_131/folder_root.rs"]
mod batch_131;
#[path = "regressions/apps-ui/batch_132/folder_root.rs"]
mod batch_132;
#[path = "regressions/apps-ui/batch_133/folder_root.rs"]
mod batch_133;
#[path = "regressions/apps-ui/batch_134/folder_root.rs"]
mod batch_134;
#[path = "regressions/apps-ui/batch_135/folder_root.rs"]
mod batch_135;
#[path = "regressions/apps-ui/batch_136/folder_root.rs"]
mod batch_136;
#[path = "regressions/apps-ui/batch_137/folder_root.rs"]
mod batch_137;
#[path = "regressions/apps-ui/batch_138/folder_root.rs"]
mod batch_138;
#[path = "regressions/apps-ui/batch_139/folder_root.rs"]
mod batch_139;
#[path = "regressions/apps-ui/batch_14/folder_impl_src.rs"]
mod batch_14;
#[path = "regressions/apps-ui/batch_140/folder_root.rs"]
mod batch_140;
#[path = "regressions/apps-ui/batch_142/folder_root.rs"]
mod batch_142;
#[path = "regressions/apps-ui/batch_15/folder_root.rs"]
mod batch_15;
#[path = "regressions/apps-ui/batch_18/folder_impl_src.rs"]
mod batch_18;
#[path = "regressions/apps-ui/batch_19/folder_impl_src.rs"]
mod batch_19;
#[path = "regressions/apps-ui/batch_20/folder_impl_src.rs"]
mod batch_20;
#[path = "regressions/apps-ui/batch_21/batch_common.rs"]
mod batch_21;
#[path = "regressions/apps-ui/batch_23/folder_impl_src.rs"]
mod batch_23;
#[path = "regressions/apps-ui/batch_24/folder_root.rs"]
mod batch_24;
#[path = "regressions/apps-ui/batch_26/folder_impl_src.rs"]
mod batch_26;
#[path = "regressions/apps-ui/batch_27/folder_impl_src.rs"]
mod batch_27;
#[path = "regressions/apps-ui/batch_28/folder_impl_src.rs"]
mod batch_28;
#[path = "regressions/apps-ui/batch_31/folder_root.rs"]
mod batch_31;
#[path = "regressions/apps-ui/batch_33/batch_common.rs"]
mod batch_33;
#[path = "regressions/apps-ui/batch_34/folder_root.rs"]
mod batch_34;
#[path = "regressions/apps-ui/batch_35/folder_root.rs"]
mod batch_35;
#[path = "regressions/apps-ui/batch_36/folder_root.rs"]
mod batch_36;
#[path = "regressions/apps-ui/batch_38/folder_root.rs"]
mod batch_38;
#[path = "regressions/apps-ui/batch_39/folder_root.rs"]
mod batch_39;
#[path = "regressions/apps-ui/batch_40/folder_root.rs"]
mod batch_40;
#[path = "regressions/apps-ui/batch_42/folder_root.rs"]
mod batch_42;
#[path = "regressions/apps-ui/batch_44/folder_root.rs"]
mod batch_44;
#[path = "regressions/apps-ui/batch_45/folder_root.rs"]
mod batch_45;
#[path = "regressions/apps-ui/batch_46/folder_root.rs"]
mod batch_46;
#[path = "regressions/apps-ui/batch_47/folder_impl_src.rs"]
mod batch_47;
#[path = "regressions/apps-ui/batch_48/folder_root.rs"]
mod batch_48;
#[path = "regressions/apps-ui/batch_49/folder_impl_src.rs"]
mod batch_49;
#[path = "regressions/apps-ui/batch_51/folder_impl_src.rs"]
mod batch_51;
#[path = "regressions/apps-ui/batch_52/folder_root.rs"]
mod batch_52;
#[path = "regressions/apps-ui/batch_53/folder_root.rs"]
mod batch_53;
#[path = "regressions/apps-ui/batch_54/folder_root.rs"]
mod batch_54;
#[path = "regressions/apps-ui/batch_55/folder_root.rs"]
mod batch_55;
#[path = "regressions/apps-ui/batch_56/folder_root.rs"]
mod batch_56;
#[path = "regressions/apps-ui/batch_57/folder_root.rs"]
mod batch_57;
#[path = "regressions/apps-ui/batch_58/folder_root.rs"]
mod batch_58;
#[path = "regressions/apps-ui/batch_59/folder_root.rs"]
mod batch_59;
#[path = "regressions/apps-ui/batch_60/folder_root.rs"]
mod batch_60;
#[path = "regressions/apps-ui/batch_61/folder_root.rs"]
mod batch_61;
#[path = "regressions/apps-ui/batch_63/folder_root.rs"]
mod batch_63;
#[path = "regressions/apps-ui/batch_64/folder_root.rs"]
mod batch_64;
#[path = "regressions/apps-ui/batch_65/folder_root.rs"]
mod batch_65;
#[path = "regressions/apps-ui/batch_66/folder_root.rs"]
mod batch_66;
#[path = "regressions/apps-ui/batch_68/folder_root.rs"]
mod batch_68;
#[path = "regressions/apps-ui/batch_71/folder_root.rs"]
mod batch_71;
#[path = "regressions/apps-ui/batch_78/folder_root.rs"]
mod batch_78;
#[path = "regressions/apps-ui/batch_79/folder_root.rs"]
mod batch_79;
#[path = "regressions/apps-ui/batch_80/batch_common.rs"]
mod batch_80;
#[path = "regressions/apps-ui/batch_81/folder_root.rs"]
mod batch_81;
#[path = "regressions/apps-ui/batch_83/folder_root.rs"]
mod batch_83;
#[path = "regressions/apps-ui/batch_85/folder_root.rs"]
mod batch_85;
#[path = "regressions/apps-ui/batch_89/folder_root.rs"]
mod batch_89;
#[path = "regressions/apps-ui/batch_90/folder_root.rs"]
mod batch_90;
#[path = "regressions/apps-ui/batch_91/folder_root.rs"]
mod batch_91;
#[path = "regressions/apps-ui/batch_92/folder_root.rs"]
mod batch_92;
#[path = "regressions/apps-ui/batch_93/folder_root.rs"]
mod batch_93;
#[path = "regressions/apps-ui/batch_94/folder_root.rs"]
mod batch_94;
#[path = "regressions/apps-ui/batch_95/folder_root.rs"]
mod batch_95;
#[path = "regressions/apps-ui/batch_96/folder_root.rs"]
mod batch_96;
#[path = "regressions/apps-ui/batch_97/folder_root.rs"]
mod batch_97;
#[path = "regressions/apps-ui/batch_98/folder_root.rs"]
mod batch_98;
#[path = "regressions/apps-ui/batch_99/folder_root.rs"]
mod batch_99;
#[path = "regressions/apps-ui/browser_navigation.rs"]
mod browser_navigation;
#[path = "regressions/apps-ui/calculator_history_mobile.rs"]
mod calculator_history_mobile;
#[path = "regressions/apps-ui/calculator_entry.rs"]
mod calculator_entry;
#[path = "regressions/apps-ui/vault_selection.rs"]
mod vault_selection;
#[path = "regressions/apps-ui/memory_dialogs.rs"]
mod memory_dialogs;
#[path = "regressions/apps-ui/database_grid_navigation.rs"]
mod database_grid_navigation;
#[path = "regressions/apps-ui/approvals_window_actions.rs"]
mod approvals_window_actions;
#[path = "regressions/apps-ui/minutes_inline_submit.rs"]
mod minutes_inline_submit;
#[path = "regressions/apps-ui/notes_delete.rs"]
mod notes_delete;
#[path = "regressions/apps-ui/mail_list_selection.rs"]
mod mail_list_selection;
#[path = "regressions/apps-ui/sheet_schedule_form.rs"]
mod sheet_schedule_form;
#[path = "regressions/apps-ui/calendar_navigation.rs"]
mod calendar_navigation;
#[path = "regressions/apps-ui/canvas_4482.rs"]
mod canvas_4482;
#[path = "regressions/apps-ui/canvas_4484_fit_to_screen.rs"]
mod canvas_4484_fit_to_screen;
#[path = "regressions/apps-ui/canvas_4496.rs"]
mod canvas_4496;
#[path = "regressions/apps-ui/canvas_arrow_direction.rs"]
mod canvas_arrow_direction;
#[path = "regressions/apps-ui/canvas_clear.rs"]
mod canvas_clear;
#[path = "regressions/apps-ui/canvas_delete.rs"]
mod canvas_delete;
#[path = "regressions/apps-ui/chat_delivery.rs"]
mod chat_delivery;
#[path = "regressions/apps-ui/chat_send_return.rs"]
mod chat_send_return;
#[path = "regressions/apps-ui/chat_suggestions.rs"]
mod chat_suggestions;
#[path = "regressions/apps-ui/command_schemas.rs"]
mod command_schemas;
#[path = "regressions/apps-ui/commercial_scope.rs"]
mod commercial_scope;
#[path = "regressions/apps-ui/database_row_update.rs"]
mod database_row_update;
#[path = "regressions/apps-ui/designer_undo.rs"]
mod designer_undo;
#[path = "regressions/apps-ui/desktop_edition.rs"]
mod desktop_edition;
#[path = "regressions/apps-ui/docs_4285_4479.rs"]
mod docs_4285_4479;
#[path = "regressions/apps-ui/docs_clear_formatting.rs"]
mod docs_clear_formatting;
#[path = "regressions/apps-ui/drive_mail_mobile_4328_4330.rs"]
mod drive_mail_mobile_4328_4330;
#[path = "regressions/apps-ui/editor_magic_4452.rs"]
mod editor_magic_4452;
#[path = "regressions/apps-ui/editor_reopen.rs"]
mod editor_reopen;
#[path = "regressions/apps-ui/editor_save.rs"]
mod editor_save;
#[path = "regressions/apps-ui/editor_save_4507.rs"]
mod editor_save_4507;
#[path = "regressions/apps-ui/event_replay_refresh.rs"]
mod event_replay_refresh;
#[path = "regressions/apps-ui/release_evidence_4166.rs"]
mod release_evidence_4166;
#[path = "regressions/apps-ui/keyboard_focus.rs"]
mod keyboard_focus;
#[path = "regressions/apps-ui/mail_compose_4283_4284.rs"]
mod mail_compose_4283_4284;
#[path = "regressions/apps-ui/mail_format_toggle_4283.rs"]
mod mail_format_toggle_4283;
#[path = "regressions/apps-ui/mail_narrow_desktop.rs"]
mod mail_narrow_desktop;
#[path = "regressions/apps-ui/mail_refresh_4500.rs"]
mod mail_refresh_4500;
#[path = "regressions/apps-ui/mail_shortcuts_4499.rs"]
mod mail_shortcuts_4499;
#[path = "regressions/apps-ui/mail_signature_4284.rs"]
mod mail_signature_4284;
#[path = "regressions/apps-ui/mail_toolbar_a11y_4501.rs"]
mod mail_toolbar_a11y_4501;
#[path = "regressions/apps-ui/meet_4495.rs"]
mod meet_4495;
#[path = "regressions/apps-ui/minutes_4498_locale_workflow.rs"]
mod minutes_4498_locale_workflow;
#[path = "regressions/apps-ui/o365_calendar_create_unavailable_4492.rs"]
mod o365_calendar_create_unavailable_4492;
#[path = "regressions/apps-ui/o365_settings.rs"]
mod o365_settings;
#[path = "regressions/apps-ui/offline_scripts.rs"]
mod offline_scripts;
#[path = "regressions/apps-ui/paper_4489_slash_commands.rs"]
mod paper_4489_slash_commands;
#[path = "regressions/apps-ui/paper_text_color.rs"]
mod paper_text_color;
#[path = "regressions/apps-ui/plan_identity.rs"]
mod plan_identity;
#[path = "regressions/apps-ui/publish_root.rs"]
mod publish_root;
#[path = "regressions/apps-ui/qa_apps.rs"]
mod qa_apps;
#[path = "regressions/apps-ui/qa_apps_4367_4371.rs"]
mod qa_apps_4367_4371;
#[path = "regressions/apps-ui/qa_preview_4378.rs"]
mod qa_preview_4378;
#[path = "regressions/apps-ui/qa_ui_4352_4356.rs"]
mod qa_ui_4352_4356;
#[path = "regressions/apps-ui/issue_4450_admin_migration.rs"]
mod issue_4450_admin_migration;
#[path = "regressions/apps-ui/regressions.rs"]
mod regressions;
#[path = "regressions/apps-ui/security_pages.rs"]
mod security_pages;
#[path = "regressions/apps-ui/settings_language_4376.rs"]
mod settings_language_4376;
#[path = "regressions/apps-ui/signup_verification.rs"]
mod signup_verification;
#[path = "regressions/apps-ui/timer_alternative_duration.rs"]
mod timer_alternative_duration;
#[path = "regressions/apps-ui/timer_duration.rs"]
mod timer_duration;
#[path = "regressions/apps-ui/tool_handler_failure.rs"]
mod tool_handler_failure;
#[path = "regressions/apps-ui/translation_next_unreviewed.rs"]
mod translation_next_unreviewed;
#[path = "regressions/apps-ui/verification_budget.rs"]
mod verification_budget;
#[path = "regressions/apps-ui/virtual_desktop.rs"]
mod virtual_desktop;
#[path = "regressions/apps-ui/wave1_truthfulness.rs"]
mod wave1_truthfulness;
#[path = "regressions/apps-ui/workspace_page_delete_atomic.rs"]
mod workspace_page_delete_atomic;

#[path = "regressions/apps-ui/lists_detail/lists_detail.rs"]
mod lists_detail;
