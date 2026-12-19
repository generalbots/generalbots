//! Rust port of scripts/tests/test_suite_html_guard.py.

use crate::suite_html_guard::{
    check_file, empty_then_text_detected, load_baseline, repo_root, scan_roots, sibling_ids, Scan,
};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

fn html_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack: Vec<PathBuf> = scan_roots();
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .and_then(|ext| ext.to_str())
                .map_or(false, |ext| ext.eq_ignore_ascii_case("html"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

#[test]
fn every_scanned_file_is_clean() {
    let mut findings = Vec::new();
    for path in html_files() {
        findings.extend(check_file(&path));
    }
    assert_eq!(findings, Vec::<String>::new());
}

#[test]
fn baseline_is_empty() {
    assert_eq!(load_baseline(), HashSet::new());
}

#[test]
fn truncated_admin_pages_close() {
    for name in [
        "accounts.html",
        "admin-dashboard.html",
        "contacts.html",
        "onboarding.html",
        "operations-dashboard.html",
        "organization-switcher.html",
    ] {
        let path = repo_root().join("botui/ui/suite/admin").join(name);
        assert_eq!(check_file(&path), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn hx_targets_resolve() {
    for relative in [
        "botui/ui/suite/admin/contacts.html",
        "botui/ui/suite/admin/groups.html",
        "botui/ui/suite/billing/billing.html",
        "botui/ui/suite/billing/partials/payment-form.html",
        "botui/ui/suite/calendar/calendar.html",
        "botui/ui/suite/dashboards/partials/00_header.html",
        "botui/ui/suite/partials/sessions.html",
    ] {
        let path = repo_root().join(relative);
        assert_eq!(check_file(&path), Vec::<String>::new(), "{relative}");
    }
}

#[test]
fn empty_structural_artifact_is_detected() {
    for text in ["<h1></h1>Title</h1>", "<label></label>Group Name"] {
        assert!(empty_then_text_detected(text), "{text}");
    }
    assert!(!empty_then_text_detected(
        "<span class=\"dot\"></span>Label"
    ));
}

#[test]
fn stray_and_discarded_closers_are_detected() {
    let mut stray = Scan::new();
    stray.feed("<th></th></th>");
    stray.finish();
    assert_eq!(stray.strays, vec![("th".to_string(), 1)]);

    let mut discarded = Scan::new();
    discarded.feed("<svg><g></svg>");
    discarded.finish();
    assert_eq!(
        discarded.discarded,
        vec![("svg".to_string(), 1, vec![("g".to_string(), 1)])]
    );
}

#[test]
fn partial_targets_the_parent_layout() {
    let path = repo_root().join("botui/ui/suite/billing/partials/payment-form.html");
    let ids = sibling_ids(&path);
    assert!(ids.contains("payments-table-body"));
}
