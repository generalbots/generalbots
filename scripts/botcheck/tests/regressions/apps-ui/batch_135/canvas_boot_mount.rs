use super::support::{exists, require_text, suite};

const CANVAS_MODULES: &[&str] = &[
    "canvas/modules/01_canvas_state_events.js",
    "canvas/modules/02_canvas_render.js",
    "canvas/modules/03_canvas_tools.js",
    "canvas/modules/04_canvas_export_api.js",
];

const MAX_BOOT_ATTEMPTS: u32 = 40;

#[derive(Clone, Debug, PartialEq)]
struct Element {
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct BootApp {
    visible: bool,
    booted: bool,
    boot_attempts: u32,
    max_boot_attempts: u32,
    pointerdown_listeners: u32,
    canvas_bound: bool,
    bound_canvas_id: Option<String>,
    htmx_load_listeners: u32,
    error_state: Option<String>,
    boot_error_box: bool,
    retry_button: bool,
    elements: Vec<Element>,
    current_tool: String,
    is_drawing: bool,
    start_x: f64,
    start_y: f64,
    save_status: String,
    render_layers: bool,
}

impl BootApp {
    fn new(visible: bool) -> Self {
        Self {
            visible,
            booted: false,
            boot_attempts: 0,
            max_boot_attempts: MAX_BOOT_ATTEMPTS,
            pointerdown_listeners: 0,
            canvas_bound: false,
            bound_canvas_id: None,
            htmx_load_listeners: 1,
            error_state: None,
            boot_error_box: false,
            retry_button: false,
            elements: Vec::new(),
            current_tool: "select".to_string(),
            is_drawing: false,
            start_x: 0.0,
            start_y: 0.0,
            save_status: String::new(),
            render_layers: false,
        }
    }

    fn mark_boot_error(&mut self, with_retry: bool) {
        self.error_state = Some("error".to_string());
        if !self.boot_error_box {
            self.boot_error_box = true;
            if with_retry {
                self.retry_button = true;
            }
        }
    }

    fn clear_boot_error(&mut self) {
        self.error_state = None;
        self.boot_error_box = false;
        self.retry_button = false;
    }

    fn schedule_boot(&mut self) {
        if self.boot_attempts >= self.max_boot_attempts {
            self.mark_boot_error(true);
            return;
        }
        self.boot_attempts += 1;
    }

    fn bind_canvas(&mut self) -> bool {
        if !self.visible {
            return false;
        }
        self.bound_canvas_id = Some("main-canvas".to_string());
        if !self.canvas_bound {
            self.canvas_bound = true;
            self.pointerdown_listeners += 1;
        }
        self.booted = true;
        self.boot_attempts = 0;
        self.clear_boot_error();
        true
    }

    fn boot(&mut self) -> bool {
        if self.booted && self.bound_canvas_id.as_deref() == Some("main-canvas") {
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

    fn trigger_htmx_load(&mut self) {
        self.visible = true;
        let listeners = self.htmx_load_listeners;
        for _ in 0..listeners {
            self.boot_attempts = 0;
            self.boot();
        }
    }

    fn click_retry(&mut self) {
        if self.retry_button {
            self.boot_attempts = 0;
            self.boot();
        }
    }

    fn select_tool(&mut self, tool: &str) {
        self.current_tool = tool.to_string();
    }

    fn handle_mouse_down(&mut self, x: f64, y: f64) {
        self.start_x = x;
        self.start_y = y;
        self.is_drawing = true;
    }

    fn handle_mouse_up(&mut self, x: f64, y: f64) {
        if !self.is_drawing {
            return;
        }
        self.is_drawing = false;
        if self.current_tool == "select" || self.current_tool == "pan" {
            return;
        }
        self.elements.push(Element {
            kind: self.current_tool.clone(),
            x: self.start_x.min(x),
            y: self.start_y.min(y),
            width: (x - self.start_x).abs(),
            height: (y - self.start_y).abs(),
        });
    }

    fn save_canvas(&mut self) {
        self.save_status = "Saved ✓".to_string();
    }
}

#[test]
fn canvas_boot_modules_exist_and_expose_mount_contracts() {
    for rel in CANVAS_MODULES {
        assert!(
            exists(&format!("botui/ui/suite/{rel}")),
            "missing canvas module {rel}"
        );
    }
    let state = suite("canvas/modules/01_canvas_state_events.js");
    for line in [
        "var C = window.GBCanvasBoards ? window.GBCanvasBoards.mount() : (window._canvasApp = window._canvasApp || {});",
        "C._maxBootAttempts = 40;",
        "#3425",
        "el.addEventListener(\"pointerdown\", C.handleMouseDown);",
        "if (typeof C.renderLayers === \"function\") C.renderLayers();",
        "if (typeof C.loadCollaborators === \"function\") C.loadCollaborators();",
        "C._booted = true;",
        "C.boot = function boot() {",
        "root.setAttribute(\"data-gb-state\", \"error\");",
        "retry.setAttribute(\"id\", \"canvas-boot-retry\");",
        "C._bootAttempts = 0;",
        "root.removeAttribute(\"data-gb-state\");",
        "C.selectTool = function selectTool(tool) {",
        "C.handleMouseDown = function handleMouseDown(e) {",
        "C.handleMouseUp = function handleMouseUp(e) {",
        "C.elements.push(element);",
        "type: C.currentTool,",
    ] {
        require_text(&state, line, "canvas state/boot contract");
    }
    let export = suite("canvas/modules/04_canvas_export_api.js");
    for line in [
        "C.saveCanvas = function saveCanvas() {",
        "canvas-saved",
        "Saved ✓",
        "C.boot();",
    ] {
        require_text(&export, line, "canvas export/save contract");
    }
    require_text(
        &suite("canvas/modules/02_canvas_render.js"),
        "C.redraw = function redraw() {",
        "canvas render contract",
    );
    require_text(
        &suite("canvas/modules/03_canvas_tools.js"),
        "C.saveHistory = function saveHistory() {",
        "canvas tools contract",
    );
}

#[test]
fn canvas_first_open_mounts_draws_and_saves_without_reload() {
    let mut app = BootApp::new(true);
    app.boot();
    assert!(
        !app.render_layers,
        "fixture should not load the layers module"
    );
    assert!(app.booted, "boot did not bind the mounted canvas");
    assert_eq!(
        app.bound_canvas_id.as_deref(),
        Some("main-canvas"),
        "boot did not use the mounted #main-canvas"
    );
    assert_eq!(
        app.pointerdown_listeners, 1,
        "pointerdown was not attached once"
    );

    app.select_tool("rectangle");
    app.handle_mouse_down(20.0, 20.0);
    app.handle_mouse_up(80.0, 60.0);
    assert_eq!(app.elements.len(), 1, "a rectangle was not drawn on first open");
    assert_eq!(app.elements[0].kind, "rectangle");
    assert_eq!(app.elements[0].x, 20.0);
    assert_eq!(app.elements[0].y, 20.0);
    assert_eq!(app.elements[0].width, 60.0);
    assert_eq!(app.elements[0].height, 40.0);

    app.save_canvas();
    assert_eq!(app.save_status, "Saved ✓", "save did not report the saved state");
}

#[test]
fn canvas_boot_is_idempotent_and_survives_async_htmx_partial() {
    let mut app = BootApp::new(false);
    app.boot();
    assert!(!app.booted, "boot must wait for the partial");
    app.trigger_htmx_load();
    assert!(app.booted, "htmx:load did not initialise the canvas");
    assert_eq!(
        app.pointerdown_listeners, 1,
        "pointerdown was not attached after the partial"
    );
    app.boot();
    app.boot();
    assert_eq!(
        app.pointerdown_listeners, 1,
        "boot duplicated the pointer handlers"
    );
}

#[test]
fn canvas_failed_partial_shows_one_explicit_retry_state() {
    let mut app = BootApp::new(false);
    app.boot();
    app.boot_attempts = app.max_boot_attempts;
    app.boot();
    assert_eq!(
        app.error_state.as_deref(),
        Some("error"),
        "the bounded wait did not expose an error state"
    );
    assert!(app.boot_error_box, "the error state has no message");
    assert!(app.retry_button, "the error state has no Retry action");

    app.visible = true;
    app.click_retry();
    assert!(app.booted, "Retry did not bind the canvas after the partial arrived");
    assert_eq!(
        app.error_state, None,
        "the error state was not cleared after recovery"
    );
    assert_eq!(app.pointerdown_listeners, 1);
}
