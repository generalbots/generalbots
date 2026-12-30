use super::masters_model::{
    add_alt_theme, resolve, track, Brand, Engine, Geometry, Layout, MastersState,
};
use super::masters_review::{apply_suggestion, review, role_finding, summary, Finding, ReviewOptions};
use super::support::{
    count_matches, require_absent, require_source, suite,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SECTION_TITLES: [&str; 7] = [
    "Theme tokens",
    "Inheritance inspector",
    "Apply to slides",
    "Layouts",
    "Brand kit",
    "Quality review",
    "Template library",
];

#[derive(Clone, Debug)]
struct PanelRow {
    kind: String,
    id: String,
    text: String,
}

struct Dialog {
    open: bool,
    sections: Vec<String>,
    rows: Vec<PanelRow>,
    clean_text: String,
    local_note: bool,
    theme_select: bool,
    layout_select: bool,
}

fn render_message(finding: &Finding) -> String {
    let mut text = finding.fallback.clone();
    for (name, value) in &finding.params {
        let first = format!("{{{name}}}");
        text = text.replace(first.as_str(), value.as_str());
        let second = format!("{{ {name} }}");
        text = text.replace(second.as_str(), value.as_str());
    }
    text
}

fn open_dialog(
    state: &MastersState,
    content: BTreeMap<String, Value>,
    ignored: &BTreeSet<String>,
) -> Dialog {
    let options = ReviewOptions {
        aspect: "16:9".to_string(),
        ignored: ignored.clone(),
        content,
        media: None,
        available_fonts: None,
    };
    let findings = review(state, &options);
    let rows = findings
        .iter()
        .map(|finding| PanelRow {
            kind: finding.kind.clone(),
            id: finding.id.clone(),
            text: render_message(finding),
        })
        .collect();
    Dialog {
        open: true,
        sections: SECTION_TITLES.iter().map(|s| s.to_string()).collect(),
        rows,
        clean_text: "No layout, brand or slide content issues detected".to_string(),
        local_note: true,
        theme_select: true,
        layout_select: true,
    }
}

impl Dialog {
    fn close(&mut self) {
        self.open = false;
    }

    fn has_row(&self, kind: &str, id: &str) -> bool {
        self.rows.iter().any(|row| row.kind == kind && row.id == id)
    }
}

fn long_copy() -> String {
    "texto longo localizado ".repeat(599)
}

fn one<'a>(findings: &'a [Finding], kind: &str) -> &'a Finding {
    let rows = role_finding(findings, kind);
    assert_eq!(rows.len(), 1, "expected one {kind} finding, got {}", rows.len());
    rows[0]
}

fn layout_with(id: &str, name: &str, placeholders: Vec<(&str, Geometry)>) -> Layout {
    let mut map = BTreeMap::new();
    for (role, geometry) in placeholders {
        map.insert(role.to_string(), geometry);
    }
    Layout {
        id: id.to_string(),
        name: name.to_string(),
        background: "#ffffff".to_string(),
        footer: String::new(),
        number: false,
        theme_overrides: BTreeMap::new(),
        placeholders: map,
    }
}

fn iou(a: &Geometry, b: &Geometry) -> f64 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let shared = w * h;
    let area_a = a.w.max(0.0) * a.h.max(0.0);
    let area_b = b.w.max(0.0) * b.h.max(0.0);
    let union = area_a + area_b - shared;
    if union > 0.0 {
        shared / union
    } else {
        0.0
    }
}

fn box_of_el(x: f64, y: f64, w: f64, h: f64) -> Geometry {
    Geometry { x, y, w, h }
}

fn best_layout_for<'a>(state: &'a MastersState, boxes: &[Geometry]) -> Option<&'a Layout> {
    if boxes.is_empty() {
        return None;
    }
    let mut best: Option<&Layout> = None;
    let mut best_score = 0.2;
    for layout in &state.layouts {
        let mut used: BTreeSet<String> = BTreeSet::new();
        let mut total = 0.0;
        for box_ in boxes {
            let mut score = 0.0;
            let mut matched: Option<String> = None;
            for role in ["title", "subtitle", "body", "date", "footer", "number"] {
                if used.contains(role) {
                    continue;
                }
                if let Some(placeholder) = layout.placeholders.get(role) {
                    let value = iou(box_, placeholder);
                    if value > score {
                        score = value;
                        matched = Some(role.to_string());
                    }
                }
            }
            if let Some(role) = matched {
                used.insert(role);
                total += score;
            }
        }
        let average = total / boxes.len() as f64;
        if average > best_score {
            best_score = average;
            best = Some(layout);
        }
    }
    best
}

fn role_for_box(layout: Option<&Layout>, box_: &Geometry) -> String {
    let mut best: Option<String> = None;
    let mut best_score = 0.2;
    if let Some(layout) = layout {
        for role in ["title", "subtitle", "body", "date", "footer", "number"] {
            if let Some(placeholder) = layout.placeholders.get(role) {
                let score = iou(box_, placeholder);
                if score > best_score {
                    best_score = score;
                    best = Some(role.to_string());
                }
            }
        }
    }
    if let Some(role) = best {
        return role;
    }
    "body".to_string()
}

fn review_content_fixture(engine: &Engine) -> BTreeMap<String, Value> {
    let mut content: BTreeMap<String, Value> = BTreeMap::new();
    // Slide index 1: one long text element extracted from the rendered DOM.
    let text_box = box_of_el(60.0, 140.0, 840.0, 340.0);
    let layout = best_layout_for(&engine.state, &[text_box.clone()]);
    let role = role_for_box(layout, &text_box);
    let mut values = serde_json::Map::new();
    values.insert(
        role,
        json!({ "text": long_copy(), "fontSize": 18 }),
    );
    values.insert(
        "layoutId".to_string(),
        json!(layout.map(|item| item.id.clone())),
    );
    content.insert("1".to_string(), Value::Object(values));

    // Slide index 2: a broken image element extracted from the rendered DOM.
    let mut slide2 = serde_json::Map::new();
    slide2.insert(
        "picture".to_string(),
        json!({ "src": "asset://missing-live-image", "missing": true }),
    );
    slide2.insert("layoutId".to_string(), Value::Null);
    content.insert("2".to_string(), Value::Object(slide2));
    content
}

#[path = "docs_comment_overlays/part2.rs"]
mod part2;
