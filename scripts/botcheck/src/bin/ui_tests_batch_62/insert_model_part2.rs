use super::*;

impl InsertHub {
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

    pub(super) fn render_grid(&mut self) {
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
