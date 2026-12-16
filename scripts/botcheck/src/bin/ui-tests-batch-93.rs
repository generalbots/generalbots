//! Rust ports for pending BotUI regressions (batch 93).
//!
//! Mapped JavaScript tests:
//!   - botui/ui/suite/tests/webtest-docs-find/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-find/10_find.js
//!   - botui/ui/suite/tests/webtest-docs-find/20_replace_scopes.js
//!   - botui/ui/suite/tests/webtest-docs-forms.js
//!   - botui/ui/suite/tests/webtest-docs-forms/00_harness.js
//!   - botui/ui/suite/tests/webtest-docs-forms/10_forms.js
//!   - botui/ui/suite/tests/webtest-docs-forms/11_merge_protection.js
//!   - botui/ui/suite/tests/webtest-docs-forms/12_merge_dialog.js

#[cfg(test)]
#[path = "ui_tests_batch_93/support.rs"]
mod support;

#[cfg(test)]
#[path = "ui_tests_batch_93/find_model.rs"]
mod find_model;

#[cfg(test)]
#[path = "ui_tests_batch_93/scoped_model.rs"]
mod scoped_model;

#[cfg(test)]
#[path = "ui_tests_batch_93/scoped_parse.rs"]
mod scoped_parse;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_state.rs"]
mod forms_state;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_model.rs"]
mod forms_model;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_controls.rs"]
mod forms_controls;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_templates.rs"]
mod forms_templates;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_merge.rs"]
mod forms_merge;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_security.rs"]
mod forms_security;

#[cfg(test)]
#[path = "ui_tests_batch_93/forms_ui.rs"]
mod forms_ui;

#[cfg(test)]
#[path = "ui_tests_batch_93/merge_dialog_model.rs"]
mod merge_dialog_model;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_find_harness.rs"]
mod docs_find_harness;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_find.rs"]
mod docs_find;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_replace_scopes.rs"]
mod docs_replace_scopes;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_forms_entry.rs"]
mod docs_forms_entry;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_forms_harness.rs"]
mod docs_forms_harness;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_forms.rs"]
mod docs_forms;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_forms_controls.rs"]
mod docs_forms_controls;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_forms_static.rs"]
mod docs_forms_static;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_merge_protection.rs"]
mod docs_merge_protection;

#[cfg(test)]
#[path = "ui_tests_batch_93/docs_merge_dialog.rs"]
mod docs_merge_dialog;

fn main() {
    println!(
        "ui-tests-batch-93 is compiled as #[cfg(test)] tests; \
         run cargo test --bin ui-tests-batch-93"
    );
}
