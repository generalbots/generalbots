use super::support::{require_text, suite};
use serde_json::{json, Value};

#[test]
fn slides_insert_source_contracts() {
    let catalog = suite("slides/modules/10_insert_catalog.js");
    let fields = suite("slides/modules/11b_insert_fields.js");
    let dialog = suite("slides/modules/11_insert_dialog.js");
    let reuse = suite("slides/modules/11a_insert_reuse.js");
    let actions = suite("slides/modules/12_insert_actions.js");
    let place = suite("slides/modules/13_insert_place.js");
    let css = suite("slides/slides-insert.css");

    require_text(&catalog, "siMasterState", "layout masters helper");
    require_text(&catalog, "SI_LAYOUT_DEFS", "layout definitions");
    require_text(&catalog, "text.normalize(\"NFD\")", "accent folding in search");
    require_text(&catalog, "replace(/[\\u0300-\\u036f]/g, \"\")", "diacritic stripping");
    require_text(&catalog, "return text.toLowerCase().replace(/\\s+/g, \" \").trim();", "folded lowercase query");
    require_text(&catalog, "function siStarterItems()", "starter items helper");
    require_text(&catalog, "[\"layout-content\", \"layout-title\", \"layout-blank\", \"text-body\"]", "four onboarding starters");
    require_text(&catalog, "function siSearchAll(query)", "cross-category search");
    require_text(&catalog, r#"(" " + aliases + " ").indexOf(" " + needle + " ")"#, "word boundaries on hidden aliases");
    for needle in [
        "layout-title", "layout-content", "layout-two-column", "layout-section",
        "layout-image", "layout-blank", "shape-star", "icon-star", "text-body", "textbox",
    ] {
        require_text(&catalog, needle, &format!("catalog carries {needle}"));
    }

    require_text(&fields, "--sl-insert-theme-accent", "theme-aware miniature generation");
    require_text(&fields, "sl-insert-mini-role-", "role placeholder classes");
    require_text(&fields, "sl-insert-mini-blank", "blank miniature marker");
    require_text(&fields, "data-si-name", "editable fields identified");
    require_text(&fields, "sl-insert-mini-layout", "layout miniature root");
    require_text(&dialog, r#"this.layoutMiniature(item, "sl-insert-preview-layout""#, "larger layout preview");
    require_text(&fields, "sl-insert-apply-layout", "separate Apply layout action");
    require_text(&fields, "data-action", "action identity attribute");
    require_text(&fields, "new-slide", "new slide action");
    require_text(&fields, "apply-layout", "apply layout action");
    require_text(&fields, "sl-insert-layout-note", "layout guidance note");
    require_text(&fields, "slides-insert-insert-after", "new slide guidance key");
    require_text(&fields, "slides-insert-drop-hint", "pointer-drop hint");

    require_text(&dialog, "slides-insert-status-ready", "ready status");
    require_text(&dialog, "siStarterItems()", "empty Recent uses onboarding starters");
    require_text(&dialog, "sl-insert-onboarding sl-insert-", "onboarding container");
    require_text(&dialog, "sl-insert-browse-all", "browse-all action");
    require_text(&dialog, "sl-insert-empty", "no-match message");
    require_text(&dialog, "sl-insert-card-layout", "layout card miniature class");
    require_text(&dialog, "sl-insert-place-stage", "stage placement button");

    require_text(&reuse, "sl-insert-reflow-warning", "apply layout warning");
    require_text(&reuse, "sl-insert-apply-confirm", "apply confirmation");
    require_text(&reuse, "sl-insert-apply-cancel", "apply cancellation");
    require_text(&reuse, "requestApplyLayout", "warning request path");
    require_text(&reuse, "confirmApplyLayout", "confirmation path");
    require_text(&reuse, "siInsertLayoutPlan", "layout planning helper");
    require_text(&reuse, "pointerdown", "stage pointer event bound");
    require_text(&reuse, "pointermove", "stage move event bound");
    require_text(&reuse, "pointerup", "stage up event bound");
    require_text(&actions, "function siInsertLayoutPlan", "plan implementation");
    require_text(&actions, "updates.push", "existing elements update in place");
    require_text(&actions, "else if (!elements.length)", "empty slide adds placeholders only when empty");
    require_text(&place, "/api/slides/slide/add", "slide add endpoint");
    require_text(&place, "/api/slides/element/add", "element add endpoint");
    require_text(&place, "body.title", "starter title sent");
    require_text(&place, "body.body", "starter body sent");
    require_text(&place, "canUndoInsert", "undo availability contract");
    require_text(&place, "undoLast", "single-step undo contract");
    require_text(&place, "slide_index", "undo uses slide index");
    require_text(&place, "element_id", "undo uses element id");

    require_text(&css, "@media (max-width: 900px)", "small-window collapse");
    require_text(&css, ".sl-insert-preview { display: none; }", "preview hidden below 900px");
    require_text(&css, ".sl-insert-reflow-warning", "warning styles");
    require_text(&css, "min-height: 44px", "touch target floor");
}

#[derive(Clone, Debug)]
struct CatalogItem {
    id: &'static str,
    category: &'static str,
    label: &'static str,
    keywords: &'static str,
}

fn fold(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        };
        for lower in mapped.to_lowercase() {
            out.push(lower);
        }
    }
    out.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn catalog_items() -> Vec<CatalogItem> {
    vec![
        CatalogItem { id: "layout-title", category: "layouts", label: "Title slide", keywords: "title cover starter start" },
        CatalogItem { id: "layout-content", category: "layouts", label: "Title and content", keywords: "body content starter start text" },
        CatalogItem { id: "layout-two-column", category: "layouts", label: "Two columns", keywords: "two column split side by side" },
        CatalogItem { id: "layout-section", category: "layouts", label: "Section header", keywords: "section divider chapter" },
        CatalogItem { id: "layout-image", category: "layouts", label: "Image highlight", keywords: "photo picture media highlight" },
        CatalogItem { id: "layout-blank", category: "layouts", label: "Blank", keywords: "empty clean blank starter" },
        CatalogItem { id: "text-body", category: "text", label: "Body text", keywords: "paragraph body textbox text box writing" },
        CatalogItem { id: "shape-star", category: "shapes", label: "Star", keywords: "star" },
        CatalogItem { id: "icon-star", category: "icons", label: "Star icon", keywords: "star favourite" },
    ]
}

fn search_catalog(items: &[CatalogItem], query: &str, localized: Option<(&str, &str)>) -> Vec<String> {
    let needle = fold(query);
    if needle.is_empty() {
        return Vec::new();
    }
    items
        .iter()
        .filter(|item| {
            let label = match localized {
                Some((id, text)) if item.id == id => text,
                _ => item.label,
            };
            fold(&format!("{} {} {}", label, item.category, item.id)).contains(&needle)
                || format!(" {} ", fold(item.keywords)).contains(&format!(" {needle} "))
        })
        .map(|item| item.id.to_string())
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Role {
    name: &'static str,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

fn layout_defs() -> Vec<(&'static str, Vec<Role>)> {
    vec![
        ("title", vec![
            Role { name: "title", x: 100, y: 200, w: 760, h: 100 },
            Role { name: "subtitle", x: 100, y: 320, w: 760, h: 60 },
        ]),
        ("content", vec![
            Role { name: "title", x: 50, y: 40, w: 860, h: 60 },
            Role { name: "body", x: 50, y: 120, w: 860, h: 400 },
        ]),
        ("two_column", vec![
            Role { name: "title", x: 50, y: 40, w: 860, h: 60 },
            Role { name: "left", x: 50, y: 130, w: 410, h: 380 },
            Role { name: "right", x: 500, y: 130, w: 410, h: 380 },
        ]),
        ("section", vec![
            Role { name: "title", x: 100, y: 240, w: 760, h: 90 },
            Role { name: "subtitle", x: 100, y: 340, w: 760, h: 60 },
        ]),
        ("image", vec![
            Role { name: "title", x: 50, y: 40, w: 860, h: 60 },
            Role { name: "picture", x: 130, y: 130, w: 700, h: 380 },
        ]),
        ("blank", Vec::new()),
    ]
}

#[derive(Clone, Debug)]
struct Element {
    id: String,
    element_type: String,
    text: String,
}

#[derive(Clone, Debug)]
struct LayoutUpdate {
    element_id: String,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    has_text: bool,
}

fn layout_plan(layout: &str, elements: &[Element]) -> (Vec<LayoutUpdate>, usize) {
    let defs = layout_defs();
    let roles = defs
        .iter()
        .find(|(name, _)| *name == layout)
        .map(|(_, roles)| roles.clone())
        .unwrap_or_default();
    let mut text_nodes: Vec<&Element> = elements
        .iter()
        .filter(|node| matches!(node.element_type.as_str(), "text" | "shape"))
        .collect();
    let media_nodes: Vec<&Element> = elements
        .iter()
        .filter(|node| matches!(node.element_type.as_str(), "image" | "video" | "chart" | "table"))
        .collect();
    let mut updates = Vec::new();
    let mut adds = 0usize;
    for role in roles {
        let node = if role.name == "picture" {
            media_nodes.first().copied()
        } else {
            let first = text_nodes.first().copied();
            if first.is_some() {
                text_nodes.remove(0);
            }
            first
        };
        if let Some(node) = node {
            updates.push(LayoutUpdate {
                element_id: node.id.clone(),
                x: role.x,
                y: role.y,
                width: role.w,
                height: role.h,
                has_text: !node.text.is_empty(),
            });
        } else if elements.is_empty() {
            adds += 1;
        }
    }
    (updates, adds)
}

fn stage_box(start: (i64, i64), end: Option<(i64, i64)>) -> (i64, i64, i64, i64) {
    match end {
        Some((ex, ey)) if (ex - start.0).abs() > 3 || (ey - start.1).abs() > 3 => {
            let x = start.0.min(ex);
            let y = start.1.min(ey);
            (x, y, (ex - start.0).abs(), (ey - start.1).abs())
        }
        _ => (start.0, start.1, 360, 90),
    }
}

fn starter_payload(layout: &str, title: &str, body: &str) -> Value {
    json!({
        "presentation_id": "deck",
        "layout": layout,
        "position": 1,
        "title": title,
        "body": body
    })
}

#[test]
fn slides_insert_catalog_layout_and_action_model() {
    let items = catalog_items();
    let starters: Vec<&str> = ["layout-content", "layout-title", "layout-blank", "text-body"]
        .iter()
        .copied()
        .filter(|id| items.iter().any(|item| item.id == *id))
        .collect();
    assert_eq!(starters.len(), 4, "empty Recent offers four onboarding starters");
    let layouts: Vec<&CatalogItem> = items.iter().filter(|item| item.category == "layouts").collect();
    assert_eq!(layouts.len(), 6, "layouts catalog keeps six layouts");

    let star = search_catalog(&items, "star", None);
    assert!(star.contains(&"shape-star".to_string()) && star.contains(&"icon-star".to_string()));
    assert!(!star.contains(&"layout-title".to_string()));
    assert_eq!(star, ["shape-star", "icon-star"]);
    assert!(search_catalog(&items, "starter", None).contains(&"layout-title".to_string()));
    assert!(search_catalog(&items, "side by side", None).contains(&"layout-two-column".to_string()));
    assert!(search_catalog(&items, "titl", None).contains(&"layout-title".to_string()));
    let accented = search_catalog(&items, "titulo", Some(("layout-title", "Título")));
    assert!(accented.contains(&"layout-title".to_string()), "accent-folded label search");
    let synonym = search_catalog(&items, "textbox", None);
    assert!(synonym.contains(&"text-body".to_string()), "synonym search");

    let defs = layout_defs();
    assert_eq!(defs.len(), 6, "not all layouts rendered");
    let blank = defs.iter().find(|(name, _)| *name == "blank").map(|(_, roles)| roles.len());
    assert_eq!(blank, Some(0), "blank miniature is genuinely empty");
    let two = defs.iter().find(|(name, _)| *name == "two_column").map(|(_, roles)| roles.clone());
    let two_roles: Vec<String> = two.unwrap_or_default().iter().map(|role| role.name.to_string()).collect();
    assert!(two_roles.iter().any(|name| name == "left") && two_roles.iter().any(|name| name == "right"));
    let image_roles: Vec<String> = defs
        .iter()
        .find(|(name, _)| *name == "image")
        .map(|(_, roles)| roles.iter().map(|role| role.name.to_string()).collect())
        .unwrap_or_default();
    assert!(image_roles.iter().any(|name| name == "picture"));
    // Compare the role and its bounds, as the original miniature test did.
    // Title, content and section each have two boxes in different positions.
    let catalog = suite("slides/modules/10_insert_catalog.js");
    for (index, (name, roles)) in defs.iter().enumerate() {
        for (_, previous) in &defs[..index] {
            assert_ne!(previous, roles, "indistinguishable layout miniature for {name}");
        }
        let marker = format!("layout: \"{name}\", page:");
        let block = catalog.split_once(&marker).expect("layout definition").1
            .split_once(']').expect("layout roles").0;
        assert_eq!(block.matches("{ role:").count(), roles.len(), "{name} role count");
        for role in roles {
            let geometry = format!(
                "role: \"{}\", x: {}, y: {}, w: {}, h: {}",
                role.name, role.x, role.y, role.w, role.h,
            );
            require_text(block, &geometry, name);
        }
    }

    let existing = vec![Element { id: "el-1".to_string(), element_type: "text".to_string(), text: "Existing content".to_string() }];
    let (updates, adds) = layout_plan("two_column", &existing);
    assert_eq!(adds, 0, "apply layout does not add to non-empty slide");
    assert_eq!(updates.len(), 1, "apply layout only updates existing elements");
    let update = &updates[0];
    assert_eq!((update.element_id.as_str(), update.x, update.y, update.width, update.height), ("el-1", 50, 40, 860, 60));
    assert!(update.has_text, "apply layout preserves existing text");
    let (empty_updates, empty_adds) = layout_plan("two_column", &[]);
    assert_eq!(empty_updates.len(), 0);
    assert_eq!(empty_adds, 3, "empty slide gets three placeholder roles");

    let payload = starter_payload("content", "Launch", "Plan");
    assert_eq!(payload["layout"], json!("content"));
    assert_eq!(payload["title"], json!("Launch"));
    assert_eq!(payload["body"], json!("Plan"));
    assert_eq!(stage_box((100, 80), Some((300, 180))), (100, 80, 200, 100));
    assert_eq!(stage_box((100, 80), None), (100, 80, 360, 90));
}
