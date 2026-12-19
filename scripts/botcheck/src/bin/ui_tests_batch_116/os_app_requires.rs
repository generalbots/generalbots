//! Port of botui/ui/suite/tests/webtest-os-app-requires.js.

use super::support::{group, read, require_match, require_text};
use regex::Regex;
use std::fs;

#[test]
fn app_definition_declares_optional_requirement_field() {
    let registry = read("botserver/src/apps/registry/mod.rs");
    require_match(
        &registry,
        r"pub requires:\s*Option<AppRequirement>",
        "AppDefinition has requires field",
    );
}

#[test]
fn requirements_declare_mail_and_meet_components() {
    let requires = read("botserver/src/apps/registry/requires.rs");
    require_match(&requires, r#""mail""#, "mail requirement declared");
    require_match(&requires, r#""meet""#, "meet requirement declared");
    require_match(
        &requires,
        r"\(Some\(requirement\),\s*Some\(components\)\)",
        "is_available has a provisioned branch",
    );
    require_match(&requires, r#"format!\(\s*"Needs"#, "unavailable_reason names the component");
}

#[test]
fn launchers_render_unavailable_reason() {
    let shell = read("botui/ui/suite/js/sidebar-apps.js");
    let start = read("botui/ui/suite/js/window-manager/05_start_menu.js");
    require_text(&shell, "unavailable_reason", "sidebar renders unavailable reason");
    require_text(
        &start,
        "unavailable_reason",
        "start menu renders unavailable reason",
    );
}

#[test]
fn desktop_product_apps_have_registry_entries() {
    let product = read("botserver/.product.desktop-local");
    let line_rx = match Regex::new(r"(?m)^apps=([^\n]*)") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad apps regex: {error}");
            return;
        }
    };
    let apps_line = match line_rx.captures(&product) {
        Some(caps) => group(&caps, 1, "apps= line"),
        None => "",
    };
    let apps: Vec<&str> = apps_line
        .split(',')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    assert!(!apps.is_empty(), "desktop-local apps= is non-empty");

    let registry_dir = super::support::repo_root().join("botserver/src/apps/registry");
    let entries_rx = match Regex::new(r"^entries.*\.rs$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad entries regex: {error}");
            return;
        }
    };
    let read_dir = match fs::read_dir(&registry_dir) {
        Ok(entries) => entries,
        Err(error) => {
            assert!(false, "registry dir readable: {error}");
            return;
        }
    };
    let mut registry_src = String::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entries_rx.is_match(&name) {
            continue;
        }
        if let Ok(text) = fs::read_to_string(entry.path()) {
            registry_src.push_str(&text);
            registry_src.push('\n');
        }
    }
    for id in apps {
        let quoted = format!("\"{id}\"");
        let typed = format!("id: \"{id}\"");
        assert!(
            registry_src.contains(&quoted) || registry_src.contains(&typed),
            "app {id} has a registry URL"
        );
    }
}
