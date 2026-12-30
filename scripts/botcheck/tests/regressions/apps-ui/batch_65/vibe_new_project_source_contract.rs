use super::support::{read, require_text};
use super::vibe_new_project_model::NewProjectModel;
use serde_json::Value;

fn text_at(value: &Value, key: &str) -> String {
    match value.get(key).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

fn scenario(kind_index: usize, framework: &str, sources: &[&str]) {
    let mut model = NewProjectModel::new();
    model.open();
    model.select_kind(kind_index);
    model.set_name("field-app");
    model.set_desc("a small field app");
    assert!(
        model.has_framework_label(),
        "the framework selector has an associated label"
    );
    assert!(
        model.framework_selector_exists(),
        "the selected kind offers a framework selector"
    );
    model.select_framework(framework);
    assert!(
        model.runtime_summary().contains(framework),
        "the creation summary shows the selected runtime"
    );
    for source in sources {
        assert!(
            model.radio_exists("vnp-source", source),
            "radio vnp-source={source} exists"
        );
        model.set_source(source);
        let expected = format!("input[name=\"vnp-source\"][value=\"{source}\"]");
        assert_eq!(
            model.active_element.as_deref(),
            Some(expected.as_str()),
            "source control keeps focus after dependent controls render"
        );
        assert_eq!(
            model.selected_framework(),
            framework,
            "changing source to {source} keeps {framework}"
        );
        if *source == "import" || *source == "github" {
            assert!(
                model.clone_field_visible(),
                "repository URL field appears for {source}"
            );
            model.set_clone_url("https://example.test/repo.git");
        }
    }
    model.scroll_y = 140;
    model.set_tier("large");
    assert_eq!(model.scroll_y, 140, "a tier change keeps scroll position");
    assert_eq!(
        model.selected_framework(),
        framework,
        "a tier change keeps {framework}"
    );
    assert!(
        model.runtime_summary().contains(framework),
        "the summary survives tier and source changes"
    );
    model.click_create();
    let create_index = model
        .calls
        .iter()
        .position(|call| call.url == "/api/vibe/projects");
    assert!(create_index.is_some(), "Create posts the project request");
    let index = match create_index {
        Some(index) => index,
        None => return,
    };
    let call = &model.calls[index];
    assert_eq!(
        text_at(&call.body, "framework"),
        framework,
        "create payload keeps framework {framework}"
    );
    let last_source = match sources.last() {
        Some(source) => *source,
        None => "",
    };
    let expected_source = if last_source == "internal" {
        "git"
    } else {
        last_source
    };
    assert_eq!(
        text_at(&call.body, "source_control"),
        expected_source,
        "source control is the last selected option"
    );
    assert_eq!(
        text_at(&call.body, "clone_url"),
        "https://example.test/repo.git",
        "clone URL is submitted"
    );
    let env_tier = match call.body.get("payload") {
        Some(payload) => text_at(payload, "env_tier"),
        None => String::new(),
    };
    assert_eq!(env_tier, "large", "selected tier is submitted");
}

#[test]
fn vibe_new_project_source_contract() {
    let source = read("botui/ui/suite/vibe/vibe-new-project.js");
    for needle in [
        "id=\"vnpFramework\"",
        "vibe-np-runtime-changed",
        "if (remembered && list.indexOf(remembered) >= 0) state.framework = remembered;",
        "source_control: source.id === \"internal\" ? \"git\" : source.id,",
        "env_tier: tier,",
        "focusRestore(focusSelector, scrollY);",
    ] {
        require_text(&source, needle, "new project framework contract");
    }
}

#[test]
fn framework_survives_source_and_tier_changes() {
    scenario(2, "python", &["import", "internal", "github"]);
    scenario(2, "node", &["import"]);
    scenario(1, "htmx", &["import"]);
}

#[test]
fn incompatible_kind_switch_explains_and_restores_framework() {
    let mut model = NewProjectModel::new();
    model.open();
    model.select_kind(2);
    model.select_framework("python");
    model.select_kind(1);
    assert_eq!(model.selected_framework(), "htmx", "Website switches to htmx");
    let notice = model.framework_notice.clone();
    assert!(
        notice.contains("Python is not available for Website"),
        "incompatible switch explains unavailable runtime"
    );
    assert!(
        notice.contains("Returning to Apps restores Python"),
        "incompatible switch explains how to restore runtime"
    );
    model.select_kind(2);
    assert_eq!(
        model.selected_framework(),
        "python",
        "returning to Apps restores Python"
    );
}
