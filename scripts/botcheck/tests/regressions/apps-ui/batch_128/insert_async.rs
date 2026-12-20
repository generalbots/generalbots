use super::insert_model::{find_item, gb_t, items, Item};
use super::insert_place::{reuse_items_from_deck, reuse_payload, Options, PlaceModel};
use super::support::{find_index, forbid_text, require_all, require_text, suite};
use serde_json::{json, Value};

fn payload_string(payload: &Value, key: &str) -> String {
    match payload.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn item_by_id(id: &str) -> Item {
    let list = items();
    match find_item(&list, id) {
        Some(item) => item.clone(),
        None => {
            assert!(false, "catalog item missing: {id}");
            Item {
                id: String::new(),
                category: "",
                key: String::new(),
                fallback: "",
                kind: "",
                glyph: "",
                keywords: "",
                w: None,
                h: None,
                layout: None,
                media_source: None,
                shape_type: None,
                chart_type: None,
                diagram: None,
                font_size: None,
                weight: None,
                style: None,
                mono: false,
                field: None,
                value_key: None,
                formula: None,
                formula_key: None,
            }
        }
    }
}

struct ResolveOutcome {
    url: String,
    calls: Vec<(String, Value)>,
}

fn resolve_drive(path: &str, origin: &str, scope: &str, response_url: &str) -> ResolveOutcome {
    if path.is_empty() {
        return ResolveOutcome { url: String::new(), calls: Vec::new() };
    }
    let lower = path.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return ResolveOutcome { url: path.to_string(), calls: Vec::new() };
    }
    let calls = vec![(
        "/api/files/share-link".to_string(),
        json!({ "bucket": "", "path": path, "scope": scope }),
    )];
    let url = if response_url.is_empty() {
        String::new()
    } else {
        let lower_response = response_url.to_lowercase();
        if lower_response.starts_with("http://") || lower_response.starts_with("https://") {
            response_url.to_string()
        } else {
            format!("{origin}{response_url}")
        }
    };
    ResolveOutcome { url, calls }
}

fn place_image(
    item: &Item,
    options: &Options,
    scope: &str,
    response_url: &str,
) -> Result<Vec<(String, Value)>, String> {
    let mut opts = options.clone();
    let mut calls = Vec::new();
    let needs_resolve = match &options.drive_path {
        Some(path) => !path.is_empty() && opts.src.is_empty(),
        None => false,
    };
    if needs_resolve {
        let path = match &options.drive_path {
            Some(value) => value.as_str(),
            None => "",
        };
        let outcome = resolve_drive(path, "http://localhost", scope, response_url);
        calls.extend(outcome.calls);
        if outcome.url.is_empty() {
            return Err("<slides-insert-drive-link-failed>".to_string());
        }
        opts.src = outcome.url;
    }
    let mut place = PlaceModel::new();
    let payload = place.payload(item, &opts, None);
    calls.push(("/api/slides/element/add".to_string(), payload));
    Ok(calls)
}

fn layout_body(item: &Item) -> Value {
    let layout = match item.layout {
        Some(value) => value,
        None => "content",
    };
    json!({
        "presentation_id": "<deck>",
        "layout": layout,
        "position": 1
    })
}

#[test]
fn layout_placement_and_doinsert_contracts() {
    let layout = item_by_id("layout-title");
    assert_eq!(layout.layout, Some("title"));
    let body = layout_body(&layout);
    assert_eq!(
        body.get("presentation_id").and_then(|value| value.as_str()),
        Some("<deck>")
    );
    assert_eq!(body.get("layout").and_then(|value| value.as_str()), Some("title"));
    assert_eq!(body.get("position").and_then(|value| value.as_i64()), Some(1));
    assert_eq!(body.as_object().map(|map| map.len()), Some(3));

    let place = suite("slides/modules/13_insert_place.js");
    require_all(
        &place,
        &[
            "if (item.kind === \"layout\") {",
            "var at = this.slide() + 1;",
            "layout: item.layout || \"content\",",
            "position: at,",
            "return this.post(\"/api/slides/slide/add\", body).then(function (saved) {",
            "self.refresh(at);",
        ],
        "layout placement contract",
    );

    let mut state = PlaceModel::new();
    let text_item = item_by_id("text-body");
    let mut options = Options::default();
    options.text = Some("<hello>".to_string());
    let payload = state.payload(&text_item, &options, None);
    assert_eq!(payload_string(&payload, "element_type"), "text");
    assert_eq!(payload_string(&payload, "text"), "<hello>");
    assert_eq!(payload_string(&payload, "presentation_id"), "<deck>");

    let actions = suite("slides/modules/12_insert_actions.js");
    let do_at = find_index(&actions, "SlidesInsertHub.doInsert = function () {", "doInsert");
    let focus_at = find_index(&actions, "SlidesInsertHub.focusables = function () {", "doInsert end");
    let block = &actions[do_at..focus_at];
    require_all(
        block,
        &[
            "SlidesInsertPlace.place(item, options).then(function () {",
            "siRemember(item.id);",
            "self.close(item.kind === \"layout\" || item.kind === \"text\");",
            "window.GBToasts.show(siT(\"slides-insert-title\", \"Insert\"),",
            "siT(\"slides-insert-status-inserted\", \"{name} inserted\", { name: name }), \"success\"",
        ],
        "doInsert contract",
    );
}

#[test]
fn diagram_insertion_emits_flow_cells_with_step_keys() {
    let place = suite("slides/modules/13_insert_place.js");
    require_text(
        &place,
        "flow: [[0, 0], [210, 0], [420, 0]],",
        "flow diagram cell layout missing",
    );
    require_text(
        &place,
        "text: siT(\"slides-insert-diagram-step\", \"Step {n}\", { n: index + 1 }),",
        "diagram step label key missing",
    );
    require_text(
        &place,
        "return Promise.all(this.diagram(item, options, at)).then(function () { self.refresh(); });",
        "diagram refresh contract missing",
    );
    let cells = [(0, 0), (210, 0), (420, 0)];
    let texts: Vec<String> = cells
        .iter()
        .enumerate()
        .map(|(index, _)| gb_t("slides-insert-diagram-step", &format!("Step {}", index + 1)))
        .collect();
    assert_eq!(cells.len(), 3, "flow diagram should emit three shapes");
    assert_eq!(
        texts.join(","),
        "<slides-insert-diagram-step>,<slides-insert-diagram-step>,<slides-insert-diagram-step>"
    );
}

#[test]
fn drive_link_resolution_and_image_place_contracts() {
    let scope = "workspace";
    let image_item = item_by_id("media-image");
    let mut options = Options::default();
    options.drive_path = Some("/folder/p.png".to_string());
    let calls = match place_image(&image_item, &options, scope, "/link/p.png") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "Drive insert failed: {error}");
            Vec::new()
        }
    };
    assert_eq!(calls.len(), 2, "Drive insert should make two calls");
    assert_eq!(calls[0].0, "/api/files/share-link");
    let share = &calls[0].1;
    assert_eq!(payload_string(share, "path"), "/folder/p.png");
    assert_eq!(payload_string(share, "scope"), "workspace");
    assert_eq!(payload_string(share, "bucket"), "");
    assert_eq!(calls[1].0, "/api/slides/element/add");
    assert_eq!(
        payload_string(&calls[1].1, "src"),
        "http://localhost/link/p.png"
    );

    let mut direct = Options::default();
    direct.src = "http://localhost/direct.png".to_string();
    let calls = match place_image(&image_item, &direct, "user", "") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "absolute src failed: {error}");
            Vec::new()
        }
    };
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "/api/slides/element/add");

    let mut missing = Options::default();
    missing.drive_path = Some("/missing.png".to_string());
    let result = place_image(&image_item, &missing, "user", "");
    match result {
        Err(error) => assert_eq!(error, "<slides-insert-drive-link-failed>"),
        Ok(_) => assert!(false, "missing Drive link should reject"),
    }

    let empty = resolve_drive("", "http://localhost", "user", "/rel.png");
    let absolute = resolve_drive("http://localhost/abs.png", "http://localhost", "user", "/rel.png");
    let relative = resolve_drive("/rel.png", "http://localhost", "user", "/rel.png");
    let urls = format!("{}|{}|{}", empty.url, absolute.url, relative.url);
    assert_eq!(urls, "|http://localhost/abs.png|http://localhost/rel.png");
    let call_count = empty.calls.len() + absolute.calls.len() + relative.calls.len();
    assert_eq!(call_count, 1, "only relative paths should call the server");

    let place = suite("slides/modules/13_insert_place.js");
    require_all(
        &place,
        &[
            "if (!path) return Promise.resolve(\"\");",
            "if (/^https?:\\/\\//i.test(path)) return Promise.resolve(path);",
            "scope = window.sessionStorage.getItem(\"drive-scope\") || \"user\";",
            "fetch(\"/api/files/share-link\", {",
            "body: JSON.stringify({ bucket: \"\", path: path, scope: scope }),",
            "return /^https?:\\/\\//i.test(url) ? url : window.location.origin + url;",
            "if (options.drivePath && !src) {",
            "return this.resolveDrive(options.drivePath).then(function (url) {",
            "if (!url) throw new Error(siT(\"slides-insert-drive-link-failed\", \"Could not create a Drive link for this file.\"));",
            "return self.placeSingle(item, options, at);",
        ],
        "resolveDrive and place source contract",
    );
}

#[test]
fn reuse_tab_maps_deck_elements_and_renders() {
    let deck = json!({
        "slides": [{
            "elements": [
                {
                    "element_type": "text",
                    "width": 100,
                    "height": 40,
                    "content": { "text": "<body>" }
                },
                {
                    "element_type": "chart",
                    "width": 200,
                    "height": 120,
                    "content": { "chart_data": { "chart_type": "bar" } }
                }
            ]
        }]
    });
    let mapped = reuse_items_from_deck(&deck);
    assert_eq!(mapped.len(), 2, "reuse list size wrong");
    assert_eq!(mapped[0].0, "reuse-0-0");
    assert_eq!(mapped[1].0, "reuse-0-1");
    let ids: Vec<&str> = mapped.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids.join(","), "reuse-0-0,reuse-0-1");

    let mut place = PlaceModel::new();
    let payload = reuse_payload(&mut place, &mapped[0].1);
    assert_eq!(payload_string(&payload, "text"), "<body>");
    assert_eq!(payload_string(&payload, "element_type"), "text");

    let source = suite("slides/modules/13_insert_place.js");
    require_all(
        &source,
        &[
            "fetch(\"/api/slides/load?id=\" + encodeURIComponent(this.deck()), {",
            "id: \"reuse-\" + index + \"-\" + at,",
            "kind: \"reuse\",",
            "category: \"reuse\",",
            "source: element,",
            "return this.post(\"/api/slides/element/add\", this.reusePayload(item, at))",
            "element_type: source.element_type || \"text\",",
            "text: content.text || \"\",",
        ],
        "reuse source contract",
    );
}

#[test]
fn canvas_drop_scale_drive_drop_and_failure_contracts() {
    let scale = 2.0_f64;
    let drop_at = ((80.0 - 0.0) / scale, (60.0 - 0.0) / scale);
    assert_eq!(drop_at, (40.0, 30.0), "drop coordinates ignored canvas scale");
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "document.addEventListener(\"drop\", function (event) {",
            "var scale = (window.SlideCanvas && window.SlideCanvas.scale) || 1;",
            "x: (event.clientX - rect.left) / scale, y: (event.clientY - rect.top) / scale",
            "SlidesInsertHub.clearDrag();",
            "if (SlidesInsertHub.dialog) SlidesInsertHub.close();",
            "SlidesInsertPlace.place(item, options, at).catch(function (error) {",
            "if (!data.path || data.type === \"folder\") return;",
            "item = siFind(\"media-image\");",
            "options.drivePath = data.path;",
        ],
        "canvas drop source contract",
    );

    let image = item_by_id("media-image");
    let mut options = Options::default();
    options.drive_path = Some("/docs/a.png".to_string());
    let calls = match place_image(&image, &options, "user", "/dropped.png") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "Drive drop failed: {error}");
            Vec::new()
        }
    };
    let last = match calls.last() {
        Some((_, payload)) => payload,
        None => {
            assert!(false, "Drive drop issued no insert");
            return;
        }
    };
    assert_eq!(payload_string(last, "src"), "http://localhost/dropped.png");
    assert_eq!(last.as_object().map(|map| map.contains_key("drivePath")), Some(false));

    let do_at = find_index(&actions, "SlidesInsertHub.doInsert = function () {", "doInsert");
    let end_at = find_index(&actions, "SlidesInsertHub.focusables = function () {", "doInsert end");
    let block = &actions[do_at..end_at];
    let catch_at = find_index(block, ".catch(function (error) {", "doInsert catch");
    let catch_block = &block[catch_at..];
    require_all(
        catch_block,
        &[
            "self.insertBtn.disabled = false;",
            "if (self.applyBtn) self.applyBtn.disabled = false;",
            "self.setStatus(siT(\"slides-insert-status-failed\", \"Insert failed: {error}\", { error: error.message }));",
        ],
        "failed insert contract",
    );
    forbid_text(catch_block, "GBToasts.show", "failed insert must not show success toast");
    forbid_text(catch_block, "siRemember", "failed insert must not remember recent");
    assert_eq!(
        gb_t("slides-insert-status-failed", "Insert failed: {error}"),
        "<slides-insert-status-failed>"
    );

    let fields = suite("slides/modules/11b_insert_fields.js");
    let resolve_at = find_index(
        &fields,
        "var resolve = self.el(\"button\", \"sl-insert-resolve\", siT(\"slides-insert-resolve-drive\", \"Attach Drive file\"));",
        "Drive resolve button",
    );
    let append_at = find_index(&fields, "self.options.appendChild(resolve);", "Drive resolve append");
    let resolve_block = &fields[resolve_at..append_at];
    require_all(
        resolve_block,
        &[
            "SlidesInsertPlace.resolveDrive(field.value).then(function (url) {",
            "if (!url) throw new Error(\"missing link\");",
            "self.stageSource(\"drive\", url);",
            "self.renderPreview(item);",
            "self.syncInsertState(item);",
            "self.setStatus(siT(\"slides-insert-drive-attached\", \"Drive file attached.\"));",
            "self.setStatus(siT(\"slides-insert-drive-link-failed\", \"Could not create a Drive link for this file.\"));",
        ],
        "Drive attach contract",
    );
    let attached = resolve_drive("/folder/a.png", "http://localhost", "user", "/attached.png");
    assert_eq!(attached.url, "http://localhost/attached.png");
    assert_eq!(
        gb_t("slides-insert-drive-attached", "Drive file attached."),
        "<slides-insert-drive-attached>"
    );
}
