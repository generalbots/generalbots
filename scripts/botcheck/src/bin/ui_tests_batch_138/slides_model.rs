use super::support::slide_fit_zoom;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GestureEffect {
    pub prevent_default: usize,
    pub stop_propagation: usize,
}

#[derive(Clone, Copy, Debug)]
struct SlidePointer {
    id: u32,
    x: f64,
    y: f64,
}

pub(crate) struct SlideRuntime {
    pub(crate) scroll_present: bool,
    pub(crate) canvas_present: bool,
    pub(crate) scroll_left: f64,
    pub(crate) scroll_top: f64,
    pub(crate) client_width: f64,
    client_height: f64,
    pub(crate) user_zoom: f64,
    pub(crate) zoom: Option<f64>,
    pub(crate) slide_canvas_scale: Option<f64>,
    timers: Vec<u32>,
    pub(crate) delays: Vec<u32>,
    pointers: Vec<SlidePointer>,
    multi: bool,
    last_mid: Option<(f64, f64)>,
    last_dist: f64,
    pub(crate) window_dispatched: Vec<(String, bool)>,
    pub(crate) window_listener: bool,
    pub(crate) window_seen: usize,
}

impl SlideRuntime {
    pub(crate) fn new(
        scroll_present: bool,
        canvas_present: bool,
        client_width: f64,
        slide_canvas: Option<f64>,
    ) -> Self {
        Self {
            scroll_present,
            canvas_present,
            scroll_left: 0.0,
            scroll_top: 0.0,
            client_width,
            client_height: 0.0,
            user_zoom: 1.0,
            zoom: None,
            slide_canvas_scale: slide_canvas,
            timers: Vec::new(),
            delays: Vec::new(),
            pointers: Vec::new(),
            multi: false,
            last_mid: None,
            last_dist: 0.0,
            window_dispatched: Vec::new(),
            window_listener: false,
            window_seen: 0,
        }
    }

    fn push_timer(&mut self, delay: u32) {
        self.timers.push(delay);
        self.delays.push(delay);
    }

    pub(crate) fn schedule_fit_300(&mut self) {
        self.push_timer(300);
    }

    pub(crate) fn fit(&mut self) {
        if !self.scroll_present || !self.canvas_present {
            self.push_timer(200);
            return;
        }
        let s = slide_fit_zoom(self.client_width, self.client_height, self.user_zoom);
        self.zoom = Some(s);
        if self.slide_canvas_scale.is_some() {
            self.slide_canvas_scale = Some(s);
        }
    }

    pub(crate) fn flush_one(&mut self) {
        if self.timers.is_empty() {
            return;
        }
        self.timers.remove(0);
        self.fit();
    }

    pub(crate) fn flush_timers(&mut self) {
        let mut count = 0usize;
        while !self.timers.is_empty() && count < 50 {
            self.flush_one();
            count += 1;
        }
    }

    pub(crate) fn zoom_now(&self, label: &str) -> f64 {
        match self.zoom {
            Some(value) => value,
            None => {
                assert!(false, "{label}: canvas zoom not set");
                0.0
            }
        }
    }

    pub(crate) fn scale_now(&self, label: &str) -> f64 {
        match self.slide_canvas_scale {
            Some(value) => value,
            None => {
                assert!(false, "{label}: SlideCanvas scale not set");
                0.0
            }
        }
    }

    fn points(&self) -> Vec<(f64, f64)> {
        self.pointers
            .iter()
            .take(2)
            .map(|pointer| (pointer.x, pointer.y))
            .collect()
    }

    fn midpoint_distance(&self) -> Option<((f64, f64), f64)> {
        let points = self.points();
        if points.len() < 2 {
            return None;
        }
        let (x0, y0) = points[0];
        let (x1, y1) = points[1];
        let mid = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let dist = ((x0 - x1).powi(2) + (y0 - y1).powi(2)).sqrt();
        Some((mid, dist))
    }

    pub(crate) fn pointer_down(
        &mut self,
        pointer_type: &str,
        id: u32,
        x: f64,
        y: f64,
        on_canvas: bool,
    ) -> GestureEffect {
        let mut effect = GestureEffect::default();
        if pointer_type != "touch" || !on_canvas {
            return effect;
        }
        if let Some(pos) = self.pointers.iter().position(|pointer| pointer.id == id) {
            self.pointers[pos] = SlidePointer { id, x, y };
        } else {
            self.pointers.push(SlidePointer { id, x, y });
        }
        if self.pointers.len() == 2 {
            self.multi = true;
            self.window_dispatched.push(("pointerup".to_string(), true));
            if self.window_listener {
                self.window_seen += 1;
            }
            if let Some((mid, dist)) = self.midpoint_distance() {
                self.last_mid = Some(mid);
                self.last_dist = dist;
            }
            effect.stop_propagation = 1;
        } else if self.multi {
            effect.stop_propagation = 1;
        }
        effect
    }

    pub(crate) fn pointer_move(
        &mut self,
        pointer_type: &str,
        id: u32,
        x: f64,
        y: f64,
    ) -> (GestureEffect, Option<f64>) {
        let mut effect = GestureEffect::default();
        if pointer_type != "touch" {
            return (effect, None);
        }
        let pos = match self.pointers.iter().position(|pointer| pointer.id == id) {
            Some(pos) => pos,
            None => return (effect, None),
        };
        self.pointers[pos].x = x;
        self.pointers[pos].y = y;
        if !self.multi || self.pointers.len() < 2 || !self.scroll_present {
            return (effect, None);
        }
        effect.prevent_default = 1;
        let (mid, dist) = match self.midpoint_distance() {
            Some(value) => value,
            None => return (effect, None),
        };
        if let Some(last_mid) = self.last_mid {
            self.scroll_left -= mid.0 - last_mid.0;
            self.scroll_top -= mid.1 - last_mid.1;
        }
        let mut zoom_out = None;
        if self.last_dist > 0.0 {
            let ratio = dist / self.last_dist;
            self.user_zoom = f64::max(0.5, f64::min(3.0, self.user_zoom * ratio));
            self.fit();
            zoom_out = self.zoom;
        }
        self.last_mid = Some(mid);
        self.last_dist = dist;
        (effect, zoom_out)
    }

    pub(crate) fn pointer_end(&mut self, id: u32) {
        if let Some(pos) = self.pointers.iter().position(|pointer| pointer.id == id) {
            self.pointers.remove(pos);
        }
        if self.pointers.len() < 2 {
            self.multi = false;
            self.last_mid = None;
            self.last_dist = 0.0;
        }
    }
}
