use super::*;
use super::super::support::{dir_files, is_match, read, require_match, require_text, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

#[test]
fn panel_renders_accessible_split() {
    let panel = suite("js/campaigns/12_experiment_panel.js");
    require_text(&panel, "aria-labelledby", "panel accessible name");
    require_text(&panel, "scope=\"col\"", "column headers carry scope=col");
    require_text(&panel, "<caption", "tables carry captions");
    let mut ui = UiModel::new();
    ui.plan_state = "off".to_string();
    assert!(!ui.enabled, "fields are disabled while off");
    ui.load_members(&member_fixture());
    ui.enable();
    let plan = match &ui.plan {
        Some(plan) => plan,
        None => {
            assert!(false, "plan did not build");
            return;
        }
    };
    assert_eq!(plan.counts.get("a"), Some(&450));
    assert_eq!(plan.counts.get("b"), Some(&450));
    assert_eq!(plan.counts.get("holdout"), Some(&100));
    assert_eq!(plan.eligible, 1000);
    assert!(
        format!("{} eligible contacts", plan.eligible).contains("1000 eligible contacts"),
        "panel reports the denominator"
    );
    assert_eq!(ui.excluded, 2);
    assert!(
        is_match(&format!("Plan {}", plan.version), r"Plan v[0-9a-f]{8}"),
        "version is shown"
    );
    assert!(ui.enabled);
}

#[test]
fn panel_invalidates_and_blocks_on_variant_change() {
    let mut ui = UiModel::new();
    ui.load_members(&member_fixture());
    ui.enable();
    let saved = ui.collect();
    assert_eq!(saved.get("enabled"), Some(&"true".to_string()));
    assert_eq!(saved.get("counts_a"), Some(&"450".to_string()));
    assert_eq!(saved.get("reviewed_version"), saved.get("version"));
    ui.reviewed_version = match saved.get("version") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    ui.reviewed_roster = match saved.get("roster_hash") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    assert!(!ui.blocks_publish());
    ui.change_metric("signup");
    assert_eq!(ui.plan_state, "stale");
    let problems = ui.validate();
    assert!(!problems.is_empty());
    require_match(&problems.join(" "), "Refresh the preview", "stale guidance");
    assert!(ui.blocks_publish());
    ui.refresh();
    assert!(ui.validate().is_empty());
    ui.reviewed_roster = "ffffffff".to_string();
    assert!(ui.blocks_publish());
}

#[test]
fn panel_renders_synthetic_outcomes_without_a_model() {
    let mut ui = UiModel::new();
    ui.load_members(&member_fixture());
    ui.enable();
    ui.set_outcomes(Outcomes {
        observed_hours: 96.0,
        a: GroupOutcome { sent: Some(450), conversions: 45, opens: Some(120) },
        b: GroupOutcome { sent: Some(450), conversions: 68, opens: Some(150) },
        holdout: GroupOutcome { sent: None, conversions: 3, opens: None },
    });
    let comparison = match &ui.comparison {
        Some(value) => value,
        None => {
            assert!(false, "comparison missing");
            return;
        }
    };
    assert_eq!(comparison.rows.len(), 3);
    let rate = match comparison.rows[1].rate {
        Some(value) => value,
        None => 0.0,
    };
    let b_rate = format!("{:.1}%", rate * 100.0);
    assert_eq!(b_rate, "15.1%");
    assert_eq!(comparison.rows[1].conversions, 68);
    assert!(comparison.rows[2].opens.is_none());
    require_match(&comparison.message, "Variant B is ahead", "decisive verdict");
}

fn all_catalog_keys() -> Vec<String> {
    CATALOG_KEYS
        .iter()
        .map(|key| format!("campaigns-experiment-{key}"))
        .collect()
}

#[test]
fn every_catalog_has_every_key() {
    let keys = all_catalog_keys();
    let mut loaded: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let line_re = match Regex::new(r"^([a-zA-Z0-9_.-]+)\s*=\s*(.+)$") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "line regex: {error}");
            return;
        }
    };
    for locale in LOCALES {
        let rel = format!("botlib/locales/{locale}/campaigns-experiment.ftl");
        let text = read(&rel);
        let mut entries: BTreeMap<String, String> = BTreeMap::new();
        for line in text.split('\n') {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(captures) = line_re.captures(line) {
                let name = match captures.get(1) {
                    Some(value) => value.as_str().to_string(),
                    None => continue,
                };
                let value = match captures.get(2) {
                    Some(value) => value.as_str().trim().to_string(),
                    None => continue,
                };
                assert!(!entries.contains_key(&name), "{locale} defines {name} twice");
                entries.insert(name, value);
            }
        }
        for key in &keys {
            assert!(
                entries.get(key).map(|value| !value.is_empty()) == Some(true),
                "{locale} is missing {key}"
            );
        }
        for name in dir_files(&format!("botlib/locales/{locale}")) {
            if !name.ends_with(".ftl") || name == "campaigns-experiment.ftl" {
                continue;
            }
            let other = read(&format!("botlib/locales/{locale}/{name}"));
            for key in &keys {
                let pattern = format!("(?m)^{key}\\s*=");
                assert!(
                    !is_match(&other, &pattern),
                    "{locale}/{name} duplicates {key}"
                );
            }
        }
        loaded.insert(locale.to_string(), entries);
    }
    assert_eq!(loaded.len(), 10);
    let en_title = loaded.get("en").and_then(|map| map.get("campaigns-experiment-title"));
    let pt_title = loaded.get("pt-BR").and_then(|map| map.get("campaigns-experiment-title"));
    assert!(en_title != pt_title, "pt-BR title is translated");
    let pt_ready_len = match loaded
        .get("pt-BR")
        .and_then(|map| map.get("campaigns-experiment-status-ready"))
    {
        Some(value) => value.chars().count(),
        None => 0,
    };
    assert!(pt_ready_len > 80, "pt-BR long label stays long");
}

#[test]
fn css_respects_design_system() {
    let css = suite("campaigns/campaigns-experiment.css");
    let comment = match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "comment regex: {error}");
            return;
        }
    };
    let body = comment.replace_all(&css, "").to_string();
    require_match(&body, r"min-height:\s*44px", "touch targets");
    require_match(&body, r"max-width:\s*100%", "bounded tables");
    assert!(!is_match(&body, "maximum-width"), "invalid property maximum-width");
    assert!(!is_match(&body, r"#[0-9a-fA-F]{3,8}\b"), "no hardcoded colours");
    require_match(&body, r"@media\s*\(max-width:\s*600px\)", "narrow layout rule");
    require_match(&body, r"var\(--id-focus\)", "design-system focus token");
}

#[test]
fn modules_stay_within_the_file_budget() {
    let model = suite("js/campaigns/10_experiment.js");
    let ui = suite("js/campaigns/11_experiment_ui.js");
    for (name, source) in [("10_experiment.js", model.as_str()), ("11_experiment_ui.js", ui.as_str())] {
        let lines = source.split('\n').count();
        assert!(lines < 450, "{name} has {lines} lines");
    }
    require_text(&model, "largest-remainder", "model documents remainder rule");
    require_text(&model, "MIN_SAMPLE_PER_ARM = 100", "minimum sample per arm");
    require_text(&ui, "Refresh the preview to re-allocate.", "stale guidance");
    require_text(&ui, "reviewedRoster", "roster review is tracked");
    require_match(&model, r"window-incomplete", "window guard exists");
}
