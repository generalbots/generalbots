use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct Thumb {
    key: String,
    data_index: usize,
    active: bool,
    aria_current: bool,
    selected: bool,
}

#[derive(Clone, Debug)]
struct Pointer {
    x: f64,
    y: f64,
    moved: bool,
    modifier: bool,
}

struct FilmstripModel {
    thumbs: Vec<Thumb>,
    selected: Vec<String>,
    anchor: Option<String>,
    current_key: String,
    previous_order: Option<Vec<String>>,
    bar_hidden: bool,
    live: String,
    nav_calls: Vec<usize>,
    reorder_requests: Vec<(String, Value)>,
    save_disabled: bool,
    undo_disabled: bool,
    suppress_click: bool,
    pointer: Option<Pointer>,
    drag_moved: bool,
}

impl FilmstripModel {
    fn new(count: usize) -> Self {
        let mut thumbs = Vec::new();
        for i in 0..count {
            thumbs.push(Thumb {
                key: format!("slide-{i}"),
                data_index: i,
                active: i == 0,
                aria_current: i == 0,
                selected: false,
            });
        }
        Self {
            thumbs,
            selected: Vec::new(),
            anchor: None,
            current_key: "slide-0".to_string(),
            previous_order: None,
            bar_hidden: true,
            live: String::new(),
            nav_calls: Vec::new(),
            reorder_requests: Vec::new(),
            save_disabled: true,
            undo_disabled: true,
            suppress_click: false,
            pointer: None,
            drag_moved: false,
        }
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.thumbs.iter().position(|thumb| thumb.key == key)
    }

    fn sync_marks(&mut self) {
        for thumb in &mut self.thumbs {
            thumb.selected = self.selected.contains(&thumb.key);
        }
        let visible = self.selected.len() > 1 || self.previous_order.is_some();
        self.bar_hidden = !visible;
        if self.previous_order.is_some() {
            self.save_disabled = false;
            self.undo_disabled = false;
        }
    }

    fn select_toggle(&mut self, key: &str, additive: bool, range: bool) {
        let Some(target_pos) = self.position(key) else {
            return;
        };
        if range {
            let from_key = self
                .anchor
                .clone()
                .or_else(|| Some(self.current_key.clone()))
                .unwrap_or_else(|| key.to_string());
            let Some(from_pos) = self.position(&from_key) else {
                return;
            };
            self.anchor = Some(from_key);
            let low = from_pos.min(target_pos);
            let high = from_pos.max(target_pos);
            self.selected = self.thumbs[low..=high]
                .iter()
                .map(|thumb| thumb.key.clone())
                .collect();
        } else if additive {
            if let Some(at) = self.selected.iter().position(|item| item == key) {
                self.selected.remove(at);
            } else {
                self.selected.push(key.to_string());
            }
            self.anchor = Some(key.to_string());
        } else {
            self.selected = vec![key.to_string()];
            self.anchor = Some(key.to_string());
        }
        self.sync_marks();
    }

    fn pointer_down(&mut self, key: &str, ctrl: bool, shift: bool, x: f64, y: f64) {
        if self.position(key).is_none() {
            return;
        }
        self.suppress_click = false;
        if ctrl || shift {
            self.pointer = Some(Pointer {
                x,
                y,
                moved: false,
                modifier: true,
            });
            self.select_toggle(key, ctrl, shift);
        } else {
            self.pointer = Some(Pointer {
                x,
                y,
                moved: false,
                modifier: false,
            });
        }
    }

    fn pointer_move(&mut self, x: f64, y: f64) {
        let Some(pointer) = &mut self.pointer else {
            return;
        };
        if pointer.modifier {
            return;
        }
        let dx = x - pointer.x;
        let dy = y - pointer.y;
        if dx * dx + dy * dy > 36.0 {
            pointer.moved = true;
            self.suppress_click = true;
            self.drag_moved = true;
        }
    }

    fn pointer_up(&mut self) {
        if let Some(pointer) = self.pointer.take() {
            if pointer.moved {
                self.suppress_click = true;
            }
        }
    }

    fn navigate(&mut self, key: &str) {
        let Some(position) = self.position(key) else {
            return;
        };
        let target = self.thumbs[position].data_index;
        self.nav_calls.push(target);
        for thumb in &mut self.thumbs {
            thumb.active = thumb.key == key;
            thumb.aria_current = thumb.key == key;
        }
        self.current_key = key.to_string();
        self.live = format!("Slide {} / {}", position + 1, self.thumbs.len());
    }

    fn click(&mut self, key: &str) {
        if self.suppress_click {
            self.suppress_click = false;
            return;
        }
        self.navigate(key);
    }

    fn escape(&mut self) {
        if !self.selected.is_empty() || self.anchor.is_some() {
            self.selected.clear();
            self.anchor = None;
            for thumb in &mut self.thumbs {
                thumb.selected = false;
            }
            self.live.clear();
            self.sync_marks();
        }
    }

    fn selected_count_label(&self) -> String {
        if self.selected.is_empty() {
            String::new()
        } else {
            format!("{} slides selected", self.selected.len())
        }
    }

    fn order_keys(&self) -> Vec<String> {
        self.thumbs.iter().map(|thumb| thumb.key.clone()).collect()
    }

    fn move_block(&mut self, mode: &str) {
        let mut block: Vec<String> = self
            .selected
            .iter()
            .filter(|key| self.position(key).is_some())
            .cloned()
            .collect();
        block.sort_by_key(|key| self.position(key));
        if block.is_empty() {
            return;
        }
        let all = self.order_keys();
        let first = self.position(&block[0]);
        let last = block.last().and_then(|key| self.position(key));
        let (Some(first_pos), Some(last_pos)) = (first, last) else {
            return;
        };
        let target: Option<(String, bool)> = if mode == "before" {
            (0..first_pos)
                .rev()
                .find(|pos| !block.contains(&all[*pos]))
                .map(|pos| (all[pos].clone(), false))
        } else {
            ((last_pos + 1)..all.len())
                .find(|pos| !block.contains(&all[*pos]))
                .map(|pos| (all[pos].clone(), true))
        };
        let Some((target_key, after)) = target else {
            return;
        };
        let before = self.order_keys();
        let mut remaining: Vec<Thumb> = self
            .thumbs
            .iter()
            .filter(|thumb| !block.contains(&thumb.key))
            .cloned()
            .collect();
        let at = remaining
            .iter()
            .position(|thumb| thumb.key == target_key)
            .unwrap_or(remaining.len());
        let insert_at = if after { at + 1 } else { at };
        let mut moving: Vec<Thumb> = self
            .thumbs
            .iter()
            .filter(|thumb| block.contains(&thumb.key))
            .cloned()
            .collect();
        moving.sort_by_key(|thumb| block.iter().position(|key| *key == thumb.key));
        for (offset, thumb) in moving.into_iter().enumerate() {
            remaining.insert(insert_at + offset, thumb);
        }
        self.thumbs = remaining;
        if self.order_keys() != before && self.previous_order.is_none() {
            self.previous_order = Some(before);
        }
        self.sync_marks();
    }

    fn save(&mut self) -> bool {
        if self.previous_order.is_none() {
            return false;
        }
        let slide_order: Vec<usize> = self.thumbs.iter().map(|thumb| thumb.data_index).collect();
        self.reorder_requests.push((
            "/api/slides/slide/reorder".to_string(),
            json!({ "presentation_id": "deck-4199", "slide_order": slide_order }),
        ));
        self.previous_order = None;
        self.save_disabled = true;
        self.undo_disabled = true;
        self.sync_marks();
        true
    }

    fn key_down(&mut self, key: &str, event_key: &str, ctrl: bool, shift: bool) {
        let Some(at) = self.position(key) else {
            return;
        };
        if event_key == "Escape" {
            self.escape();
            return;
        }
        if ctrl && (event_key == "Enter" || event_key == " ") {
            self.select_toggle(key, true, false);
            self.live = format!("{} slides selected", self.selected.len());
            return;
        }
        let to = match event_key {
            "ArrowUp" | "ArrowLeft" => at.saturating_sub(1),
            "ArrowDown" | "ArrowRight" => (at + 1).min(self.thumbs.len() - 1),
            "Home" => 0,
            "End" => self.thumbs.len() - 1,
            "Enter" | " " => {
                self.navigate(key);
                return;
            }
            _ => return,
        };
        if to == at {
            return;
        }
        let next_key = self.thumbs[to].key.clone();
        if shift {
            if self.anchor.is_none() {
                self.anchor = Some(self.current_key.clone());
            }
            self.select_toggle(&next_key, false, true);
            return;
        }
        self.navigate(&next_key);
    }
}

#[test]
fn slides_filmstrip_runtime_click_selection_reorder_and_keyboard() {
    let mut world = FilmstripModel::new(5);
    assert!(world.thumbs[0].active, "initial active thumb follows canvas");
    assert!(world.bar_hidden, "reorder bar starts hidden");
    world.pointer_down("slide-3", false, false, 12.0, 12.0);
    world.pointer_up();
    assert!(world.nav_calls.is_empty(), "pointerdown/up alone does not navigate");
    world.click("slide-3");
    assert_eq!(world.nav_calls, vec![3], "one click issues one navigation");
    assert!(world.selected.is_empty(), "navigation creates no bulk selection");
    assert!(world.bar_hidden, "navigation does not show reorder controls");
    assert!(world.previous_order.is_none(), "navigation records no pending order");
    assert!(!world.thumbs[0].active && world.thumbs[3].active);
    assert!(world.thumbs[3].aria_current, "current slide is announced semantically");
    assert_eq!(world.live, "Slide 4 / 5", "live region announces position");

    let mut select = FilmstripModel::new(5);
    select.pointer_down("slide-1", true, false, 10.0, 10.0);
    select.pointer_up();
    assert_eq!(select.selected.len(), 1, "ctrl-click toggles one thumb");
    assert!(select.nav_calls.is_empty(), "ctrl-click does not navigate");
    assert!(select.bar_hidden, "single selection does not show reorder controls");
    select.pointer_down("slide-3", true, false, 10.0, 10.0);
    select.pointer_up();
    assert_eq!(select.selected.len(), 2, "second ctrl-click adds to selection");
    assert!(select.thumbs[1].selected && select.thumbs[3].selected);
    assert!(!select.bar_hidden, "multi-selection shows action bar");
    assert_eq!(select.selected_count_label(), "2 slides selected");
    assert!(select.save_disabled, "Save order disabled before any order change");
    assert!(select.undo_disabled, "Undo disabled before any order change");
    select.pointer_down("slide-0", false, true, 10.0, 10.0);
    select.pointer_up();
    assert_eq!(select.selected.len(), 4, "shift-click selects range from anchor");
    select.pointer_down("slide-1", true, false, 10.0, 10.0);
    select.pointer_up();
    assert_eq!(select.selected.len(), 3, "ctrl-click removes selected thumb");
    select.key_down("slide-0", "Escape", false, false);
    assert!(select.selected.is_empty(), "Escape clears bulk selection");
    assert!(!select.thumbs[1].selected && !select.thumbs[3].selected);
    assert!(select.bar_hidden, "clearing selection hides bar");
    assert!(select.nav_calls.is_empty() && select.reorder_requests.is_empty());

    select.pointer_down("slide-1", true, false, 10.0, 10.0);
    select.pointer_up();
    select.pointer_down("slide-3", true, false, 10.0, 10.0);
    select.pointer_up();
    select.move_block("before");
    assert!(select.previous_order.is_some(), "moving block records pending order");
    assert!(!select.save_disabled, "Save order enables after real move");
    assert_eq!(
        select.order_keys().join(","),
        "slide-1,slide-3,slide-0,slide-2,slide-4",
        "block moved before first slide"
    );
    assert!(select.save(), "Save posts reorder request");
    assert_eq!(select.reorder_requests.len(), 1);
    assert_eq!(select.reorder_requests[0].0, "/api/slides/slide/reorder");
    assert_eq!(
        select.reorder_requests[0].1["slide_order"],
        json!([1, 3, 0, 2, 4]),
        "payload keeps original indices in new order"
    );
    assert!(select.save_disabled, "Save disables again after saving");
    assert!(select.nav_calls.is_empty(), "reordering does not navigate canvas");

    let mut drag = FilmstripModel::new(5);
    drag.pointer_down("slide-2", false, false, 10.0, 10.0);
    drag.pointer_move(40.0, 10.0);
    assert!(drag.drag_moved, "pointer movement past threshold marks drag");
    drag.pointer_up();
    drag.click("slide-2");
    assert!(drag.nav_calls.is_empty(), "drag gesture does not trigger navigation");
    assert!(drag.selected.is_empty(), "drag leaves no selection");
    drag.pointer_down("slide-2", false, false, 20.0, 20.0);
    drag.pointer_up();
    drag.click("slide-2");
    assert_eq!(drag.nav_calls, vec![2], "next simple tap navigates normally");

    let mut keys = FilmstripModel::new(5);
    keys.key_down("slide-0", "ArrowDown", false, false);
    assert_eq!(keys.nav_calls, vec![1], "ArrowDown navigates once");
    assert!(keys.thumbs[1].active, "keyboard navigation updates current thumb");
    assert_eq!(keys.live, "Slide 2 / 5");
    keys.key_down("slide-1", "End", false, false);
    assert_eq!(keys.nav_calls, vec![1, 4], "End jumps to last slide");
    keys.key_down("slide-4", "Home", false, false);
    assert_eq!(keys.nav_calls, vec![1, 4, 0], "Home jumps to first slide");
    keys.key_down("slide-0", "End", false, true);
    assert_eq!(keys.selected.len(), 5, "Shift+End selects range from anchor");
    assert_eq!(keys.nav_calls.len(), 3, "range selection does not navigate");
    keys.key_down("slide-4", "Enter", true, false);
    assert_eq!(keys.selected.len(), 4, "Ctrl+Enter toggles one thumb");
    keys.key_down("slide-4", "Escape", false, false);
    assert!(keys.selected.is_empty() && keys.bar_hidden);
}
