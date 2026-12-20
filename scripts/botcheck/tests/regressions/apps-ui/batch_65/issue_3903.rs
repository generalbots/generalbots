use super::support::{require_absent, require_text, repo_root};
use regex::Regex;
use std::fs;

#[test]
fn project_html_references_the_shipped_mobile_artifact() {
    let html = super::support::read("botui/ui/suite/project/project.html");
    let pattern = r#"(?i)<script[^>]+src=["']([^"']*project-mobile\.js(?:\?[^"']*)?)["']"#;
    let re = match Regex::new(pattern) {
        Ok(regex) => regex,
        Err(_) => {
            require_text("", pattern, "project-mobile regex");
            return;
        }
    };
    let references = re
        .captures_iter(&html)
        .filter_map(|captures| captures.get(1))
        .map(|matched| matched.as_str().to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        references.len(),
        1,
        "Project HTML must reference exactly one project-mobile.js artifact"
    );
    let first = match references.first() {
        Some(value) => value,
        None => return,
    };
    let without_query = match first.split('?').next() {
        Some(value) => value,
        None => "",
    };
    let relative = without_query.trim_start_matches('/');
    let artifact_rel = format!(
        "botui/{}",
        relative.replacen("suite/", "ui/suite/", 1)
    );
    let artifact_path = repo_root().join(&artifact_rel);
    assert!(
        artifact_path.exists(),
        "Missing Project mobile artifact: {artifact_rel}"
    );
    let source = match fs::read_to_string(&artifact_path) {
        Ok(text) => text,
        Err(_) => String::new(),
    };
    for hook in [
        "project-sidebar-toggle",
        "project-details-toggle",
        "project-more-toggle",
    ] {
        require_text(
            &source,
            hook,
            "Project mobile artifact controller hook",
        );
    }
    require_absent(
        &first,
        r#"javascript:"#,
        "project-mobile reference stays a local suite artifact",
    );
}
