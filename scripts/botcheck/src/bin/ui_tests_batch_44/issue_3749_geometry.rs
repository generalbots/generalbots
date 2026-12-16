use super::support::{matches, read, suite};

#[test]
fn offline_companion_and_shipped_mobile_hooks_remain_present() {
    let offline = read("botui/ui/suite/tests/issue_3749_project_mobile_offline.js");
    assert!(
        offline.contains("createDocument"),
        "offline companion drives the shipped module in the tiny DOM"
    );
    assert!(
        offline.contains("project-mobile.css"),
        "offline companion resolves the shipped mobile CSS"
    );
    assert!(
        offline.contains("44"),
        "offline companion still pins the 44px targets"
    );

    let css = suite("project/project-mobile.css");
    let js = suite("project/project-mobile.js");
    assert!(
        matches(&css, r"max-width:\s*768px"),
        "shipped CSS still owns the phone breakpoint"
    );
    assert!(
        matches(&css, r"min-height:\s*44px"),
        "shipped CSS still pins the 44px phone controls"
    );
    assert!(
        js.contains("project-sidebar-toggle"),
        "shipped project-mobile.js still wires the picker toggle"
    );
    assert!(
        js.contains("project-more-toggle"),
        "shipped project-mobile.js still wires the More menu"
    );
    // Live geometry is UAT-only (CDP); this offline contract checks the hooks.
}
