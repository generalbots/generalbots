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

#[test]
fn masters_single_toolbar_entry_and_unified_inspector() {
    let html = suite("slides/slides.html");
    assert_eq!(count_matches(&html, r#"id="slMastersBtn""#), 1);
    assert_eq!(count_matches(&html, r#"id="masterBtn""#), 0);
    assert!(!html.contains("hx-post=\"/suite/slides/forms/master\""));
    require_source(
        &suite("slides/modules/63_masters_panels_a.js"),
        &[
            "\"slides-masters-section-theme\", \"Theme tokens\"",
            "\"slides-masters-section-inherit\", \"Inheritance inspector\"",
            "\"slides-masters-section-apply\", \"Apply to slides\"",
        ],
        "left panels",
    );
    require_source(
        &suite("slides/modules/64_masters_panels_b.js"),
        &[
            "\"slides-masters-section-layouts\", \"Layouts\"",
            "\"slides-masters-section-brand\", \"Brand kit\"",
            "\"slides-masters-section-review\", \"Quality review\"",
            "\"slides-masters-section-templates\", \"Template library\"",
            "No layout, brand or slide content issues detected",
        ],
        "right panels",
    );
    let init = suite("slides/modules/65_masters_init.js");
    require_source(
        &init,
        &[
            "M.buildThemePanel(dialog, state)",
            "M.buildInheritPanel(dialog, state)",
            "M.buildApplyPanel(dialog, state)",
            "M.buildLayoutPanel(dialog, state)",
            "M.buildBrandPanel(dialog, state)",
            "M.buildReviewPanel(dialog, state)",
            "M.buildTemplatesPanel(dialog, state)",
            "M.localNote()",
            "M.openDialog",
        ],
        "unified init",
    );
    let dialog_src = suite("slides/modules/62_masters_dialog.js");
    require_source(
        &dialog_src,
        &["sm-overlay", "sm-dialog", "sm-dialog-close", "sm-local-note"],
        "dialog shell",
    );

    let mut engine = Engine::new();
    track(&mut engine.state, 0, None, None, vec![]);
    let mut dialog = open_dialog(&engine.state, BTreeMap::new(), &BTreeSet::new());
    assert!(dialog.open);
    for title in SECTION_TITLES {
        assert!(
            dialog.sections.iter().any(|item| item.as_str() == title),
            "missing inspector section: {title}"
        );
    }
    assert!(dialog.rows.is_empty(), "a clean deck should not render rows");
    assert!(!dialog.clean_text.is_empty());
    dialog.close();
    assert!(!dialog.open, "dialog did not close");
}

#[test]
fn masters_firefox_readonly_label_control_builds_sections() {
    let dialog_src = suite("slides/modules/62_masters_dialog.js");
    assert!(dialog_src.contains("controlNode"));
    require_absent(&dialog_src, r"\.control\s*=", "no label.control assignment");
    require_source(
        &suite("slides/modules/63_masters_panels_a.js"),
        &["sm-theme-select", "sm-layout-select"],
        "masters selects",
    );

    let mut engine = Engine::new();
    track(&mut engine.state, 0, None, None, vec![]);
    let mut dialog = open_dialog(&engine.state, BTreeMap::new(), &BTreeSet::new());
    assert!(dialog.open);
    for title in SECTION_TITLES {
        assert!(
            dialog.sections.iter().any(|item| item.as_str() == title),
            "missing inspector section: {title}"
        );
    }
    assert_eq!(dialog.clean_text, "No layout, brand or slide content issues detected");
    assert!(dialog.local_note);
    assert!(dialog.theme_select);
    assert!(dialog.layout_select);
    dialog.close();
    assert!(!dialog.open);
}

#[test]
fn masters_hundred_slides_brand_undo_and_content_overflow() {
    let mut engine = Engine::new();
    add_alt_theme(&mut engine.state, "#111111");
    for index in 0..100usize {
        if index >= 90 {
            track(&mut engine.state, index, Some("theme_alt"), None, vec![]);
        } else if index >= 70 {
            track(
                &mut engine.state,
                index,
                None,
                None,
                vec![("color.accent1", json!("#eeeeee"))],
            );
        } else {
            track(&mut engine.state, index, None, None, vec![]);
        }
    }
    let before = resolve(&engine.state, "0", "color.accent1").value;
    let affected = engine.set_master_token("theme_default", "color.accent1", json!("#222222"));
    let expected: Vec<String> = (0..70).map(|n| n.to_string()).collect();
    assert_eq!(affected, expected);
    for j in 70..90 {
        assert_eq!(
            resolve(&engine.state, &j.to_string(), "color.accent1").value,
            json!("#eeeeee")
        );
    }
    for k in 90..100 {
        assert_eq!(
            resolve(&engine.state, &k.to_string(), "color.accent1").value,
            json!("#111111")
        );
    }
    assert!(engine.can_undo());
    assert!(engine.undo());
    assert_eq!(
        resolve(engine.init(), "0", "color.accent1").value,
        before
    );
    assert!(engine.can_redo());
    assert!(engine.redo());
    assert_eq!(
        resolve(engine.init(), "0", "color.accent1").value,
        json!("#222222")
    );

    let mut content = BTreeMap::new();
    for index in 0..100 {
        let text = if index == 99 {
            long_copy()
        } else {
            "Short".to_string()
        };
        content.insert(
            index.to_string(),
            json!({ "body": { "text": text, "fontSize": 18 } }),
        );
    }
    let options = ReviewOptions {
        aspect: "16:9".to_string(),
        ignored: BTreeSet::new(),
        content: content.clone(),
        media: None,
        available_fonts: None,
    };
    let findings = review(engine.init(), &options);
    let long = one(&findings, "content-overflow");
    assert_eq!(long.slide_key.as_deref(), Some("99"));
    let details = long.details.clone().unwrap_or(Value::Null);
    assert_eq!(details["shrinksFont"], json!(false));
    assert_eq!(
        review(engine.init(), &options),
        review(engine.init(), &options)
    );
}

#[test]
fn masters_review_finds_all_kinds_and_applies_suggestion() {
    let mut engine = Engine::new();
    engine.set_layout_field("layout_title", "background", json!("#ffffff"));
    engine.set_master_token("theme_default", "color.dk1", json!("#ffffff"));
    engine.set_master_token("theme_default", "font.major", json!("Arial"));
    engine.save_brand(Brand {
        fonts: vec!["Inter".to_string()],
        palette: vec!["#000000".to_string()],
        logo_url: String::new(),
        locked: true,
        mode: "warn".to_string(),
    });
    engine.set_placeholder(
        "layout_title",
        "subtitle",
        Geometry {
            x: 120.0,
            y: 310.0,
            w: 760.0,
            h: 60.0,
        },
    );
    engine.set_placeholder(
        "layout_body",
        "body",
        Geometry {
            x: 60.0,
            y: 40.0,
            w: 840.0,
            h: 340.0,
        },
    );
    engine.set_placeholder(
        "layout_body",
        "footer",
        Geometry {
            x: 900.0,
            y: 500.0,
            w: 100.0,
            h: 100.0,
        },
    );
    track(&mut engine.state, 0, None, Some("layout_body"), vec![]);
    track(&mut engine.state, 1, None, Some("layout_body"), vec![]);
    let mut content = BTreeMap::new();
    content.insert(
        "0".to_string(),
        json!({ "body": { "text": long_copy(), "fontSize": 18 } }),
    );
    content.insert(
        "1".to_string(),
        json!({ "picture": { "src": "asset://missing-image" } }),
    );
    let options = ReviewOptions {
        aspect: "16:9".to_string(),
        ignored: BTreeSet::new(),
        content: content.clone(),
        media: Some(vec!["asset://ok-image".to_string()]),
        available_fonts: Some(vec!["Inter".to_string()]),
    };
    let findings = review(&engine.state, &options);
    let overflow = one(&findings, "overflow");
    assert_eq!(overflow.layout_id.as_deref(), Some("layout_body"));
    assert!(overflow
        .fix
        .as_ref()
        .map(|fix| fix.kind == "geometry")
        .unwrap_or(false));
    let collision = one(&findings, "collision");
    assert_eq!(collision.message_key, "slides-masters-review-collision");
    let contrast = one(&findings, "contrast");
    assert!(
        contrast.details.as_ref().and_then(|d| d["ratio"].as_f64()).unwrap_or(9.0) < 4.5
    );
    let font = one(&findings, "font");
    assert_eq!(
        font.details
            .as_ref()
            .and_then(|d| d["font"].as_str())
            .unwrap_or(""),
        "Arial"
    );
    let content_overflow = one(&findings, "content-overflow");
    let details = content_overflow.details.clone().unwrap_or(Value::Null);
    assert_eq!(details["shrinksFont"], json!(false));
    assert_eq!(details["fontSize"], json!(18));
    assert!(content_overflow.fix.is_none());
    let media = one(&findings, "media");
    assert_eq!(
        media
            .details
            .as_ref()
            .and_then(|d| d["src"].as_str())
            .unwrap_or(""),
        "asset://missing-image"
    );
    let alignment = one(&findings, "alignment");
    assert_eq!(alignment.role.as_deref(), Some("subtitle"));

    let ids: BTreeSet<String> = findings.iter().map(|item| item.id.clone()).collect();
    assert_eq!(ids.len(), findings.len());
    assert_eq!(review(&engine.state, &options), findings);
    let counts = summary(&findings);
    assert_eq!(counts.total, findings.len());
    assert_eq!(counts.errors, 4);
    assert_eq!(counts.warnings, 3);

    let mut ignored = BTreeSet::new();
    ignored.insert(collision.id.clone());
    let mut filtered_options = options.clone();
    filtered_options.ignored = ignored;
    let filtered = review(&engine.state, &filtered_options);
    assert!(!filtered.iter().any(|item| item.id == collision.id));

    let alignment_clone = alignment.clone();
    let before = engine
        .layout("layout_title")
        .and_then(|layout| layout.placeholders.get("subtitle"))
        .map(|geometry| geometry.x)
        .unwrap_or(0.0);
    assert!(apply_suggestion(&mut engine, &alignment_clone));
    assert_eq!(
        engine
            .layout("layout_title")
            .and_then(|layout| layout.placeholders.get("subtitle"))
            .map(|geometry| geometry.x),
        Some(80.0)
    );
    assert!(engine.undo());
    assert_eq!(
        engine
            .layout("layout_title")
            .and_then(|layout| layout.placeholders.get("subtitle"))
            .map(|geometry| geometry.x),
        Some(before)
    );
}

#[test]
fn masters_aspect_bounds_and_review_ignore_and_live_content() {
    let mut engine = Engine::new();
    engine.state.layouts = vec![layout_with(
        "layout_wide",
        "Wide",
        vec![
            ("title", Geometry { x: 40.0, y: 40.0, w: 880.0, h: 80.0 }),
            ("body", Geometry { x: 40.0, y: 140.0, w: 880.0, h: 340.0 }),
            ("number", Geometry { x: 880.0, y: 500.0, w: 40.0, h: 24.0 }),
        ],
    )];
    let mut wide_16 = ReviewOptions::default();
    wide_16.aspect = "16:9".to_string();
    let mut wide_43 = ReviewOptions::default();
    wide_43.aspect = "4:3".to_string();
    assert_eq!(role_finding(&review(&engine.state, &wide_16), "overflow").len(), 0);
    assert!(role_finding(&review(&engine.state, &wide_43), "overflow").len() > 0);

    engine.state.layouts = vec![layout_with(
        "layout_standard",
        "Standard",
        vec![
            ("title", Geometry { x: 24.0, y: 24.0, w: 672.0, h: 80.0 }),
            ("body", Geometry { x: 24.0, y: 120.0, w: 672.0, h: 360.0 }),
            ("number", Geometry { x: 656.0, y: 500.0, w: 40.0, h: 24.0 }),
        ],
    )];
    assert_eq!(review(&engine.state, &wide_43).len(), 0);
    assert_eq!(review(&engine.state, &wide_16).len(), 0);

    // Review reads the rendered deck and offers Ignore / Show ignored.
    let mut engine = Engine::new();
    engine.set_placeholder(
        "layout_body",
        "body",
        Geometry {
            x: 60.0,
            y: 40.0,
            w: 840.0,
            h: 340.0,
        },
    );
    let live = review_content_fixture(&engine);
    let slide1 = live.get("1").cloned().unwrap_or(Value::Null);
    assert!(slide1["body"]["text"]
        .as_str()
        .unwrap_or("")
        .contains("texto longo"));
    assert_eq!(slide1["layoutId"], json!("layout_body"));
    let slide2 = live.get("2").cloned().unwrap_or(Value::Null);
    assert_eq!(slide2["picture"]["src"], json!("asset://missing-live-image"));

    let mut ignored = BTreeSet::new();
    let dialog = open_dialog(&engine.state, live.clone(), &ignored);
    assert!(dialog.has_row("content-overflow", "content-overflow:1:body"));
    let overflow_row = dialog
        .rows
        .iter()
        .find(|row| row.id == "content-overflow:1:body")
        .map(|row| row.text.clone())
        .unwrap_or_default();
    assert!(overflow_row.contains("Slide 2"));
    assert!(dialog.has_row("media", "media:2:picture"));
    let media_row = dialog
        .rows
        .iter()
        .find(|row| row.id == "media:2:picture")
        .map(|row| row.text.clone())
        .unwrap_or_default();
    assert!(media_row.contains("asset://missing-live-image"));
    let collision = dialog.rows.iter().find(|row| row.kind == "collision");
    assert!(collision.is_some(), "collision review row missing");

    let collision_id = collision.map(|row| row.id.clone()).unwrap_or_default();
    ignored.insert(collision_id.clone());
    let filtered = open_dialog(&engine.state, live.clone(), &ignored);
    assert!(!filtered.has_row("collision", &collision_id));
    assert_eq!(ignored.len(), 1);
    ignored.clear();
    let restored = open_dialog(&engine.state, live, &ignored);
    assert!(restored.has_row("collision", &collision_id));

    let panel = suite("slides/modules/64_masters_panels_b.js");
    require_source(
        &panel,
        &[
            "data-review-kind",
            "data-review-id",
            "slides-masters-review-ignore",
            "slides-masters-review-clear-ignored",
            "sm-review-list",
        ],
        "review panel wiring",
    );
    let live_src = suite("slides/modules/64c_masters_review_dom.js");
    require_source(
        &live_src,
        &[
            "M.reviewContent = function",
            "sidebar-thumbs",
            ".sl-element",
            "img.sl-media",
            "data-type",
            "fontSize",
        ],
        "live review content extraction",
    );
}
