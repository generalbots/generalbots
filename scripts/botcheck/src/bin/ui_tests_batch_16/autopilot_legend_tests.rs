//! Rust port of botui/ui/suite/goals/tests/3227_autopilot_legend_test.js.

use std::collections::BTreeMap;

use regex::Regex;

use super::autopilot_render::render_autopilot_legend;
use super::autopilot_runtime::{AutopilotRuntime, FakeElement, RuntimeOptions};
use super::autopilot_state::AUTOPILOT_STATES;
use super::common::read_repo_file;

fn legend_runtime() -> AutopilotRuntime {
    let mut elements = BTreeMap::new();
    elements.insert(
        "goals-autopilot-legend-btn".to_string(),
        FakeElement::new("goals-autopilot-legend-btn"),
    );
    let mut panel = FakeElement::new("goals-autopilot-legend-body");
    panel.hidden = true;
    elements.insert("goals-autopilot-legend-body".to_string(), panel);
    AutopilotRuntime::scenario(RuntimeOptions {
        elements,
        empty_i18n: false,
    })
}

#[test]
fn legend_trigger_is_reachable_and_toggles() {
    let mut runtime = legend_runtime();
    let button = runtime
        .elements
        .get("goals-autopilot-legend-btn")
        .cloned()
        .unwrap_or_else(|| FakeElement::new(""));
    let panel_html = runtime
        .elements
        .get("goals-autopilot-legend-body")
        .map(|panel| panel.inner_html.clone())
        .unwrap_or_default();
    let label = button.get_attr("aria-label").unwrap_or_default();
    assert!(!label.trim().is_empty(), "the legend trigger has an accessible name");
    assert!(label.to_lowercase().contains("autopilot"));
    assert_eq!(button.get_attr("aria-expanded"), Some("false".to_string()));
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-body")
            .map(|panel| panel.hidden),
        Some(true),
        "the popover starts hidden"
    );
    assert!(panel_html.contains("goals-autopilot-legend-heading"));
    for name in AUTOPILOT_STATES {
        assert!(
            panel_html.contains(&format!(r#"data-autopilot-state="{name}""#)),
            "{name} is listed in the popover"
        );
    }

    runtime.emit_click("goals-autopilot-legend-btn");
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-btn")
            .and_then(|button| button.get_attr("aria-expanded")),
        Some("true".to_string()),
        "a click expands it"
    );
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-body")
            .map(|panel| panel.hidden),
        Some(false)
    );

    runtime.emit_click("goals-autopilot-legend-btn");
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-btn")
            .and_then(|button| button.get_attr("aria-expanded")),
        Some("false".to_string())
    );
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-body")
            .map(|panel| panel.hidden),
        Some(true)
    );

    runtime.emit_click("goals-autopilot-legend-btn");
    assert_eq!(runtime.legend_open(), true);
    runtime.emit_keydown("Escape");
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-body")
            .map(|panel| panel.hidden),
        Some(true),
        "Escape closes the popover"
    );
    assert_eq!(
        runtime
            .elements
            .get("goals-autopilot-legend-btn")
            .and_then(|button| button.get_attr("aria-expanded")),
        Some("false".to_string())
    );
}

#[test]
fn legend_markup_is_a_button_dialog() {
    let html = match read_repo_file("botui/ui/suite/goals/goals.html") {
        Ok(html) => html,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let button = Regex::new(r#"(?s)<button.*?id="goals-autopilot-legend-btn""#);
    assert!(matches!(button, Ok(ref re) if re.is_match(&html)));
    assert!(html.contains(r#"aria-controls="goals-autopilot-legend-body""#));
    assert!(html.contains(r#"aria-expanded="false""#));
    assert!(html.contains(r#"aria-haspopup="dialog""#));
    assert!(html.contains(r#"data-i18n-aria-label="goals-autopilot-legend-title""#));
    let dialog = Regex::new(r#"(?s)id="goals-autopilot-legend-body".*?role="dialog""#);
    assert!(matches!(dialog, Ok(ref re) if re.is_match(&html)));
    assert!(html.contains(r#"aria-labelledby="goals-autopilot-legend-heading""#));
}

#[test]
fn legend_explains_every_state() {
    let runtime = AutopilotRuntime::scenario(RuntimeOptions::default());
    let legend = render_autopilot_legend(&runtime.app);
    for name in AUTOPILOT_STATES {
        assert!(legend.contains(&format!(r#"data-autopilot-state="{name}""#)));
    }
    for label in ["Manual", "Running", "Paused", "Failed", "Done"] {
        assert!(legend.contains(&format!(">{label}<")), "{label} is written out");
    }
    assert!(legend.contains("A key result without a run stays manual."));
}
