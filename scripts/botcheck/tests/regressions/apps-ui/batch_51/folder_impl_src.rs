//! Converted feature test module (was `ui-tests-batch-51` / `src/bin/ui_tests_batch_51/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

//! Rust port of pending botui UI suite tests (batch 51, pending.txt lines 401-408).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/issue_3801_docs_compare_picker_offline.js
//!   - botui/ui/suite/tests/issue_3802_sheet_advanced_actions_offline.js
//!   - botui/ui/suite/tests/issue_3803_sheet_advanced_inspector_offline.js
//!   - botui/ui/suite/tests/issue_3803_sheet_sidebar_inspector_offline.js
//!   - botui/ui/suite/tests/issue_3804_sheet_between_offline.js
//!   - botui/ui/suite/tests/issue_3805_mail_schedule_offline.js
//!   - botui/ui/suite/tests/issue_3806_slides_bulk_rail_structure_offline.js
//!   - botui/ui/suite/tests/issue_3806_slides_reorder_multi_offline.js
//!
//! The static guards read the shipped repository source with std::fs + regex.
//! The VM/DOM fixtures are reimplemented as small Rust state machines under
//! `ui_tests_batch_51/`; no Node, Python or browser process is spawned.
use std::process::ExitCode;
use crate::batch_51::folder_impl_src::{
    docs_compare, mail_schedule, sheet_actions, sheet_advanced_inspector, sheet_between,
    sheet_sidebar, slides_bulk_rail, slides_reorder,
};

fn checks() -> Vec<(&'static str, fn() -> Result<(), String>)> {
    vec![
        ("issue_3801_docs_compare_picker", docs_compare::check as fn() -> Result<(), String>),
        ("issue_3802_sheet_advanced_actions", sheet_actions::check),
        ("issue_3803_sheet_advanced_inspector", sheet_advanced_inspector::check),
        ("issue_3803_sheet_sidebar_inspector", sheet_sidebar::check),
        ("issue_3804_sheet_between", sheet_between::check),
        ("issue_3805_mail_schedule", mail_schedule::check),
        ("issue_3806_slides_bulk_rail_structure", slides_bulk_rail::check),
        ("issue_3806_slides_reorder_multi", slides_reorder::check),
    ]
}

#[cfg(test)]
mod tests {
    use super::folder_impl_src::{
        docs_compare, mail_schedule, sheet_actions, sheet_advanced_inspector, sheet_between,
        sheet_sidebar, slides_bulk_rail, slides_reorder,
    };

    #[test]
    fn issue_3801_docs_compare_picker() -> Result<(), String> {
        docs_compare::check()
    }

    #[test]
    fn issue_3802_sheet_advanced_actions() -> Result<(), String> {
        sheet_actions::check()
    }

    #[test]
    fn issue_3803_sheet_advanced_inspector() -> Result<(), String> {
        sheet_advanced_inspector::check()
    }

    #[test]
    fn issue_3803_sheet_sidebar_inspector() -> Result<(), String> {
        sheet_sidebar::check()
    }

    #[test]
    fn issue_3804_sheet_between() -> Result<(), String> {
        sheet_between::check()
    }

    #[test]
    fn issue_3805_mail_schedule() -> Result<(), String> {
        mail_schedule::check()
    }

    #[test]
    fn issue_3806_slides_bulk_rail_structure() -> Result<(), String> {
        slides_bulk_rail::check()
    }

    #[test]
    fn issue_3806_slides_reorder_multi() -> Result<(), String> {
        slides_reorder::check()
    }
}

#[cfg(test)]
#[path = "mod.rs"]
mod folder_impl_src;
