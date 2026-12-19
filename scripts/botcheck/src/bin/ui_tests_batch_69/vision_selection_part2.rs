use super::*;

impl SelectionController {
    pub fn new() -> Self {
        let mut inputs = BTreeMap::new();
        for field in ["left", "top", "width", "height"] {
            inputs.insert(field.to_string(), String::new());
        }
        Self {
            enabled: false,
            region: None,
            valid: false,
            controls_hidden: true,
            read_disabled: true,
            reset_disabled: true,
            layer_hidden: true,
            status_text: String::new(),
            status_tone: None,
            inputs,
            read_calls: Vec::new(),
            events: Vec::new(),
            drag: None,
            drag_origin: None,
        }
    }

    fn update_status(&mut self) {
        match self.region {
            None => {
                self.status_text.clear();
                self.status_tone = None;
            }
            Some(_) if !self.valid => {
                self.status_text = "The area must stay inside the image and be at least 1% wide and tall.".to_string();
                self.status_tone = Some("danger".to_string());
            }
            Some(region) => {
                self.status_text = format!(
                    "Area: {}% × {}% at {}%, {}%",
                    percent(region.width),
                    percent(region.height),
                    percent(region.left),
                    percent(region.top)
                );
                self.status_tone = None;
            }
        }
    }

    fn update_bounds(&mut self) {
        for field in ["left", "top", "width", "height"] {
            let value = match self.region {
                Some(region) => {
                    let raw = match field {
                        "left" => region.left,
                        "top" => region.top,
                        "width" => region.width,
                        _ => region.height,
                    };
                    percent(raw).to_string()
                }
                None => String::new(),
            };
            self.inputs.insert(field.to_string(), value);
        }
    }

    fn update_buttons(&mut self) {
        let has_region = self.region.is_some();
        self.read_disabled = !(self.enabled && has_region && self.valid);
        self.reset_disabled = !has_region;
    }

    fn render(&mut self) {
        self.layer_hidden = self.region.is_none();
        self.update_status();
        self.update_bounds();
        self.update_buttons();
    }

    fn set_region(&mut self, raw: Option<Region>, source: Option<&str>, silent: bool) -> Option<Region> {
        self.region = normalize_region(raw);
        self.valid = valid_region(self.region);
        self.render();
        let current = self.region;
        if !silent {
            self.events.push(ChangeEvent {
                region: current,
                valid: self.valid,
                signature: signature(self.region),
                source: source.map(|s| s.to_string()),
            });
        }
        current
    }

    pub fn enable(&mut self) {
        self.enabled = true;
        self.controls_hidden = false;
        self.render();
    }

    pub fn choose(&mut self) {
        if self.region.is_none() {
            self.set_region(Some(DEFAULT_REGION), Some("choose"), false);
        } else {
            self.render();
        }
    }

    fn cancel(&mut self) {
        if self.drag.is_some() {
            self.drag = None;
            self.set_region(self.drag_origin, Some("cancel"), false);
            return;
        }
        self.reset(Some("cancel"));
    }

    fn reset(&mut self, source: Option<&str>) {
        self.drag = None;
        self.set_region(None, source, false);
    }

    pub fn click_reset(&mut self) {
        self.reset(Some("reset"));
    }

    pub fn read_click(&mut self) {
        match self.region {
            None => {
                self.status_text = "Choose an area before reading it.".to_string();
            }
            Some(region) => {
                if !self.valid {
                    self.update_status();
                } else {
                    self.read_calls.push(region);
                }
            }
        }
    }

    pub fn keydown(&mut self, key: &str, alt: bool, shift: bool) {
        if !self.enabled {
            return;
        }
        if key == "Escape" {
            self.cancel();
            return;
        }
        let step = if shift { 0.1 } else { 0.01 };
        let mut dx = 0.0;
        let mut dy = 0.0;
        match key {
            "ArrowLeft" => dx = -step,
            "ArrowRight" => dx = step,
            "ArrowUp" => dy = -step,
            "ArrowDown" => dy = step,
            _ => return,
        }
        let region = match self.region {
            Some(value) => value,
            None => DEFAULT_REGION,
        };
        if alt {
            let next = Region {
                left: region.left,
                top: region.top,
                width: clamp(region.width + dx, MIN_EDGE, 1.0 - region.left),
                height: clamp(region.height + dy, MIN_EDGE, 1.0 - region.top),
            };
            self.set_region(Some(next), Some("keyboard"), false);
        } else {
            let next = Region {
                left: clamp(region.left + dx, 0.0, 1.0 - region.width),
                top: clamp(region.top + dy, 0.0, 1.0 - region.height),
                width: region.width,
                height: region.height,
            };
            self.set_region(Some(next), Some("keyboard"), false);
        }
    }

    fn ratio(&self, x: f64, y: f64) -> (f64, f64) {
        (clamp(x / 200.0, 0.0, 1.0), clamp(y / 100.0, 0.0, 1.0))
    }

    pub fn pointer_down_stage(&mut self, x: f64, y: f64, handle: Option<&str>) {
        if !self.enabled {
            return;
        }
        let (anchor_x, anchor_y) = self.ratio(x, y);
        self.drag_origin = self.region;
        let drag = match handle {
            Some(name) => Drag {
                kind: "resize".to_string(),
                anchor_x,
                anchor_y,
                handle: name.to_string(),
                grab_x: 0.0,
                grab_y: 0.0,
            },
            None => Drag {
                kind: "draw".to_string(),
                anchor_x,
                anchor_y,
                handle: String::new(),
                grab_x: 0.0,
                grab_y: 0.0,
            },
        };
        self.drag = Some(drag);
    }

    pub fn pointer_move(&mut self, x: f64, y: f64) {
        if !self.enabled {
            return;
        }
        let drag = match self.drag.clone() {
            Some(value) => value,
            None => return,
        };
        let (point_x, point_y) = self.ratio(x, y);
        if drag.kind == "draw" {
            let region = region_from_points(drag.anchor_x, drag.anchor_y, point_x, point_y);
            self.set_region(region, Some("pointer"), false);
            return;
        }
        if drag.kind == "resize" {
            if let Some(origin) = self.drag_origin {
                let region = resized(&drag.handle, origin, point_x, point_y);
                self.set_region(Some(region), Some("pointer"), false);
            }
            return;
        }
        if let Some(origin) = self.drag_origin {
            let next = Region {
                left: clamp(point_x - drag.grab_x, 0.0, 1.0 - origin.width),
                top: clamp(point_y - drag.grab_y, 0.0, 1.0 - origin.height),
                width: origin.width,
                height: origin.height,
            };
            self.set_region(Some(next), Some("pointer"), false);
        }
    }

    pub fn pointer_up(&mut self) {
        self.drag = None;
    }

    pub fn set_bound(&mut self, field: &str, value: &str) {
        self.inputs.insert(field.to_string(), value.to_string());
        let mut values = Region {
            left: 0.0,
            top: 0.0,
            width: 0.0,
            height: 0.0,
        };
        let mut missing = false;
        for name in ["left", "top", "width", "height"] {
            let raw = match self.inputs.get(name) {
                Some(text) => text.replace(',', "."),
                None => String::new(),
            };
            let parsed = match raw.parse::<f64>() {
                Ok(number) if number.is_finite() => NumberValue { valid: true, value: number / 100.0 },
                _ => NumberValue { valid: false, value: 0.0 },
            };
            if !parsed.valid {
                missing = true;
            }
            match name {
                "left" => values.left = parsed.value,
                "top" => values.top = parsed.value,
                "width" => values.width = parsed.value,
                _ => values.height = parsed.value,
            }
        }
        if missing {
            self.valid = false;
            self.update_status();
            self.update_buttons();
            return;
        }
        self.set_region(Some(values), Some("bounds"), false);
    }

    pub fn signature(&self) -> String {
        signature(self.region)
    }
}

struct NumberValue {
    valid: bool,
    value: f64,
}
