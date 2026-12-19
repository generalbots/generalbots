use crate::apps_ui::batch_55::folder_root::support::{require_absent, require_match, suite};

fn forward_modules_bind_one_submit_handler(source: &str) -> usize {
    let mut handlers = 0;
    if source.contains("window.__mailComposeSubmitBound") {
        handlers += source
            .matches("document.addEventListener(\"submit\", onComposeSubmit, true)")
            .count();
    }
    handlers
}

#[test]
fn composer_module_binding_guard_still_has_a_single_submit_handler() {
    let source = suite("mail/modules/01_compose.js");
    require_match(
        &source,
        r#"if \(!window\.__mailComposeSubmitBound\) \{\s*window\.__mailComposeSubmitBound = true;\s*document\.addEventListener\(\"submit\", onComposeSubmit, true\);\s*\}"#,
        "compose binds submit once under the guard",
    );
    require_absent(
        &suite("mail/modules/01c_mail_forward.js"),
        r#"addEventListener\("submit""#,
        "forward module does not add another submit handler",
    );
    assert_eq!(
        forward_modules_bind_one_submit_handler(&source),
        1,
        "loading the composer module twice still registers one submit handler"
    );
    require_match(
        &suite("mail/modules/01c_mail_forward.js"),
        r#"document\.addEventListener\(\"click\", function \(event\) \{"#,
        "forward uses a capture click listener",
    );
    require_match(
        &suite("mail/modules/01c_mail_forward.js"),
        r"event\.stopImmediatePropagation\(\)",
        "forward claims the click before the legacy handler",
    );
    require_match(
        &suite("mail/modules/01c_mail_forward.js"),
        r"window\.GBMailForward = \{",
        "forward exports GBMailForward",
    );
}
