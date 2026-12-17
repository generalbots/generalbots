//! Offline Rust port of BotUI test files:
//!   * botui/tests/issue_3626_linkifier.test.js
//!   * botui/tests/issue_3627_vibe_markdown.test.js
//!   * botui/tests/issue_3656_theme_state.test.js
//!   * botui/tests/issue_3666_pane_container.test.js
//!   * botui/tests/issue_3675_command_catalog_parity.test.js
//!   * botui/tests/issue_3675_toolbar_command_registry.test.js
//!   * botui/tests/issue_3730_drive_first_page.test.js
//!   * botui/tests/issue_3753_mobile_command_audit.test.js
//!
//! Uses std + regex + serde_json + toml. No node/python subprocess is spawned.

mod ui_tests_batch_08;

use std::process::ExitCode;
use ui_tests_batch_08::{
    command_catalog, drive_page, linkifier, mobile_audit, pane_container, theme_state,
    toolbar_registry, vibe_markdown, xrm_mobile_4448,
};

fn checks() -> Vec<(&'static str, fn() -> Result<(), String>)> {
    vec![
        ("issue_3626_linkifier", linkifier::check as fn() -> Result<(), String>),
        (
            "issue_3627_vibe_markdown",
            vibe_markdown::check as fn() -> Result<(), String>,
        ),
        (
            "issue_3656_theme_state",
            theme_state::check as fn() -> Result<(), String>,
        ),
        (
            "issue_3666_pane_container",
            pane_container::check as fn() -> Result<(), String>,
        ),
        (
            "issue_3675_command_catalog_parity",
            command_catalog::check as fn() -> Result<(), String>,
        ),
        (
            "issue_3675_toolbar_command_registry",
            toolbar_registry::check as fn() -> Result<(), String>,
        ),
        (
            "issue_3730_drive_first_page",
            drive_page::check as fn() -> Result<(), String>,
        ),
        (
            "issue_3753_mobile_command_audit",
            mobile_audit::check as fn() -> Result<(), String>,
        ),
        (
            "issue_4448_xrm_mobile",
            xrm_mobile_4448::check as fn() -> Result<(), String>,
        ),
    ]
}

fn main() -> ExitCode {
    let mut failed = 0usize;
    for (name, check) in checks() {
        match check() {
            Ok(()) => println!("ok {name}"),
            Err(error) => {
                failed += 1;
                eprintln!("FAIL {error}");
            }
        }
    }
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::ui_tests_batch_08::{
        command_catalog, drive_page, linkifier, mobile_audit, pane_container, theme_state,
        toolbar_registry, vibe_markdown, xrm_mobile_4448,
    };

    #[test]
    fn issue_3626_linkifier() -> Result<(), String> {
        linkifier::check()
    }

    #[test]
    fn issue_3627_vibe_markdown() -> Result<(), String> {
        vibe_markdown::check()
    }

    #[test]
    fn issue_3656_theme_state() -> Result<(), String> {
        theme_state::check()
    }

    #[test]
    fn issue_3666_pane_container() -> Result<(), String> {
        pane_container::check()
    }

    #[test]
    fn issue_3675_command_catalog_parity() -> Result<(), String> {
        command_catalog::check()
    }

    #[test]
    fn issue_3675_toolbar_command_registry() -> Result<(), String> {
        toolbar_registry::check()
    }

    #[test]
    fn issue_3730_drive_first_page() -> Result<(), String> {
        drive_page::check()
    }

    #[test]
    fn issue_3753_mobile_command_audit() -> Result<(), String> {
        mobile_audit::check()
    }

    #[test]
    fn issue_4448_xrm_mobile() -> Result<(), String> {
        xrm_mobile_4448::check()
    }
}
