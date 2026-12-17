use super::support::{require_text, suite};

const FORMS_MODULES: &[&str] = &[
    "docs/modules/58_forms_state.js",
    "docs/modules/59_forms_templates.js",
    "docs/modules/60_forms_controls.js",
    "docs/modules/61_forms_merge.js",
    "docs/modules/62_forms_dialog_shell.js",
    "docs/modules/63_forms_dialog_templates.js",
    "docs/modules/64_forms_dialog_merge.js",
    "docs/modules/65_forms_dialog_security.js",
    "docs/modules/66_forms_protection.js",
    "docs/modules/67_forms_init.js",
];

#[test]
fn forms_modules_start_in_strict_mode() {
    for module in FORMS_MODULES {
        let source = suite(module);
        require_text(&source, "\"use strict\";", module);
    }
}
