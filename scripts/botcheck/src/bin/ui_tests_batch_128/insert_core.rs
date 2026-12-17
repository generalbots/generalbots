use super::insert_model::{
    category, find_item, gb_t, item_ids, items, items_for, norm, Store, CATEGORIES,
};
use super::insert_place::{
    image_apply_style, option_values, ImageExtra, Options, PlaceModel,
};
use serde_json::Value;

fn payload_string(payload: &Value, key: &str) -> String {
    match payload.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

#[test]
fn catalog_categories_items_layouts_labels_and_search() {
    assert_eq!(CATEGORIES.len(), 13, "unexpected category count");
    let ids: Vec<&str> = CATEGORIES.iter().map(|c| c.id).collect();
    assert_eq!(
        ids.join(","),
        "recent,favorites,layouts,text,media,shapes,icons,charts,tables,diagrams,equations,fields,reuse",
        "category order changed"
    );
    for cat in CATEGORIES {
        assert!(!cat.id.is_empty() && !cat.key.is_empty() && !cat.fallback.is_empty());
    }

    let list = items();
    assert_eq!(list.len(), 55, "unexpected insertable count");
    let mut seen: Vec<String> = Vec::new();
    for item in &list {
        assert!(!seen.contains(&item.id), "duplicate insertable id: {}", item.id);
        seen.push(item.id.clone());
        assert!(
            !item.key.is_empty() && !item.fallback.is_empty() && !item.kind.is_empty() && !item.glyph.is_empty(),
            "incomplete metadata: {}",
            item.id
        );
        assert!(category(item.category).is_some(), "unknown category on {}", item.id);
    }

    let layouts: Vec<_> = list.iter().filter(|item| item.kind == "layout").collect();
    let layout_ids: Vec<&str> = layouts.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        layout_ids.join(","),
        "layout-title,layout-content,layout-two-column,layout-section,layout-image,layout-blank"
    );
    let layout_values: Vec<&str> = layouts
        .iter()
        .map(|item| match item.layout {
            Some(value) => value,
            None => "",
        })
        .collect();
    assert_eq!(layout_values.join(","), "title,content,two_column,section,image,blank");
    assert_eq!((layouts[0].w, layouts[0].h), (Some(960.0), Some(540.0)));

    let media = match find_item(&list, "media-image") {
        Some(found) => found,
        None => {
            assert!(false, "media-image missing");
            return;
        }
    };
    assert_eq!(media.media_source, Some("url"));
    let diagram = match find_item(&list, "diagram-flow") {
        Some(found) => found,
        None => {
            assert!(false, "diagram-flow missing");
            return;
        }
    };
    assert_eq!(diagram.diagram, Some("flow"));
    let equation = match find_item(&list, "equation-emc") {
        Some(found) => found,
        None => {
            assert!(false, "equation-emc missing");
            return;
        }
    };
    assert!(equation.formula.is_some());
    assert_eq!(
        equation.formula_key.as_deref(),
        Some("slides-insert-equation-emc-value")
    );
    let field = match find_item(&list, "field-date") {
        Some(found) => found,
        None => {
            assert!(false, "field-date missing");
            return;
        }
    };
    assert_eq!(field.field, Some("date"));
    assert_eq!(
        field.value_key.as_deref(),
        Some("slides-insert-field-date-value")
    );

    let item = match find_item(&list, "layout-two-column") {
        Some(found) => found,
        None => {
            assert!(false, "layout-two-column missing");
            return;
        }
    };
    assert_eq!(gb_t(&item.key, item.fallback), "<slides-insert-layout-two-column>");
    assert_eq!(gb_t("x-unknown-key", "<fallback>"), "<x-unknown-key>");

    assert_eq!(
        item_ids(&items_for(&list, &Store::default(), "layouts", " TWO  ")),
        "layout-two-column"
    );
    assert_eq!(item_ids(&items_for(&list, &Store::default(), "media", "drive")), "media-drive");
    assert_eq!(item_ids(&items_for(&list, &Store::default(), "layouts", "zzzz-no-match")), "");
    assert_eq!(items_for(&list, &Store::default(), "layouts", "").len(), 6);
}

#[test]
fn recent_lru_cap_and_favorites_toggle() {
    let list = items();
    let mut store = Store::default();
    for id in ["layout-title", "layout-content", "layout-title"] {
        store.remember(id);
    }
    assert_eq!(store.recent.join(","), "layout-title,layout-content");
    let mut valid: Vec<String> = [
        "rectangle", "rounded", "circle", "triangle", "star", "arrow", "line", "diamond",
    ]
    .iter()
    .map(|name| format!("shape-{name}"))
    .collect();
    valid.extend(
        ["check", "star", "heart", "arrow", "cloud"]
            .iter()
            .map(|name| format!("icon-{name}")),
    );
    valid.push("chart-bar".to_string());
    for id in &valid {
        store.remember(id);
    }
    assert_eq!(store.recent.len(), 12, "recent cap not applied");
    assert_eq!(store.recent[0], "chart-bar", "newest recent not first");
    assert_eq!(
        item_ids(&items_for(&list, &store, "recent", "")),
        store.recent.join(","),
        "recent grid disagrees with stored order"
    );

    let mut unknown = Store::default();
    unknown.recent = vec!["missing-id".to_string(), "text-body".to_string()];
    assert_eq!(item_ids(&items_for(&list, &unknown, "recent", "")), "text-body");
    assert!(unknown.toggle_favorite("chart-bar"), "first toggle should add");
    assert!(!unknown.toggle_favorite("chart-bar"), "second toggle should remove");
    unknown.toggle_favorite("chart-bar");
    assert_eq!(item_ids(&items_for(&list, &unknown, "favorites", "")), "chart-bar");
    assert_eq!(item_ids(&items_for(&list, &unknown, "favorites", "pie")), "");
    assert!(items_for(&list, &unknown, "reuse", "").is_empty());
}

#[test]
fn type_of_point_payload_and_option_values() {
    let expected = [
        ("image", "image"),
        ("video", "video"),
        ("chart", "chart"),
        ("table", "table"),
        ("shape", "shape"),
        ("diagram", "shape"),
        ("text", "text"),
        ("icon", "text"),
        ("equation", "text"),
        ("field", "text"),
        ("layout", "text"),
        ("reuse", "text"),
    ];
    for (kind, mapped) in expected {
        assert_eq!(PlaceModel::type_of(kind), mapped, "typeOf({kind}) changed");
    }

    let mut place = PlaceModel::new();
    place.cascade = 0;
    let a = place.point(100.0, 50.0, None);
    let b = place.point(100.0, 50.0, None);
    place.cascade = 0;
    let again = place.point(100.0, 50.0, None);
    assert_eq!(a, again, "cascade is not reproducible");
    assert_eq!(b, (a.0 + 16.0, a.1 + 14.0), "cascade step changed");
    assert_eq!(
        place.point(100.0, 50.0, Some((12.6, 8.4))),
        (13.0, 8.0),
        "explicit drop not rounded"
    );

    let list = items();
    let heading = match find_item(&list, "text-heading") {
        Some(item) => item.clone(),
        None => {
            assert!(false, "text-heading missing");
            return;
        }
    };
    let mut options = Options::default();
    options.text = Some("<body>".to_string());
    let text = place.payload(&heading, &options, Some((1.0, 2.0)));
    assert_eq!(payload_string(&text, "element_type"), "text");
    assert_eq!(payload_string(&text, "text"), "<body>");
    assert_eq!(text.get("font_size").and_then(|value| value.as_f64()), Some(32.0));
    assert_eq!(payload_string(&text, "font_weight"), "bold");
    assert_eq!(text.get("x").and_then(|value| value.as_f64()), Some(1.0));
    assert_eq!(text.get("y").and_then(|value| value.as_f64()), Some(2.0));
    assert_eq!(text.get("rotation").and_then(|value| value.as_f64()), Some(0.0));

    let star = match find_item(&list, "shape-star") {
        Some(item) => item.clone(),
        None => {
            assert!(false, "shape-star missing");
            return;
        }
    };
    let shape = place.payload(&star, &Options::default(), None);
    assert_eq!(payload_string(&shape, "shape_type"), "star");
    assert_eq!(payload_string(&shape, "fill"), "rgb(1, 2, 3)");
    assert!(!payload_string(&shape, "color").is_empty());

    let pie = match find_item(&list, "chart-pie") {
        Some(item) => item.clone(),
        None => {
            assert!(false, "chart-pie missing");
            return;
        }
    };
    let chart = place.payload(&pie, &Options::default(), None);
    assert_eq!(payload_string(&chart, "chart_type"), "pie");
    let data = payload_string(&chart, "data");
    let parsed: Value = match serde_json::from_str(&data) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "chart data is not JSON: {error}");
            Value::Null
        }
    };
    assert_eq!(
        parsed
            .get("datasets")
            .and_then(|value| value.as_array())
            .map(|value| value.len()),
        Some(1)
    );

    let table_item = match find_item(&list, "table-grid") {
        Some(item) => item.clone(),
        None => {
            assert!(false, "table-grid missing");
            return;
        }
    };
    let mut table_options = Options::default();
    table_options.rows = Some("4".to_string());
    table_options.cols = Some("5".to_string());
    let table = place.payload(&table_item, &table_options, None);
    assert_eq!(payload_string(&table, "rows"), "4");
    assert_eq!(payload_string(&table, "cols"), "5");

    let image_item = match find_item(&list, "media-image") {
        Some(item) => item.clone(),
        None => {
            assert!(false, "media-image missing");
            return;
        }
    };
    let mut image_options = Options::default();
    image_options.src = "http://localhost/p.png".to_string();
    image_options.alt = Some("<alt>".to_string());
    image_options.fit = Some("crop".to_string());
    let image = place.payload(&image_item, &image_options, None);
    assert!(!payload_string(&image, "src").is_empty());
    assert_eq!(payload_string(&image, "alt"), "<alt>");
    assert_eq!(payload_string(&image, "fit"), "crop");
    let element_id = payload_string(&image, "element_id");
    match place.pending_image(&element_id) {
        Some(extra) => assert_eq!(extra.fit, "crop"),
        None => assert!(false, "pending image extras not cached"),
    }

    let fields = [("url", "http://localhost/pic.png"), ("alt", "")];
    let values = option_values("url", &fields, None);
    assert_eq!(
        values.get("src").and_then(|value| value.as_str()),
        Some("http://localhost/pic.png"),
        "optionValues ignored url field"
    );
    assert!(!values.contains_key("url"), "raw url leaked into optionValues");
}

#[test]
fn image_extras_are_cached_and_apply_to_canvas_style() {
    let list = items();
    let image_item = match find_item(&list, "media-image") {
        Some(item) => item.clone(),
        None => {
            assert!(false, "media-image missing");
            return;
        }
    };
    let mut place = PlaceModel::new();
    let mut options = Options::default();
    options.src = "http://localhost/p.png".to_string();
    options.fit = Some("crop".to_string());
    let image = place.payload(&image_item, &options, None);
    let id = payload_string(&image, "element_id");
    match place.stored_image(&id) {
        Some(stored) => assert_eq!(stored.fit, "crop", "readImages did not see rememberImage"),
        None => assert!(false, "stored image missing"),
    }
    let extra = ImageExtra { alt: String::new(), fit: "crop".to_string() };
    let (alt, object_fit, transform) = image_apply_style(&extra);
    assert_eq!(alt, "", "alt not applied");
    assert_eq!(object_fit, "cover");
    assert_eq!(transform, "scale(1.18)");
    assert_eq!(norm("  Two   Columns "), "two columns");
}
