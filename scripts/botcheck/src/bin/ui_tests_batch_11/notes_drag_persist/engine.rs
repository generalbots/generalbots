#[derive(Clone)]
struct DragState {
    card_index: usize,
    key: String,
    origin_x: f64,
    origin_y: f64,
    start_x: f64,
    start_y: f64,
    last_x: f64,
    last_y: f64,
    width: f64,
    height: f64,
}

pub struct NotesEngine {
    pub store: HashMap<String, String>,
    pub board: Board,
    pub cards: Vec<Card>,
    pub undo: Vec<Value>,
    pub now: u64,
    pub list_view: bool,
    drag: Option<DragState>,
}

impl NotesEngine {
    pub fn new() -> Self {
        Self {
            store: HashMap::new(),
            board: Board::new_fixture(),
            cards: Vec::new(),
            undo: Vec::new(),
            now: 1_700_000_000_000,
            list_view: false,
            drag: None,
        }
    }
    pub fn read_local(&self) -> Vec<Note> {
        let raw = match self.store.get(KEY) {
            Some(raw) => raw,
            None => return Vec::new(),
        };
        let parsed: Value = match serde_json::from_str(raw) {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        parsed
            .as_array()
            .map(|items| items.iter().filter_map(Note::from_json).collect())
            .unwrap_or_default()
    }
    pub fn write_local(&mut self, notes: &[Note]) {
        let array: Vec<Value> = notes.iter().map(Note::to_json).collect();
        if let Ok(raw) = serde_json::to_string(&Value::Array(array)) {
            self.store.insert(KEY.to_string(), raw);
        }
    }
    pub fn record_notes(&self) -> Vec<Note> {
        self.read_local()
    }
    fn note_at(&self, key: &str) -> Option<Note> {
        self.read_local()
            .into_iter()
            .find(|note| note.key() == key)
    }
    pub fn add(&mut self, text: &str) -> u64 {
        let clean = text.to_string();
        let pick = "#fef3c7".to_string();
        let local = self.read_local();
        let slot = free_slot(&self.board, &self.cards, &local, None);
        let newest = local
            .iter()
            .map(|note| note.ts)
            .max()
            .unwrap_or(0);
        let ts = self.now.max(newest + 1);
        let (x, y) = match slot {
            Some((x, y)) => (Some(x), Some(y)),
            None => (None, None),
        };
        let note = Note {
            text: clean,
            color: pick,
            ts,
            pending: true,
            x,
            y,
        };
        let mut items = local;
        items.insert(0, note);
        self.write_local(&items);
        self.render();
        ts
    }
    pub fn render(&mut self) {
        let all = self.read_local();
        if all.is_empty() {
            self.board.style_position.clear();
            self.board.style_min_height.clear();
            self.board.inner_html.clear();
            self.cards.clear();
            return;
        }
        let placement = layout(&self.board, &self.cards, &all);
        let positioned = !self.list_view;
        self.board.style_position = if positioned {
            "relative".to_string()
        } else {
            String::new()
        };
        self.board.style_min_height = if positioned {
            format!("{}px", placement.height)
        } else {
            String::new()
        };
        let mut order = HashMap::new();
        for (index, note) in all.iter().enumerate() {
            order.insert(note.key(), index);
        }
        let mut html = String::new();
        for (index, note) in all.iter().enumerate() {
            let key = note.key();
            let slot = placement
                .positions
                .get(&key)
                .copied()
                .or_else(|| match (note.x, note.y) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                });
            let rank = order.get(&key).copied().unwrap_or(index);
            let z_index = 10 + (all.len() - rank);
            let pos_style = match slot {
                Some((x, y)) if !self.list_view => format!(
                    "position:absolute;left:{}px;top:{}px;width:220px;z-index:{};cursor:grab;",
                    fmt_num(x),
                    fmt_num(y),
                    z_index
                ),
                _ => String::new(),
            };
            let escaped_text = note
                .text
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            html.push_str(&format!(
                "<div class=\"note-card\" style=\"background:{};{}\" data-key=\"{}\" data-ts=\"{}\" data-z=\"{}\">\
                 <textarea data-key=\"{}\" data-gb-field=\"text\">{}</textarea>\
                 <div class=\"note-card-footer\"></div></div>",
                note.color, pos_style, key, note.ts, z_index, key, escaped_text
            ));
        }
        self.board.inner_html = html;
        self.cards = parse_cards(&self.board.inner_html);
    }
    pub fn move_note(&mut self, key: &str, x: f64, y: f64) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let nx = 0.0_f64.max(js_round(x));
        let ny = 0.0_f64.max(js_round(y));
        let mut items = self.read_local();
        let index = match items.iter().position(|note| note.key() == key) {
            Some(index) => index,
            None => return false,
        };
        items[index].x = Some(nx);
        items[index].y = Some(ny);
        self.write_local(&items);
        self.render();
        true
    }
    fn target_boxes(&self, dragged: usize) -> Vec<Boxt> {
        let mut boxes = Vec::new();
        for (index, card) in self.cards.iter().enumerate() {
            if index == dragged {
                continue;
            }
            let rect = card.rect();
            if rect.w == 0.0 || rect.h == 0.0 {
                continue;
            }
            boxes.push(Boxt {
                x: rect.x + self.board.scroll_left,
                y: rect.y + self.board.scroll_top,
                w: rect.w,
                h: rect.h,
            });
        }
        boxes
    }
    pub fn card_pointerdown(&mut self, index: usize, client_x: f64, client_y: f64) {
        let card = match self.cards.get(index) {
            Some(card) => card.clone(),
            None => return,
        };
        let key = card.key.clone();
        let note = match self.note_at(&key) {
            Some(note) => note,
            None => return,
        };
        let rect = card.rect();
        let (width, height) = (rect.w, rect.h);
        let origin_x = note.x.unwrap_or_else(|| clamp(rect.x + self.board.scroll_left));
        let origin_y = note.y.unwrap_or_else(|| clamp(rect.y + self.board.scroll_top));
        self.board.style_position = "relative".to_string();
        self.board.style_min_height = "600px".to_string();
        if let Some(stored) = self.cards.get_mut(index) {
            stored.style_position = "absolute".to_string();
            stored.style_left = format!("{}px", fmt_num(origin_x));
            stored.style_top = format!("{}px", fmt_num(origin_y));
            stored.style_width = format!("{}px", fmt_num(width));
            stored.style_z_index = "var(--z-dropdown)".to_string();
            stored.style_cursor = "grabbing".to_string();
        }
        self.drag = Some(DragState {
            card_index: index,
            key,
            origin_x,
            origin_y,
            start_x: client_x,
            start_y: client_y,
            last_x: origin_x,
            last_y: origin_y,
            width,
            height,
        });
    }
    pub fn card_pointermove(&mut self, index: usize, client_x: f64, client_y: f64) {
        let drag = match self.drag.clone() {
            Some(drag) if drag.card_index == index => drag,
            _ => return,
        };
        let raw_x = clamp(drag.origin_x + (client_x - drag.start_x));
        let raw_y = clamp(drag.origin_y + (client_y - drag.start_y));
        let bounds = self.board.bounds();
        let targets = self.target_boxes(index);
        let (snapped_x, snapped_y, _, _) = snap_for(
            raw_x,
            raw_y,
            drag.width,
            drag.height,
            &targets,
            Some(bounds),
        );
        if let Some(stored) = self.drag.as_mut() {
            stored.last_x = snapped_x;
            stored.last_y = snapped_y;
        }
        if let Some(stored) = self.cards.get_mut(index) {
            stored.style_left = format!("{}px", fmt_num(snapped_x));
            stored.style_top = format!("{}px", fmt_num(snapped_y));
        }
    }
    pub fn card_pointerup(&mut self, index: usize) {
        let drag = match self.drag.take() {
            Some(drag) if drag.card_index == index => drag,
            Some(other) => {
                self.drag = Some(other);
                return;
            }
            None => return,
        };
        if (drag.last_x - drag.origin_x).abs() < 1.0 && (drag.last_y - drag.origin_y).abs() < 1.0 {
            return;
        }
        if !self.move_note(&drag.key, drag.last_x, drag.last_y) {
            return;
        }
        self.undo.push(json!({
            "kind": "move",
            "key": drag.key,
            "before": {"x": drag.origin_x, "y": drag.origin_y},
            "after": {"x": drag.last_x, "y": drag.last_y},
        }));
    }
}

impl Default for NotesEngine {
    fn default() -> Self {
        Self::new()
    }
}
