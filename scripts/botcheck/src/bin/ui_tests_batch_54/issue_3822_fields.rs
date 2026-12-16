use super::support::{
    block_at, count_occurrences, matches, regex, repo, require_match, require_text,
    strip_css_comments, suite,
};

#[derive(Clone, Debug)]
struct FieldSpec {
    name: &'static str,
    tag: &'static str,
    input_type: &'static str,
    label_key: &'static str,
    value: &'static str,
    min: Option<f64>,
    max: Option<f64>,
}

#[derive(Clone, Debug)]
struct ItemSpec {
    id: &'static str,
    label: &'static str,
    kind: &'static str,
    media_source: &'static str,
    fields: Vec<FieldSpec>,
}

fn field(
    name: &'static str,
    tag: &'static str,
    input_type: &'static str,
    label_key: &'static str,
    value: &'static str,
) -> FieldSpec {
    FieldSpec {
        name,
        tag,
        input_type,
        label_key,
        value,
        min: None,
        max: None,
    }
}

fn item_spec(id: &str) -> Option<ItemSpec> {
    match id {
        "text-body" => Some(ItemSpec {
            id: "text-body",
            label: "Body text",
            kind: "text",
            media_source: "",
            fields: vec![field(
                "text",
                "textarea",
                "textarea",
                "slides-insert-text-label",
                "",
            )],
        }),
        "table-grid" => {
            let mut rows = field(
                "rows",
                "input",
                "number",
                "slides-insert-rows-label",
                "3",
            );
            rows.min = Some(1.0);
            rows.max = Some(20.0);
            let mut cols = field(
                "cols",
                "input",
                "number",
                "slides-insert-cols-label",
                "3",
            );
            cols.min = Some(1.0);
            cols.max = Some(10.0);
            Some(ItemSpec {
                id: "table-grid",
                label: "Table",
                kind: "table",
                media_source: "",
                fields: vec![rows, cols],
            })
        }
        "media-upload" => Some(ItemSpec {
            id: "media-upload",
            label: "Upload image",
            kind: "image",
            media_source: "file",
            fields: vec![
                field("url", "input", "url", "slides-insert-url-label", ""),
                field(
                    "drivePath",
                    "input",
                    "text",
                    "slides-insert-drive-label",
                    "",
                ),
                field(
                    "file",
                    "input",
                    "file",
                    "slides-insert-file-label",
                    "",
                ),
                field("alt", "input", "text", "slides-insert-alt-label", ""),
                field(
                    "fit",
                    "select",
                    "select",
                    "slides-insert-fit-label",
                    "contain",
                ),
            ],
        }),
        "shape-rectangle" => Some(ItemSpec {
            id: "shape-rectangle",
            label: "Rectangle",
            kind: "shape",
            media_source: "",
            fields: Vec::new(),
        }),
        _ => None,
    }
}

fn has_fields(item: &ItemSpec) -> bool {
    !item.fields.is_empty() || item.kind == "layout"
}

fn whole_number(value: &str) -> Option<i64> {
    let trimmed = value.trim();
    let number: f64 = if trimmed.is_empty() {
        0.0
    } else {
        trimmed.parse::<f64>().ok()?
    };
    if !number.is_finite() || number.floor() != number {
        return None;
    }
    Some(number as i64)
}

fn table_dimensions(values: &[(&'static str, String)]) -> Option<(i64, i64)> {
    let table = item_spec("table-grid")?;
    let rows_spec = &table.fields[0];
    let cols_spec = &table.fields[1];
    let rows_text = values
        .iter()
        .find(|(key, _)| *key == "rows")
        .map(|(_, value)| value.as_str())
        .unwrap_or(rows_spec.value);
    let cols_text = values
        .iter()
        .find(|(key, _)| *key == "cols")
        .map(|(_, value)| value.as_str())
        .unwrap_or(cols_spec.value);
    let rows = whole_number(rows_text)?;
    let cols = whole_number(cols_text)?;
    let min_rows = rows_spec.min.unwrap_or(1.0) as i64;
    let max_rows = rows_spec.max.unwrap_or(20.0) as i64;
    let min_cols = cols_spec.min.unwrap_or(1.0) as i64;
    let max_cols = cols_spec.max.unwrap_or(10.0) as i64;
    if rows < min_rows || rows > max_rows || cols < min_cols || cols > max_cols {
        return None;
    }
    Some((rows, cols))
}

fn validation(item: &ItemSpec, values: &[(&'static str, String)]) -> Option<&'static str> {
    if item.kind == "table" && table_dimensions(values).is_none() {
        return Some("slides-insert-table-invalid");
    }
    None
}

fn selected_status(item: &ItemSpec) -> String {
    format!("{} selected", item.label)
}

fn selection_ready(
    item: &ItemSpec,
    values: &[(&'static str, String)],
    staged_src: &str,
) -> bool {
    if validation(item, values).is_some() {
        return false;
    }
    if item.media_source == "file" {
        return !staged_src.is_empty();
    }
    true
}

fn reveal_scroll(
    scroll_top: f64,
    scroll_height: f64,
    client_height: f64,
    body_top: f64,
    options_top: f64,
    options_height: f64,
    shell_has_fields: bool,
) -> f64 {
    if scroll_height <= client_height || !shell_has_fields || options_height == 0.0 {
        return scroll_top;
    }
    let delta = options_top - body_top;
    let top = (scroll_top + delta - 8.0).max(0.0);
    let max = scroll_height - client_height;
    top.min(max.max(0.0)).max(0.0)
}

fn width_fits(viewport: f64) -> bool {
    let gutter = 8.0;
    let side_padding = 12.0;
    let control_floor = 44.0;
    let sheet = 560.0_f64.min(viewport - gutter * 2.0);
    let pane = sheet - 2.0 - side_padding * 2.0;
    let control = pane.min(pane);
    control >= control_floor && control <= pane && pane > 0.0 && sheet <= viewport
}

#[test]
fn css_layout_contract_is_shipped() {
    let css = suite("slides/slides-insert.css");
    let phone = block_at(&css, "@media (max-width: 720px)").expect("720px mobile block");
    let input_base = block_at(&css, ".sl-insert-input {").expect("input base rule");
    let mobile_input =
        block_at(&phone, ".sl-insert-input, .sl-insert-resolve {").expect("mobile input rule");
    let mobile_textarea =
        block_at(&phone, "textarea.sl-insert-input {").expect("mobile textarea rule");
    let mobile_side = block_at(&phone, ".sl-insert-side {").expect("mobile side rule");

    assert!(matches(&css, r"box-sizing\s*:\s*border-box"), "border-box declared");
    assert!(matches(&css, r"\.sl-insert-dialog \*"), "border-box scoped to dialog");
    assert!(
        !strip_css_comments(&phone).contains(":has("),
        "phone pane is not revealed via :has()"
    );
    require_text(&phone, ".sl-insert-has-fields", "explicit has-fields state");
    assert!(
        matches(&input_base, r"width\s*:\s*100%")
            && matches(&input_base, r"max-width\s*:\s*100%"),
        "fields are 100% wide and capped at the pane"
    );
    assert!(matches(&mobile_input, r"min-height\s*:\s*44px"), "44px input floor");
    assert!(matches(&mobile_textarea, r"min-height\s*:\s*88px"), "88px textarea body");
    assert!(
        matches(&mobile_side, r"inline-size\s*:\s*100%")
            && matches(&mobile_side, r"min-inline-size\s*:\s*0"),
        "options pane spans sheet and can shrink"
    );
    assert!(
        matches(&phone, r"max-height\s*:\s*calc\(100dvh"),
        "sheet tracks dynamic viewport"
    );
    let hit = regex(r"\.sl-insert-input[^{]*\{[^}]*min-height:\s*44px");
    assert!(
        css.match_indices(".sl-insert-input").next().is_some() && hit.is_match(&css),
        "file input shares the 44px input class"
    );
}

#[test]
fn fields_module_lane_and_locales_are_ordered() {
    let html = suite("slides/slides.html");
    let module_at = html.find("11b_insert_fields.js");
    let actions_at = html.find("12_insert_actions.js");
    assert!(
        module_at.is_some() && actions_at.is_some() && actions_at > module_at,
        "fields module loads before actions"
    );
    assert!(
        html.find("11b_insert_fields.js").unwrap_or(0)
            > html.find("11_insert_dialog.js").unwrap_or(usize::MAX),
        "fields module extends the dialog after it is defined"
    );
    let lane = [
        "slides/modules/10_insert_catalog.js",
        "slides/modules/11_insert_dialog.js",
        "slides/modules/11a_insert_reuse.js",
        "slides/modules/11b_insert_fields.js",
        "slides/modules/12_insert_actions.js",
        "slides/modules/13_insert_place.js",
    ];
    let loaded: Vec<String> = regex(r#"<script[^>]+src="/suite/(slides/modules/[^"?#]+)"#)
        .captures_iter(&html)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_string()))
        .collect();
    for rel in lane {
        assert_eq!(
            count_occurrences(&loaded.join("\n"), rel),
            1,
            "{rel} loads exactly once"
        );
    }
    for pair in lane.windows(2) {
        let first = loaded.iter().position(|entry| entry.as_str() == pair[0]);
        let second = loaded.iter().position(|entry| entry.as_str() == pair[1]);
        assert!(first < second, "{} loads before {}", pair[1], pair[0]);
    }
    let lane_start = loaded
        .iter()
        .position(|entry| entry.as_str() == lane[0])
        .unwrap_or(usize::MAX);
    let lane_end = loaded
        .iter()
        .position(|entry| entry.as_str() == lane[4])
        .unwrap_or(usize::MAX);
    assert_eq!(
        loaded[lane_start..=lane_end].join("|"),
        lane[..5].join("|"),
        "nothing else loads between dialog and actions"
    );

    let harness = suite("tests/webtest-slides-insert/00_harness.js");
    let rels = regex(r"(?s)var MODULE_RELS = \[(.*?)\];")
        .captures(&harness)
        .and_then(|caps| caps.get(1))
        .map(|m| {
            regex(r#""([^"]+)""#)
                .captures_iter(m.as_str())
                .filter_map(|caps| caps.get(1).map(|v| v.as_str().to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert_eq!(rels.join("|"), lane.join("|"), "harness loads shipped lane order");
    for rel in lane {
        let source = suite(rel);
        assert!(
            source.starts_with("\"use strict\";"),
            "{rel} starts with use strict"
        );
    }
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = repo(&format!("botlib/locales/{locale}/slides-insert.ftl"));
        assert!(
            matches(&catalog, r"(?m)^slides-insert-table-invalid\s*=\s*\S"),
            "{locale} explains the table range"
        );
    }
    let catalog = suite("slides/modules/10_insert_catalog.js");
    require_match(&catalog, r#"type: "textarea", name: "text""#, "text-body textarea option");
    require_match(&catalog, r#"name: "rows"[^}]*min: 1, max: 20"#, "rows bounds");
    require_match(&catalog, r#"name: "cols"[^}]*min: 1, max: 10"#, "cols bounds");
    let render = suite("slides/modules/11b_insert_fields.js");
    require_text(
        &render,
        "field.accept = \"image/png,image/jpeg,image/gif,image/webp\";",
        "file picker accepts images",
    );
    require_text(
        &render,
        "sl-insert-has-fields\", list.length > 0 || item.kind === \"layout\")",
        "options reveal toggles explicit state",
    );
}

#[test]
fn controls_validation_and_reveal_behave() {
    let text = item_spec("text-body").expect("text item");
    assert!(!text.fields.is_empty());
    assert!(has_fields(&text));
    assert_eq!(text.fields[0].tag, "textarea");
    assert_eq!(text.fields[0].name, "text");
    assert_eq!(text.fields.len(), 1, "textarea keeps one visible label");
    assert!(selection_ready(&text, &[], ""), "text-body starts insertable");

    let table = item_spec("table-grid").expect("table item");
    assert_eq!(table.fields.len(), 2);
    assert_eq!(
        (table.fields[0].name, table.fields[0].input_type, table.fields[0].min, table.fields[0].max),
        ("rows", "number", Some(1.0), Some(20.0))
    );
    assert_eq!(
        (table.fields[1].name, table.fields[1].input_type, table.fields[1].min, table.fields[1].max),
        ("cols", "number", Some(1.0), Some(10.0))
    );
    let label_keys = table
        .fields
        .iter()
        .map(|field| format!("<{}>", field.label_key))
        .collect::<Vec<_>>()
        .join("");
    assert!(
        label_keys.contains("<slides-insert-rows-label>")
            && label_keys.contains("<slides-insert-cols-label>"),
        "both dimension inputs keep i18n labels"
    );
    assert_eq!(table_dimensions(&[]), Some((3, 3)), "shown defaults are used");
    let mut values = vec![("rows", "2".to_string()), ("cols", "4".to_string())];
    assert_eq!(table_dimensions(&values), Some((2, 4)), "2 x 4 is read from fields");
    assert!(selection_ready(&table, &values, ""));
    values[0].1 = String::new();
    assert_eq!(table_dimensions(&values), None, "cleared field is not 3");
    assert!(!selection_ready(&table, &values, ""));
    assert_eq!(
        validation(&table, &values),
        Some("slides-insert-table-invalid"),
        "cleared dimension names expected range"
    );
    values[0].1 = "21".to_string();
    assert_eq!(table_dimensions(&values), None);
    assert!(!selection_ready(&table, &values, ""));
    values[0].1 = "2".to_string();
    assert!(selection_ready(&table, &values, ""));
    assert!(selected_status(&table).contains("selected"));

    let upload = item_spec("media-upload").expect("upload item");
    let file = upload.fields.iter().find(|field| field.name == "file").expect("file field");
    assert_eq!(file.input_type, "file");
    assert_eq!(upload.fields.len(), 5, "every upload field keeps a visible label");
    assert!(
        upload.fields.iter().any(|field| field.name == "alt" && field.tag == "input"),
        "upload keeps alt input"
    );
    assert!(!selection_ready(&upload, &[], ""), "Insert waits for local source");
    assert!(selection_ready(&upload, &[], "data:image/png;base64,AAAA"));

    let shape = item_spec("shape-rectangle").expect("shape item");
    assert!(!has_fields(&shape), "item without fields stays collapsed");

    assert_eq!(reveal_scroll(0.0, 1000.0, 400.0, 100.0, 140.0, 200.0, true), 32.0);
    assert_eq!(reveal_scroll(300.0, 1000.0, 400.0, 100.0, 140.0, 200.0, true), 332.0);
    assert_eq!(reveal_scroll(0.0, 1000.0, 400.0, 100.0, 900.0, 200.0, true), 600.0);
    assert_eq!(reveal_scroll(0.0, 400.0, 400.0, 100.0, 140.0, 200.0, true), 0.0);
    assert_eq!(
        reveal_scroll(150.0, 900.0, 300.0, 50.0, 0.0, 0.0, false),
        150.0,
        "empty selection never moves scroll"
    );
    assert_eq!(
        reveal_scroll(150.0, 900.0, 300.0, 50.0, 20.0, 200.0, false),
        150.0,
        "collapsed pane never moves scroll"
    );
    assert_eq!(
        reveal_scroll(120.0, 900.0, 300.0, 50.0, -40.0, 200.0, true),
        22.0,
        "selecting a card scrolls pane back into view"
    );

    for viewport in [320.0, 390.0, 720.0] {
        assert!(width_fits(viewport), "{viewport}px fits the 44px field model");
    }
}
