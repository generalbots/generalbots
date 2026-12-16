use super::insert_catalog::{
    category_status_key, catalog, empty_status_key, find_in_catalog, items_for_category, key_token,
    search_all, starter_items, InsertItem,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Card {
    pub item_id: String,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct DragPayload {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Debug)]
pub struct FetchCall {
    pub url: String,
    pub body: Value,
}

pub struct InsertHub {
    pub catalog: Vec<InsertItem>,
    pub dialog: Option<()>,
    pub category: String,
    pub query: String,
    pub selected_id: Option<String>,
    pub insert_disabled: bool,
    pub preview_children: usize,
    pub preview_has_caption: bool,
    pub options_children: usize,
    pub shell_has_fields: bool,
    pub cards: Vec<Card>,
    pub grid_has_empty: bool,
    pub grid_has_retry: bool,
    pub status: String,
    pub fetch_calls: Vec<FetchCall>,
    pub drag_payload: Option<DragPayload>,
    pub reuse_items: Vec<InsertItem>,
    pub reuse_status: String,
    pub reuse_error: String,
    pub reuse_request: Option<usize>,
    next_request_id: usize,
    cascade: usize,
    uid: usize,
    deck_id: String,
    slide_index: i32,
}

impl InsertHub {
    pub fn new() -> Self {
        Self {
            catalog: catalog(),
            dialog: None,
            category: "recent".to_string(),
            query: String::new(),
            selected_id: None,
            insert_disabled: true,
            preview_children: 0,
            preview_has_caption: false,
            options_children: 0,
            shell_has_fields: false,
            cards: Vec::new(),
            grid_has_empty: false,
            grid_has_retry: false,
            status: String::new(),
            fetch_calls: Vec::new(),
            drag_payload: None,
            reuse_items: Vec::new(),
            reuse_status: "idle".to_string(),
            reuse_error: String::new(),
            reuse_request: None,
            next_request_id: 1,
            cascade: 0,
            uid: 0,
            deck_id: "<deck>".to_string(),
            slide_index: 0,
        }
    }

    pub fn reset_for_test(&mut self) {
        self.close();
        self.category = "recent".to_string();
        self.query.clear();
        self.selected_id = None;
        self.reuse_items.clear();
        self.reuse_status = "idle".to_string();
        self.reuse_error.clear();
        self.reuse_request = None;
        self.dialog = None;
        self.drag_payload = None;
        self.fetch_calls.clear();
        self.cards.clear();
        self.insert_disabled = true;
        self.preview_children = 0;
        self.preview_has_caption = false;
        self.options_children = 0;
        self.shell_has_fields = false;
        self.grid_has_empty = false;
        self.grid_has_retry = false;
        self.status.clear();
        self.cascade = 0;
        self.uid = 0;
        self.next_request_id = 1;
    }

    pub fn reset_reuse(&mut self) {
        self.reuse_items.clear();
        self.reuse_request = None;
        self.reuse_status = "idle".to_string();
        self.reuse_error.clear();
    }

    pub fn open(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        self.reset_reuse();
        self.category = "recent".to_string();
        self.query.clear();
        self.selected_id = None;
        self.drag_payload = None;
        self.insert_disabled = true;
        self.preview_children = 0;
        self.preview_has_caption = false;
        self.options_children = 0;
        self.shell_has_fields = false;
        self.dialog = Some(());
        self.render_grid();
        self.status = key_token("slides-insert-status-ready");
    }

    pub fn close(&mut self) {
        self.reset_reuse();
        self.dialog = None;
        self.drag_payload = None;
    }

    fn reuse_matches(&self, query: &str) -> Vec<InsertItem> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return self.reuse_items.clone();
        }
        self.reuse_items
            .iter()
            .filter(|item| {
                let haystack = format!(
                    "{} {} {}",
                    item.fallback, item.keywords, item.label_suffix
                )
                .to_lowercase();
                haystack.contains(&needle)
            })
            .cloned()
            .collect()
    }

    pub fn items(&self) -> Vec<InsertItem> {
        if !self.query.trim().is_empty() {
            let results = search_all(&self.catalog, &self.query);
            if self.reuse_status == "ready" && !self.reuse_items.is_empty() {
                let reuse = self.reuse_matches(&self.query);
                if !reuse.is_empty() {
                    let mut combined = reuse;
                    combined.extend(results);
                    return combined;
                }
            }
            return results;
        }
        if self.category == "reuse" {
            return self.reuse_matches("");
        }
        let items = items_for_category(&self.catalog, &self.category, "");
        if self.category == "recent" && items.is_empty() {
            return starter_items(&self.catalog);
        }
        items
    }

    pub fn find_item(&self, id: &str) -> Option<InsertItem> {
        if id.starts_with("reuse-") {
            return self
                .reuse_items
                .iter()
                .find(|item| item.id == id)
                .cloned();
        }
        find_in_catalog(&self.catalog, id)
    }

    fn listed_item(items: &[InsertItem], id: &str) -> Option<InsertItem> {
        items.iter().find(|item| item.id == id).cloned()
    }

    pub fn visible_item(&self, items: &[InsertItem]) -> Option<InsertItem> {
        match self.selected_id.as_deref() {
            Some(id) => Self::listed_item(items, id),
            None => None,
        }
    }

    fn mark_selected(&mut self, id: Option<&str>) {
        for card in &mut self.cards {
            card.selected = Some(card.item_id.as_str()) == id;
        }
    }

    fn reset_media(&mut self) {
        self.preview_children = 0;
        self.preview_has_caption = false;
        self.insert_disabled = true;
    }

    fn clear_selection(&mut self) {
        self.reset_media();
        self.selected_id = None;
        self.mark_selected(None);
        self.options_children = 0;
        self.shell_has_fields = false;
    }

    fn render_options(&mut self, item: &InsertItem) {
        let count = item.options.len();
        let is_layout = item.kind == "layout" || item.layout.is_some();
        if is_layout {
            self.options_children = count + 1;
        } else if count == 0 {
            self.options_children = 1;
        } else {
            self.options_children = count;
        }
        self.shell_has_fields = count > 0 || is_layout;
    }

    fn render_preview(&mut self, item: &InsertItem) {
        self.preview_children = 1;
        self.preview_has_caption = item.kind == "text" || item.kind == "reuse";
    }

    fn validation(&self, item: &InsertItem) -> Option<&'static str> {
        if item.kind == "table" {
            Some("slides-insert-table-invalid")
        } else {
            None
        }
    }

    fn is_selection_ready(&self, item: &InsertItem) -> bool {
        if self.validation(item).is_some() {
            return false;
        }
        matches!(item.media_source.as_deref(), None | Some(""))
    }

    fn sync_insert_state(&mut self, item: &InsertItem) -> bool {
        let ready = self.is_selection_ready(item);
        self.insert_disabled = !ready;
        ready
    }

    pub fn select(&mut self, id: &str) {
        let Some(item) = self.find_item(id) else {
            return;
        };
        self.reset_media();
        self.selected_id = Some(id.to_string());
        self.mark_selected(Some(id));
        self.render_options(&item);
        self.render_preview(&item);
        let ready = self.sync_insert_state(&item);
        if ready {
            self.status = key_token("slides-insert-status-selected");
        }
    }

    pub fn set_category(&mut self, id: &str) {
        let changed = id != self.category;
        self.category = id.to_string();
        if changed {
            self.clear_selection();
            if id == "reuse" {
                self.ensure_reuse();
            }
            let key = category_status_key(&self.category, &self.reuse_status);
            self.status = key_token(key);
        }
        self.render_grid();
    }

    pub fn ensure_reuse(&mut self) -> Option<usize> {
        if self.reuse_status != "idle" {
            return None;
        }
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        self.reuse_request = Some(request_id);
        self.reuse_status = "loading".to_string();
        self.reuse_error.clear();
        self.fetch_calls.push(FetchCall {
            url: format!("/api/slides/load?id={}", self.deck_id),
            body: Value::Null,
        });
        Some(request_id)
    }

    pub fn finish_reuse_error(&mut self, request_id: usize, message: &str) {
        if self.reuse_request != Some(request_id) {
            return;
        }
        self.reuse_request = None;
        self.reuse_status = "error".to_string();
        self.reuse_error = message.to_string();
        if self.category == "reuse" {
            let key = category_status_key(&self.category, &self.reuse_status);
            self.status = key_token(key);
            self.render_grid();
        }
    }

    pub fn finish_reuse_success(&mut self, request_id: usize, items: Vec<InsertItem>) {
        if self.reuse_request != Some(request_id) {
            return;
        }
        self.reuse_request = None;
        self.reuse_items = items;
        self.reuse_status = if self.reuse_items.is_empty() {
            "empty".to_string()
        } else {
            "ready".to_string()
        };
        self.reuse_error.clear();
        if self.category == "reuse" {
            let key = category_status_key(&self.category, &self.reuse_status);
            self.status = key_token(key);
            self.render_grid();
        }
    }

    pub fn retry_reuse(&mut self) -> Option<usize> {
        if self.reuse_request.is_some() {
            return None;
        }
        self.reuse_status = "idle".to_string();
        self.reuse_error.clear();
        let request = self.ensure_reuse();
        let key = category_status_key(&self.category, &self.reuse_status);
        self.status = key_token(key);
        self.render_grid();
        request
    }

    fn render_reuse_state(&mut self) {
        if self.reuse_status == "loading" {
            self.grid_has_empty = true;
        } else if self.reuse_status != "error" {
            self.grid_has_empty = true;
        } else {
            self.grid_has_retry = true;
            self.grid_has_empty = true;
        }
    }

    fn reconcile_selection(&mut self, items: &[InsertItem]) {
        let clear_drag = match &self.drag_payload {
            Some(drag) => {
                drag.kind == "insert" && Self::listed_item(items, &drag.id).is_none()
            }
            None => false,
        };
        if clear_drag {
            self.drag_payload = None;
        }
        if let Some(selected) = self.selected_id.clone() {
            if self.visible_item(items).is_some() {
                self.mark_selected(Some(&selected));
                return;
            }
            self.clear_selection();
        }
        if items.is_empty() {
            let key = empty_status_key(&self.category, &self.query);
            self.status = key_token(key);
        } else {
            self.status = key_token("slides-insert-status-ready");
        }
    }

    fn render_grid(&mut self) {
        self.cards.clear();
        self.grid_has_empty = false;
        self.grid_has_retry = false;
        let trimmed = self.query.trim().to_string();
        if trimmed.is_empty() && self.category == "reuse" && self.reuse_status != "ready" {
            self.render_reuse_state();
            return;
        }
        let items = self.items();
        if items.is_empty() {
            self.grid_has_empty = true;
        }
        self.cards = items
            .iter()
            .map(|item| Card {
                item_id: item.id.clone(),
                selected: false,
            })
            .collect();
        self.reconcile_selection(&items);
    }

    pub fn search_input(&mut self, value: &str) {
        self.query = value.to_string();
        self.render_grid();
    }

    pub fn card_index(&self, id: &str) -> Option<usize> {
        self.cards.iter().position(|card| card.item_id == id)
    }

    pub fn card_ids_join(&self) -> String {
        self.cards
            .iter()
            .map(|card| card.item_id.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn selected_cards_join(&self) -> String {
        self.cards
            .iter()
            .filter(|card| card.selected)
            .map(|card| card.item_id.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn click_card(&mut self, card_index: usize) {
        let Some(card) = self.cards.get(card_index) else {
            return;
        };
        let id = card.item_id.clone();
        self.select(&id);
    }

    pub fn on_card_key(&mut self, card_index: usize, key: &str) {
        let Some(card) = self.cards.get(card_index) else {
            return;
        };
        let id = card.item_id.clone();
        if key == "Enter" || key == " " {
            self.select(&id);
        }
    }

    pub fn drag_start(&mut self, id: &str) {
        if self.find_item(id).is_some() {
            self.drag_payload = Some(DragPayload {
                kind: "insert".to_string(),
                id: id.to_string(),
            });
        }
    }

    pub fn drop_on_canvas(&mut self, x: f64, y: f64) {
        let Some(drag) = self.drag_payload.clone() else {
            return;
        };
        if drag.kind != "insert" {
            return;
        }
        let Some(item) = self.find_item(&drag.id) else {
            return;
        };
        self.drag_payload = None;
        if self.dialog.is_some() {
            self.close();
        }
        self.place(&item, &BTreeMap::new(), Some((x, y)));
    }

    fn option_values(&self, item: &InsertItem) -> BTreeMap<String, String> {
        let mut values = BTreeMap::new();
        for option in &item.options {
            values.insert(option.clone(), String::new());
        }
        values
    }

    fn type_of(item: &InsertItem) -> &'static str {
        match item.kind.as_str() {
            "image" => "image",
            "video" => "video",
            "chart" => "chart",
            "table" => "table",
            "shape" | "diagram" => "shape",
            _ => "text",
        }
    }

    fn new_id(&mut self) -> String {
        self.uid += 1;
        format!("<uid{}>", self.uid)
    }

    fn point(&mut self, at: Option<(f64, f64)>) -> (f64, f64) {
        if let Some((x, y)) = at {
            return (x.round(), y.round());
        }
        let n = self.cascade % 8;
        self.cascade = (self.cascade + 1) % 8;
        let x = ((960.0 - 200.0) / 2.0 - 40.0 + n as f64 * 16.0)
            .round()
            .max(0.0);
        let y = ((540.0 - 120.0) / 2.0 - 30.0 + n as f64 * 14.0)
            .round()
            .max(0.0);
        (x, y)
    }

    fn place(
        &mut self,
        item: &InsertItem,
        options: &BTreeMap<String, String>,
        at: Option<(f64, f64)>,
    ) -> Value {
        let (point_x, point_y) = self.point(at);
        let element_id = self.new_id();
        let mut payload = Map::new();
        let number = |value: f64| -> Value {
            if value.fract() == 0.0 {
                Value::from(value as i64)
            } else {
                Value::from(value)
            }
        };
        payload.insert("presentation_id".to_string(), json!(self.deck_id));
        payload.insert("slide_index".to_string(), json!(self.slide_index));
        payload.insert(
            "slide_id".to_string(),
            json!(self.slide_index.to_string()),
        );
        payload.insert("element_id".to_string(), json!(element_id));
        payload.insert(
            "element_type".to_string(),
            json!(Self::type_of(item)),
        );
        payload.insert("x".to_string(), number(point_x));
        payload.insert("y".to_string(), number(point_y));
        payload.insert("width".to_string(), json!(200));
        payload.insert("height".to_string(), json!(120));
        payload.insert("rotation".to_string(), json!(0));
        let mut text = String::new();
        match item.kind.as_str() {
            "text" | "shape" => {
                if let Some(value) = options.get("text") {
                    text = value.clone();
                }
            }
            _ => {}
        }
        if !text.is_empty() || item.kind == "text" {
            payload.insert("text".to_string(), json!(text));
        }
        if let Some(size) = item.font_size {
            payload.insert("font_size".to_string(), json!(size));
        }
        if let Some(weight) = &item.weight {
            payload.insert("font_weight".to_string(), json!(weight));
        }
        if let Some(shape_type) = &item.shape_type {
            payload.insert("shape_type".to_string(), json!(shape_type));
        }
        if item.kind == "shape" || item.kind == "diagram" || item.kind == "icon" {
            payload.insert("fill".to_string(), json!(""));
            payload.insert("color".to_string(), json!("var(--id-surface-solid)"));
        }
        let body = Value::Object(payload);
        self.fetch_calls.push(FetchCall {
            url: "/api/slides/element/add".to_string(),
            body: body.clone(),
        });
        body
    }

    pub fn insert_click(&mut self) {
        self.do_insert();
    }

    pub fn do_insert(&mut self) {
        let items = self.items();
        let Some(item) = self.visible_item(&items) else {
            self.status = key_token("slides-insert-status-ready");
            return;
        };
        if !self.sync_insert_state(&item) {
            if self.validation(&item).is_none() {
                self.status = key_token("slides-insert-status-ready");
            }
            return;
        }
        let options = self.option_values(&item);
        if item.kind == "table" {
            self.status = key_token("slides-insert-table-invalid");
            return;
        }
        self.insert_disabled = true;
        self.status = key_token("slides-insert-status-inserting");
        let dialog_at_start = self.dialog.is_some();
        self.place(&item, &options, None);
        if dialog_at_start && self.dialog.is_some() {
            self.close();
        }
    }

    pub fn insert_fetch_calls(&self) -> Vec<&FetchCall> {
        self.fetch_calls
            .iter()
            .filter(|call| call.url == "/api/slides/element/add")
            .collect()
    }

    pub fn deck_load_calls(&self) -> Vec<&FetchCall> {
        self.fetch_calls
            .iter()
            .filter(|call| call.url.starts_with("/api/slides/load"))
            .collect()
    }
}
