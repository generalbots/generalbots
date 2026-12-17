//! #4450 — offline mobile-readiness contract for the 42 non-Office suite apps.
//!
//! Verifies that the server registry still exposes the 42 in-scope app routes,
//! that every route and mobile-contract section exists, that the compact pane
//! rules stay present, and that the shared labels used by the new Workspace
//! drawer exist in all ten locale catalogs. No server, browser, Node or Python
//! execution is required.

#[path = "check_mobile_apps/support.rs"]
mod support;
#[path = "check_mobile_apps/scope.rs"]
mod scope;
#[path = "check_mobile_apps/pane.rs"]
mod pane;

use std::process::ExitCode;

fn check() -> Vec<String> {
    let root = support::repo_root();
    let mut problems = Vec::new();
    scope::check_registry(&root, &mut problems);
    pane::check_pane_regressions(&root, &mut problems);
    scope::check_locales(&root, &mut problems);
    problems
}

fn main() -> ExitCode {
    let problems = check();
    if problems.is_empty() {
        println!("mobile-apps-4450: ok (42 non-Office apps, pane regressions, 10 locales)");
        ExitCode::SUCCESS
    } else {
        for problem in problems {
            println!("mobile-apps-4450 FAIL: {problem}");
        }
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_scope_and_pane_contracts_hold_in_checkout() {
        let problems = check();
        assert!(problems.is_empty(), "mobile app contract failures: {problems:?}");
    }

    #[test]
    fn field_parser_reads_quoted_spec_fields() {
        let block = r#"id: "events", category: "system", url: "/suite/events/events.html","#;
        assert_eq!(crate::support::field(block, "id").as_deref(), Some("events"));
        assert_eq!(crate::support::field(block, "category").as_deref(), Some("system"));
        assert_eq!(
            crate::support::field(block, "url").as_deref(),
            Some("/suite/events/events.html")
        );
        assert_eq!(crate::scope::EXPECTED_NON_OFFICE.len(), 42);
    }
}
