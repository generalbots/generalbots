use super::insert_model::{find_item, items, Item};
use super::insert_place::{Options, PlaceModel};
use super::support::{forbid_text, read, require_all, require_text, suite};
use serde_json::Value;

#[derive(Clone, Debug)]
struct Transfer {
    types: Vec<String>,
    data: Vec<(String, String)>,
    throw_get: bool,
}

impl Transfer {
    fn new(types: &[&str]) -> Transfer {
        Transfer {
            types: types.iter().map(|value| value.to_string()).collect(),
            data: Vec::new(),
            throw_get: false,
        }
    }

    fn with_data(mut self, name: &str, value: &str) -> Transfer {
        self.data.push((name.to_string(), value.to_string()));
        self
    }

    fn throw_get(mut self) -> Transfer {
        self.throw_get = true;
        self
    }
}

#[derive(Clone, Debug)]
enum DragPayload {
    Insert(String),
    Drive(String),
}

#[derive(Clone, Debug, Default)]
struct Resolved {
    insert: String,
    drive: String,
    text: String,
}

fn transfer_types(transfer: Option<&Transfer>) -> Vec<String> {
    let transfer = match transfer {
        Some(value) => value,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for item in &transfer.types {
        if !item.is_empty() {
            out.push(item.to_lowercase());
        }
    }
    out
}

fn transfer_has_type(transfer: Option<&Transfer>, name: &str) -> bool {
    let wanted = name.to_lowercase();
    transfer_types(transfer).iter().any(|item| item == &wanted)
}

fn transfer_data(transfer: Option<&Transfer>, name: &str) -> String {
    let transfer = match transfer {
        Some(value) => value,
        None => return String::new(),
    };
    if transfer.throw_get {
        return String::new();
    }
    for (key, value) in &transfer.data {
        if key == name {
            return value.clone();
        }
    }
    String::new()
}

fn drop_payload(transfer: Option<&Transfer>, drag: Option<&DragPayload>) -> Resolved {
    let mut raw_insert = transfer_data(transfer, "application/x-slides-insert");
    let mut raw_drive = transfer_data(transfer, "application/x-gb-drive-file");
    let raw_text = transfer_data(transfer, "text/plain");
    let mut text = String::new();
    if raw_insert.is_empty() && raw_drive.is_empty() && !raw_text.is_empty() {
        if let Some(rest) = raw_text.strip_prefix("slides-insert:") {
            raw_insert = rest.to_string();
        } else {
            match serde_json::from_str::<Value>(&raw_text) {
                Ok(Value::Object(map)) => {
                    if let Some(Value::String(value)) = map.get("slidesInsert") {
                        raw_insert = value.clone();
                    } else if map.get("path").is_some() {
                        raw_drive = raw_text.clone();
                    }
                }
                _ => text = raw_text.clone(),
            }
        }
    }
    if raw_insert.is_empty() && raw_drive.is_empty() && text.is_empty() {
        if let Some(payload) = drag {
            match payload {
                DragPayload::Insert(id) => raw_insert = id.clone(),
                DragPayload::Drive(data) => raw_drive = data.clone(),
            }
        }
    }
    Resolved { insert: raw_insert, drive: raw_drive, text }
}

enum DropAction {
    Insert(String),
    Drive(String),
    Text(String),
}

fn drop_action(resolved: &Resolved, list: &[Item]) -> Option<DropAction> {
    if !resolved.insert.is_empty() {
        return match find_item(list, &resolved.insert) {
            Some(item) => Some(DropAction::Insert(item.id.clone())),
            None => None,
        };
    }
    if !resolved.drive.is_empty() {
        let parsed: Value = match serde_json::from_str(&resolved.drive) {
            Ok(value) => value,
            Err(_) => return None,
        };
        let path = match parsed.get("path").and_then(|value| value.as_str()) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => return None,
        };
        if parsed.get("type").and_then(|value| value.as_str()) == Some("folder") {
            return None;
        }
        return Some(DropAction::Drive(path));
    }
    if !resolved.text.is_empty() {
        return Some(DropAction::Text(resolved.text.clone()));
    }
    None
}

fn dragstart_values(id: &str) -> (String, String, DragPayload) {
    (
        id.to_string(),
        format!("slides-insert:{id}"),
        DragPayload::Insert(id.to_string()),
    )
}

#[test]
fn domstringlist_drag_and_transfer_normalizer_source_contracts() {
    let transfer = Transfer::new(&["application/x-slides-insert"]);
    let types = transfer_types(Some(&transfer));
    assert_eq!(types, vec!["application/x-slides-insert".to_string()]);
    let accepted = transfer_has_type(Some(&transfer), "application/x-slides-insert")
        || transfer_has_type(Some(&transfer), "application/x-gb-drive-file")
        || transfer_has_type(Some(&transfer), "text/plain");
    assert!(accepted, "a DOMStringList drag was not accepted");
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "SlidesInsertHub.transferTypes = function (transfer) {",
            "var types = transfer && transfer.types;",
            "if (typeof types.length === \"number\") {",
            "for (var i = 0; i < types.length; i += 1) {",
            "SlidesInsertHub.hasTransferType = function (transfer, name) {",
            "transfer.dropEffect = \"copy\";",
            "SlidesInsertHub.rememberDrag = function (payload) {",
            "this._dragPayload = payload || null;",
            "SlidesInsertHub.clearDrag = function () {",
            "this._dragPayload = null;",
            "SlidesInsertHub.dropPayload = function (transfer) {",
            "try {",
            "return String(transfer.getData(name) || \"\");",
            "} catch (e) {",
            "return \"\";",
        ],
        "transfer normalizer contract",
    );
    forbid_text(
        &actions,
        "event.dataTransfer.types.indexOf",
        "drop handler must not trust types.indexOf",
    );
}

#[test]
fn stripped_mime_falls_back_to_dragstart_cache() {
    let (custom, fallback, drag) = dragstart_values("shape-star");
    assert_eq!(custom, "shape-star");
    assert_eq!(fallback, "slides-insert:shape-star");
    let transfer = Transfer::new(&[]).throw_get();
    let resolved = drop_payload(Some(&transfer), Some(&drag));
    let action = drop_action(&resolved, &items());
    match action {
        Some(DropAction::Insert(id)) => assert_eq!(id, "shape-star", "cached drag payload lost"),
        _ => assert!(false, "cached drag payload was lost"),
    }
    assert!(resolved.drive.is_empty() && resolved.text.is_empty());
    // Dropping clears the cache.
    let cleared = drop_payload(Some(&transfer), None);
    assert!(cleared.insert.is_empty());
    let drive_drag = DragPayload::Drive("{\"path\":\"/a.png\"}".to_string());
    let drive_resolved = drop_payload(None, Some(&drive_drag));
    assert_eq!(drive_resolved.drive, "{\"path\":\"/a.png\"}");

    let dialog = suite("slides/modules/11_insert_dialog.js");
    require_all(
        &dialog,
        &[
            "event.dataTransfer.setData(\"application/x-slides-insert\", item.id);",
            "try { event.dataTransfer.setData(\"text/plain\", \"slides-insert:\" + item.id); } catch (e) {   }",
            "event.dataTransfer.effectAllowed = \"copy\";",
            "self.rememberDrag({ kind: \"insert\", id: item.id });",
        ],
        "dragstart cache contract",
    );
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "if (!rawInsert && !rawDrive && !text && this._dragPayload) {",
            "if (this._dragPayload.kind === \"insert\") rawInsert = this._dragPayload.id || \"\";",
            "if (SlidesInsertHub.dialog) SlidesInsertHub.close();",
        ],
        "drop fallback and close contract",
    );
}

#[test]
fn text_plain_variants_resolve_to_catalog_items() {
    let list = items();
    let insert = Transfer::new(&["text/plain"])
        .with_data("text/plain", "slides-insert:chart-pie");
    let resolved = drop_payload(Some(&insert), None);
    assert_eq!(resolved.insert, "chart-pie");
    match drop_action(&resolved, &list) {
        Some(DropAction::Insert(id)) => {
            let item = match find_item(&list, &id) {
                Some(found) => found,
                None => {
                    assert!(false, "chart item missing");
                    return;
                }
            };
            assert_eq!(item.kind, "chart", "wrong catalog item selected");
        }
        _ => assert!(false, "text/plain insert id ignored"),
    }

    let drive = Transfer::new(&["text/plain"])
        .with_data("text/plain", "{\"path\":\"/docs/a.png\"}");
    let resolved = drop_payload(Some(&drive), None);
    match drop_action(&resolved, &list) {
        Some(DropAction::Drive(path)) => {
            let image = match find_item(&list, "media-image") {
                Some(found) => found.clone(),
                None => {
                    assert!(false, "media-image missing");
                    return;
                }
            };
            let mut options = Options::default();
            options.drive_path = Some(path.clone());
            let mut place = PlaceModel::new();
            let payload = place.payload(&image, &options, None);
            assert_eq!(options.drive_path.as_deref(), Some("/docs/a.png"));
            assert_eq!(
                payload.get("width").and_then(|value| value.as_f64()),
                Some(420.0)
            );
        }
        _ => assert!(false, "Drive drop did not choose image insert"),
    }

    let plain = Transfer::new(&["text/plain"])
        .with_data("text/plain", "Pasted from another window");
    let resolved = drop_payload(Some(&plain), None);
    match drop_action(&resolved, &list) {
        Some(DropAction::Text(text)) => {
            assert_eq!(text, "Pasted from another window");
            let body = match find_item(&list, "text-body") {
                Some(found) => found.clone(),
                None => {
                    assert!(false, "text-body missing");
                    return;
                }
            };
            let mut options = Options::default();
            options.text = Some(text);
            let mut place = PlaceModel::new();
            let payload = place.payload(&body, &options, None);
            match payload.get("text").and_then(|value| value.as_str()) {
                Some(value) => assert_eq!(value, "Pasted from another window"),
                None => assert!(false, "dropped text lost in payload"),
            }
        }
        _ => assert!(false, "plain text did not become text insert"),
    }
}

#[test]
fn folder_drive_drop_is_ignored() {
    let list = items();
    let transfer = Transfer::new(&["application/x-gb-drive-file"]).with_data(
        "application/x-gb-drive-file",
        "{\"path\":\"/docs\",\"type\":\"folder\"}",
    );
    let resolved = drop_payload(Some(&transfer), None);
    assert!(drop_action(&resolved, &list).is_none(), "folder drop should be ignored");
    let actions = suite("slides/modules/12_insert_actions.js");
    require_text(
        &actions,
        "if (!data.path || data.type === \"folder\") return;",
        "folder drop guard",
    );
}

#[test]
fn legacy_forms_and_server_insert_route_contracts() {
    let forms = read("botserver/crates/botslides/src/ui_fragments/toolbar/element_forms.rs");
    require_text(&forms, "/suite/slides/forms/insert-apply", "legacy forms insert route");
    forbid_text(&forms, "/api/slides/element/add", "legacy forms must not post JSON API");
    require_text(&forms, "hx-target=\"#slides-content\"", "legacy insert swaps slide");
    forbid_text(&forms, "afterSlideInsert", "legacy insert must not depend on JS hook");
    let routes = read("botserver/crates/botslides/src/ui_fragments/mod.rs");
    require_text(&routes, "/suite/slides/forms/insert-apply", "server insert route registered");
    let handler = read("botserver/crates/botslides/src/ui_fragments/legacy_insert.rs");
    require_all(
        &handler,
        &[
            "serde_json::from_slice",
            "percent_decode",
            "split_once('=')",
            "handle_add_element",
            "hx-swap-oob",
            "load_or_blank",
        ],
        "legacy insert handler path",
    );
}

#[test]
fn drop_handler_normalizes_transfer_without_indexof() {
    let actions = suite("slides/modules/12_insert_actions.js");
    require_all(
        &actions,
        &[
            "SlidesInsertHub.transferTypes = function (transfer) {",
            "SlidesInsertHub.dropPayload = function (transfer) {",
            "_dragPayload",
            "SlidesInsertHub.transferData = function (transfer, name) {",
        ],
        "drop normalizer surface",
    );
    forbid_text(
        &actions,
        "event.dataTransfer.types.indexOf",
        "drop handler still assumes types is Array",
    );
}
