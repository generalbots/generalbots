use super::support::{require_text, suite, suite_exists};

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

// GAP: webtest-docs-forms/11_merge_protection.js also asserts production
// comments in modules 58/59/60/61/65/66. Commit 154eb801e0 stripped first-party
// JS comments, so those comment strings no longer exist in the shipped files.

#[test]
fn shipped_forms_modules_expose_no_network_or_eval_surface() {
    for module in FORMS_MODULES {
        let source = suite(module);
        for token in ["fetch(", "XMLHttpRequest", "WebSocket", "eval(", "new Function("] {
            assert!(
                !source.contains(token),
                "{module} must not contain {token}"
            );
        }
    }
}

#[test]
fn i18n_and_live_status_regions_follow_shipped_pattern() {
    let shell = suite("docs/modules/62_forms_dialog_shell.js");
    require_text(
        &shell,
        "setAttribute(\"data-i18n\", key)",
        "dialog text uses data-i18n",
    );
    require_text(
        &shell,
        "node.textContent = NS.tr(key, fallback)",
        "dialog text uses NS.tr",
    );
    for module in [
        "docs/modules/58_forms_state.js",
        "docs/modules/62_forms_dialog_shell.js",
        "docs/modules/66_forms_protection.js",
    ] {
        let source = suite(module);
        require_text(
            &source,
            "setAttribute(\"role\", \"status\")",
            "status role",
        );
        require_text(
            &source,
            "setAttribute(\"aria-live\", \"polite\")",
            "polite live region",
        );
    }
    let init = suite("docs/modules/67_forms_init.js");
    for action in ["templates", "controls", "merge", "sign", "protect"] {
        require_text(
            &init,
            &format!("=== \"{action}\""),
            "init wires action",
        );
    }
}

#[test]
fn all_ten_shipped_modules_exist_and_stay_under_450_lines() {
    for module in FORMS_MODULES {
        assert!(suite_exists(module), "{module} must exist");
        let lines = suite(module).split('\n').count();
        assert!(lines < 450, "{module} is {lines} lines (limit 450)");
    }
}
