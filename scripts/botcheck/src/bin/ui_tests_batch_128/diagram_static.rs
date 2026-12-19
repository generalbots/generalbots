use super::diagram_model::PRESETS;
use super::support::{forbid_match, forbid_text, require_all, require_match, require_text, suite};
use regex::Regex;

const PRESETS_JS: &str = "slides/modules/31_diag_presets.js";
const ICONS_JS: &str = "slides/modules/32_diag_icons.js";
const FLOW_JS: &str = "slides/modules/33_diag_flow.js";
const ORG_JS: &str = "slides/modules/34_diag_org.js";
const MODULE_RELS: &[&str] = &[PRESETS_JS, ICONS_JS, FLOW_JS, ORG_JS];

fn regex_captures<'a>(text: &'a str, pattern: &str, label: &str) -> Vec<Vec<String>> {
    let rx = match Regex::new(pattern) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad regex {pattern} for {label}: {error}");
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    for caps in rx.captures_iter(text) {
        let mut row = Vec::new();
        for index in 1..caps.len() {
            let value = match caps.get(index) {
                Some(found) => found.as_str().to_string(),
                None => String::new(),
            };
            row.push(value);
        }
        out.push(row);
    }
    out
}

#[test]
fn shipped_modules_bind_expected_namespaces_and_helpers() {
    let presets = suite(PRESETS_JS);
    let icons = suite(ICONS_JS);
    let flow = suite(FLOW_JS);
    let org = suite(ORG_JS);

    require_all(&presets, &["var SD_PRESETS = [", "var SDPresets = {"], "presets surface");
    for name in ["layout", "reflow", "create", "addNode", "removeNode", "promote", "demote"] {
        require_match(
            &presets,
            &format!(r"(?m)^\s*{name}:\s*function"),
            &format!("SDPresets.{name}"),
        );
    }
    require_all(
        &icons,
        &["var SD_ICONS = [", "var SDIcons = {", "createElementNS", "http://www.w3.org/2000/svg"],
        "icons surface",
    );
    for name in ["find", "label", "search"] {
        require_match(
            &icons,
            &format!(r"(?m)^\s*{name}:\s*function"),
            &format!("SDIcons.{name}"),
        );
    }
    require_all(
        &flow,
        &[
            "var SDFlow = {",
            "PORTS: [\"n\", \"e\", \"s\", \"w\"]",
            "http://www.w3.org/2000/svg",
        ],
        "flow surface",
    );
    for name in ["portPoint", "orthogonal", "autoPorts", "recompute", "pathD"] {
        require_match(
            &flow,
            &format!(r"(?m)^\s*{name}:\s*function"),
            &format!("SDFlow.{name}"),
        );
    }
    require_all(&org, &["var SDOrg = {"], "org surface");
    for name in ["parseRows", "resolveParents", "build", "csvLine", "separatorOf"] {
        require_match(
            &org,
            &format!(r"(?m)^\s*{name}:\s*function"),
            &format!("SDOrg.{name}"),
        );
    }
}

#[test]
fn preset_catalogue_source_is_non_empty_and_labelled() {
    let source = suite(PRESETS_JS);
    let rows = regex_captures(
        &source,
        r#"\{ id: "([^"]+)", key: "([^"]+)", fallback: "([^"]+)", count: (\d+) \}"#,
        "preset defs",
    );
    assert!(!rows.is_empty(), "preset catalogue is empty");
    assert_eq!(rows.len(), PRESETS.len(), "preset catalogue count changed");
    for row in &rows {
        assert!(row.len() >= 4, "preset row missing fields");
        assert!(!row[0].is_empty(), "preset id missing");
        assert!(
            row[1].starts_with("slides-diagrams-"),
            "preset label key missing for {}",
            row[0]
        );
        assert!(!row[2].is_empty(), "preset fallback label missing for {}", row[0]);
    }
    for (index, def) in PRESETS.iter().enumerate() {
        assert_eq!(rows[index][0], def.id, "preset id drift");
        assert_eq!(rows[index][1], def.key, "preset key drift");
        assert_eq!(rows[index][2], def.fallback, "preset fallback drift");
    }
}

#[test]
fn icon_catalogue_source_has_unique_well_formed_entries() {
    let source = suite(ICONS_JS);
    let rows = regex_captures(
        &source,
        r#"\{ id: "([^"]+)", key: "([^"]+)", fallback: "([^"]+)", words: "([^"]*)", d: "([^"]+)" \}"#,
        "icon entries",
    );
    assert!(rows.len() >= 16, "icon catalogue too small: {}", rows.len());
    let mut ids: Vec<String> = Vec::new();
    for row in &rows {
        assert!(row.len() >= 5, "icon row missing fields");
        assert!(!ids.contains(&row[0]), "duplicate icon id: {}", row[0]);
        ids.push(row[0].clone());
        assert!(
            row[1].starts_with("slides-diagrams-icon-"),
            "icon label key missing for {}",
            row[0]
        );
        assert!(!row[2].is_empty(), "icon fallback label missing for {}", row[0]);
        assert!(!row[4].is_empty(), "icon path data missing");
    }
    assert_eq!(rows.len(), super::diagram_icons::ICONS.len(), "icon model drift");
}

#[test]
fn icons_svg_is_vendored_theme_recolourable_with_title() {
    let source = suite(ICONS_JS);
    require_text(&source, "createElementNS", "no SVG namespace creation");
    require_text(&source, "\"currentColor\"", "icon is not theme-recolourable");
    require_text(&source, "\"title\"", "icon has no alt-text title element");
    require_text(&source, "\"role\", \"img\"", "icon has no img role");
    forbid_text(&source, "fetch(", "icon renderer performs network operation");
    forbid_text(&source, "innerHTML", "icon renderer performs raw HTML operation");
}

#[test]
fn flow_svg_helpers_derive_paths_from_geometry() {
    let source = suite(FLOW_JS);
    require_text(&source, "data-connector-id", "no connector identity on rendered paths");
    require_text(
        &source,
        "setAttribute(\"d\", SDFlow.pathD(connector))",
        "rendered path is not derived from pathD()",
    );
    require_text(&source, "createElementNS", "SVG canvas construction missing");
    require_text(&source, "\"viewBox\"", "SVG canvas viewBox missing");
}

#[test]
fn shipped_diagram_modules_have_no_cdn_eval_or_raw_html() {
    let url_rx = match Regex::new(r#"http://[^"'\s]+"#) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad url regex: {error}");
            return;
        }
    };
    for rel in MODULE_RELS {
        let source = suite(*rel);
        assert!(!source.is_empty(), "{rel} is empty");
        require_text(&source, "\"use strict\";", "strict module");
        forbid_match(
            &source,
            r"(?i)unpkg|jsdelivr|cdnjs|https://",
            &format!("{rel} external/CDN URL"),
        );
        forbid_text(&source, "eval(", &format!("{rel} eval"));
        forbid_text(&source, "innerHTML", &format!("{rel} innerHTML"));
        for found in url_rx.find_iter(&source) {
            assert_eq!(
                found.as_str(),
                "http://www.w3.org/2000/svg",
                "{rel} has a non-SVG URL: {}",
                found.as_str()
            );
        }
    }
}
