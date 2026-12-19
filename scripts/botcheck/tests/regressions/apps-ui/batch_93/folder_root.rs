//! Converted feature test module (was `ui-tests-batch-93` / `src/bin/ui_tests_batch_93/`).
//! Historical issue numbers and source mappings stay in the module doc comments.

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
#[path = "support.rs"]
pub mod support;

#[cfg(test)]
#[path = "find_model.rs"]
pub mod find_model;

#[cfg(test)]
#[path = "scoped_model.rs"]
pub mod scoped_model;

#[cfg(test)]
#[path = "scoped_parse.rs"]
pub mod scoped_parse;

#[cfg(test)]
#[path = "forms_state.rs"]
pub mod forms_state;

#[cfg(test)]
#[path = "forms_model.rs"]
pub mod forms_model;

#[cfg(test)]
#[path = "forms_controls.rs"]
pub mod forms_controls;

#[cfg(test)]
#[path = "forms_templates.rs"]
pub mod forms_templates;

#[cfg(test)]
#[path = "forms_merge.rs"]
pub mod forms_merge;

#[cfg(test)]
#[path = "forms_security.rs"]
pub mod forms_security;

#[cfg(test)]
#[path = "forms_ui.rs"]
pub mod forms_ui;

#[cfg(test)]
#[path = "merge_dialog_model.rs"]
pub mod merge_dialog_model;

#[cfg(test)]
#[path = "docs_find.rs"]
pub mod docs_find;

#[cfg(test)]
#[path = "docs_replace_scopes.rs"]
pub mod docs_replace_scopes;

#[cfg(test)]
#[path = "docs_forms_harness.rs"]
pub mod docs_forms_harness;

#[cfg(test)]
#[path = "docs_forms.rs"]
pub mod docs_forms;

#[cfg(test)]
#[path = "docs_forms_controls.rs"]
pub mod docs_forms_controls;

#[cfg(test)]
#[path = "docs_forms_static.rs"]
pub mod docs_forms_static;

#[cfg(test)]
#[path = "docs_merge_protection.rs"]
pub mod docs_merge_protection;

#[cfg(test)]
#[path = "docs_merge_dialog.rs"]
pub mod docs_merge_dialog;

