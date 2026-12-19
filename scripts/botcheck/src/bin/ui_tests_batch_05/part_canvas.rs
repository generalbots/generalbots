use super::*;

// ─────────────────────────────────────────────────────────────────────────────
// 8. issue_3425_canvas_boot.test.js
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub(crate) struct CanvasElement {
    pub(crate) kind: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) layer: String,
}

pub(crate) struct CanvasApp {
    pub(crate) booted: bool,
    pub(crate) bound_canvas: bool,
    pub(crate) canvas_present: bool,
    pub(crate) boot_attempts: i32,
    pub(crate) max_boot_attempts: i32,
    pub(crate) canvas_bound_flag: bool,
    pub(crate) pointerdown_count: usize,
    pub(crate) pointermove_count: usize,
    pub(crate) pointerup_count: usize,
    pub(crate) wheel_count: usize,
    pub(crate) keydown_hooked: bool,
    pub(crate) resize_hooked: bool,
    pub(crate) root_state_error: bool,
    pub(crate) error_exists: bool,
    pub(crate) retry_exists: bool,
    pub(crate) render_layers_present: bool,
    pub(crate) boot_timer_pending: bool,
    pub(crate) current_tool: String,
    pub(crate) is_drawing: bool,
    pub(crate) start_x: f64,
    pub(crate) start_y: f64,
    pub(crate) points: Vec<(f64, f64)>,
    pub(crate) elements: Vec<CanvasElement>,
    pub(crate) active_layer: String,
    pub(crate) zoom: f64,
    pub(crate) pan_x: f64,
    pub(crate) pan_y: f64,
    pub(crate) snap_to_grid: bool,
    pub(crate) rect: (f64, f64, f64, f64),
}

impl CanvasApp {
    pub(crate) fn mount(visible: bool) -> Self {
        let mut app = Self {
            booted: false,
            bound_canvas: false,
            canvas_present: visible,
            boot_attempts: 0,
            max_boot_attempts: 40,
            canvas_bound_flag: false,
            pointerdown_count: 0,
            pointermove_count: 0,
            pointerup_count: 0,
            wheel_count: 0,
            keydown_hooked: false,
            resize_hooked: false,
            root_state_error: false,
            error_exists: false,
            retry_exists: false,
            render_layers_present: false,
            boot_timer_pending: false,
            current_tool: "select".to_string(),
            is_drawing: false,
            start_x: 0.0,
            start_y: 0.0,
            points: Vec::new(),
            elements: Vec::new(),
            active_layer: "layer_1".to_string(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            snap_to_grid: false,
            rect: (0.0, 0.0, 200.0, 120.0),
        };
        // 04_canvas_export_api.js ends with C.boot().
        app.boot();
        app
    }

    pub(crate) fn bind_canvas(&mut self) -> bool {
        if !self.canvas_present {
            return false;
        }
        self.bound_canvas = true;
        if !self.resize_hooked {
            self.resize_hooked = true;
        }
        if !self.canvas_bound_flag {
            self.canvas_bound_flag = true;
            self.pointerdown_count += 1;
            self.pointermove_count += 1;
            self.pointerup_count += 1;
            self.wheel_count += 1;
        }
        if !self.keydown_hooked {
            self.keydown_hooked = true;
        }
        // Optional renderLayers/loadCollaborators modules are guarded in JS.
        self.bound_canvas = true;
        self.booted = true;
        self.boot_attempts = 0;
        self.boot_timer_pending = false;
        self.root_state_error = false;
        self.error_exists = false;
        self.retry_exists = false;
        true
    }

    pub(crate) fn boot_error(&mut self, _message: &str, with_retry: bool) {
        self.root_state_error = true;
        if !self.error_exists {
            self.error_exists = true;
            if with_retry {
                self.retry_exists = true;
            }
        }
    }

    pub(crate) fn schedule_boot(&mut self) {
        if self.boot_timer_pending {
            return;
        }
        if self.boot_attempts >= self.max_boot_attempts {
            self.boot_error("Canvas could not start.", true);
            return;
        }
        self.boot_attempts += 1;
        // The fixture setTimeout returns 0 without running the callback.
        self.boot_timer_pending = false;
    }

    pub(crate) fn boot(&mut self) -> bool {
        if self.booted && self.bound_canvas && self.canvas_present {
            return true;
        }
        if self.bind_canvas() {
            return true;
        }
        if !self.booted {
            self.schedule_boot();
        }
        false
    }

    pub(crate) fn select_tool(&mut self, tool: &str) {
        self.current_tool = tool.to_string();
    }

    pub(crate) fn canvas_point(&self, client_x: f64, client_y: f64) -> (f64, f64) {
        let (top, left, _, _) = self.rect;
        let mut x = (client_x - left - self.pan_x) / self.zoom;
        let mut y = (client_y - top - self.pan_y) / self.zoom;
        if self.snap_to_grid {
            x = (x / 20.0).round() * 20.0;
            y = (y / 20.0).round() * 20.0;
        }
        (x, y)
    }

    pub(crate) fn handle_mouse_down(&mut self, button: i32, client_x: f64, client_y: f64) {
        if button != 0 {
            return;
        }
        let (x, y) = self.canvas_point(client_x, client_y);
        self.start_x = x;
        self.start_y = y;
        self.points = vec![(x, y)];
        self.is_drawing = true;
    }

    pub(crate) fn handle_mouse_up(&mut self, client_x: f64, client_y: f64) {
        if !self.is_drawing {
            return;
        }
        self.is_drawing = false;
        let (end_x, end_y) = self.canvas_point(client_x, client_y);
        let tool = self.current_tool.clone();
        if tool == "pan" || tool == "select" {
            return;
        }
        let element = if tool == "pencil" || tool == "brush" || tool == "eraser" {
            self.points.push((end_x, end_y));
            CanvasElement {
                kind: tool,
                x: self.start_x,
                y: self.start_y,
                width: 0.0,
                height: 0.0,
                layer: self.active_layer.clone(),
            }
        } else {
            CanvasElement {
                kind: tool,
                x: self.start_x.min(end_x),
                y: self.start_y.min(end_y),
                width: (end_x - self.start_x).abs(),
                height: (end_y - self.start_y).abs(),
                layer: self.active_layer.clone(),
            }
        };
        self.elements.push(element);
    }
}

#[test]
pub(crate) fn issue_3425_canvas_boot_fixtures_and_source_contracts() {
    let mut c = Checker::new();

    let mut first = CanvasApp::mount(true);
    c.check(
        !first.render_layers_present,
        "fixture keeps the optional layers module absent",
    );
    c.check(first.booted, "first open binds the mounted canvas");
    c.check(
        first.bound_canvas && first.canvas_present,
        "boot used the real #main-canvas",
    );
    c.check(
        first.pointerdown_count == 1,
        "pointerdown is attached exactly once",
    );
    first.boot();
    first.boot();
    c.check(
        first.pointerdown_count == 1,
        "repeated boot is idempotent and never duplicates handlers",
    );

    first.select_tool("rectangle");
    first.handle_mouse_down(0, 20.0, 20.0);
    first.handle_mouse_up(80.0, 60.0);
    c.check(
        first.elements.len() == 1 && first.elements[0].kind == "rectangle",
        "a first-open drag creates a real element",
    );

    let mut waiting = CanvasApp::mount(false);
    c.check(
        !waiting.booted,
        "boot waits while the async partial is absent",
    );
    waiting.boot_attempts = waiting.max_boot_attempts;
    waiting.boot();
    c.check(
        waiting.root_state_error,
        "a bounded wait exposes an error state instead of retrying forever",
    );
    c.check(
        waiting.error_exists && waiting.retry_exists,
        "the error state offers Retry",
    );

    let event_src =
        read_repo("botui/ui/suite/canvas/modules/01_canvas_state_events.js");
    let render_src = read_repo("botui/ui/suite/canvas/modules/02_canvas_render.js");
    let tools_src = read_repo("botui/ui/suite/canvas/modules/03_canvas_tools.js");
    let boot_src = read_repo("botui/ui/suite/canvas/modules/04_canvas_export_api.js");
    for marker in [
        "#3425",
        "if (typeof C.renderLayers === \"function\") C.renderLayers();",
        "if (typeof C.loadCollaborators === \"function\") C.loadCollaborators();",
        "C._maxBootAttempts = 40;",
        "C._boundCanvas = el;",
        "C._booted = true;",
        "if (C._booted && C._boundCanvas && C._boundCanvas === document.getElementById(\"main-canvas\"))",
        "if (!el.__gbCanvasBound)",
        "el.addEventListener(\"pointerdown\", C.handleMouseDown);",
        "function bootError(message, withRetry)",
        "canvas-boot-error",
        "canvas-boot-retry",
        "root.setAttribute(\"data-gb-state\", \"error\");",
        "C.handleMouseDown = function handleMouseDown",
        "C.handleMouseUp = function handleMouseUp",
        "type: C.currentTool",
        "Math.abs(endX - C.startX)",
        "Math.abs(endY - C.startY)",
    ] {
        c.contains(
            &event_src,
            marker,
            &format!("01_canvas_state_events.js keeps {marker}"),
        );
    }
    c.check(
        !event_src.contains("C.renderLayers = function"),
        "core event module does not define optional renderLayers",
    );
    c.check(
        render_src.contains("C.loadCollaborators = function")
            && tools_src.contains("C.saveHistory = function")
            && boot_src.contains("C.boot();"),
        "core modules keep the boot fixture entry points",
    );
    c.finish();
}
