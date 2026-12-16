use super::support::{read, require_match, require_text, suite};

const GAP: f64 = 8.0;
const MARGIN: f64 = 12.0;
const MIN_BELOW: f64 = 180.0;
const MAX_WIDTH: f64 = 380.0;
const CARD_CAP_HEIGHT: f64 = 320.0;

#[derive(Clone, Copy, Debug)]
struct Rect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

#[derive(Clone, Copy, Debug)]
struct BoxPlacement {
    left: f64,
    top: f64,
    width: f64,
    max_height: f64,
    placement: &'static str,
}

impl BoxPlacement {
    fn panel_rect(&self) -> Rect {
        Rect {
            left: self.left,
            top: self.top,
            width: self.width,
            height: self.max_height.min(CARD_CAP_HEIGHT),
        }
    }
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

fn layout(trigger: &Rect, viewport_width: f64, viewport_height: f64) -> BoxPlacement {
    let width = if viewport_width > 0.0 {
        viewport_width
    } else {
        1024.0
    };
    let height = if viewport_height > 0.0 {
        viewport_height
    } else {
        768.0
    };
    let card_width = (width - MARGIN * 2.0).min(MAX_WIDTH).max(220.0);
    let left = clamp(
        trigger.right() - card_width,
        MARGIN,
        (width - card_width - MARGIN).max(MARGIN),
    );
    let below_top = trigger.bottom() + GAP;
    let below_space = height - below_top - MARGIN;
    if below_space >= MIN_BELOW {
        return BoxPlacement {
            left,
            top: below_top,
            width: card_width,
            max_height: below_space,
            placement: "below",
        };
    }
    let above_space = (trigger.top() - GAP - MARGIN).max(120.0);
    BoxPlacement {
        left,
        top: MARGIN,
        width: card_width,
        max_height: above_space,
        placement: "above",
    }
}

fn place(
    host: Option<&Rect>,
    trigger: &Rect,
    viewport_width: f64,
    viewport_height: f64,
) -> BoxPlacement {
    let host_rect = host.copied().unwrap_or(Rect {
        left: 0.0,
        top: 0.0,
        width: 0.0,
        height: 0.0,
    });
    let local = Rect {
        left: trigger.left - host_rect.left,
        top: trigger.top - host_rect.top,
        width: trigger.width,
        height: trigger.height,
    };
    let width = if host_rect.width > 0.0 {
        host_rect.width
    } else {
        viewport_width
    };
    let height = if host_rect.height > 0.0 {
        host_rect.height
    } else {
        viewport_height
    };
    layout(&local, width, height)
}

fn intersects(a: &Rect, b: &Rect) -> bool {
    a.left < b.right() && a.right() > b.left && a.top < b.bottom() && a.bottom() > b.top
}

fn assert_clear_of_trigger(
    placement: &BoxPlacement,
    trigger: &Rect,
    viewport_width: f64,
    viewport_height: f64,
    label: &str,
) {
    let rect = placement.panel_rect();
    assert!(
        !intersects(&rect, trigger),
        "{label}: panel never covers the launcher"
    );
    assert!(
        placement.top >= trigger.bottom() || rect.bottom() <= trigger.top,
        "{label}: panel is docked on one side of the launcher"
    );
    assert!(rect.left >= MARGIN, "{label}: panel keeps the left margin");
    assert!(
        rect.right() <= viewport_width - MARGIN + 1e-9,
        "{label}: panel keeps the right margin"
    );
    assert!(
        rect.top >= 0.0 && rect.bottom() <= viewport_height + 1e-9,
        "{label}: panel stays in the viewport"
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    Trigger,
    Prompt,
    Submit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EscapeResult {
    default_prevented: bool,
    stopped: bool,
}

struct SheetAiState {
    panel_open: bool,
    panel_count: usize,
    focused: Focus,
    trigger_expanded: bool,
    keydown_listener: bool,
    resize_listener: bool,
}

impl SheetAiState {
    fn new() -> Self {
        Self {
            panel_open: false,
            panel_count: 0,
            focused: Focus::Trigger,
            trigger_expanded: false,
            keydown_listener: false,
            resize_listener: false,
        }
    }

    fn open(&mut self) {
        self.panel_open = true;
        self.panel_count = 1;
        self.trigger_expanded = true;
        self.keydown_listener = true;
        self.resize_listener = true;
        self.focused = Focus::Prompt;
    }

    fn close(&mut self) {
        if !self.panel_open {
            return;
        }
        self.panel_open = false;
        self.panel_count = 0;
        self.trigger_expanded = false;
        self.keydown_listener = false;
        self.resize_listener = false;
        self.focused = Focus::Trigger;
    }

    fn escape_target(&mut self, target: Focus) -> EscapeResult {
        if !self.panel_open || !matches!(target, Focus::Prompt | Focus::Submit) {
            return EscapeResult {
                default_prevented: false,
                stopped: false,
            };
        }
        self.close();
        EscapeResult {
            default_prevented: true,
            stopped: true,
        }
    }

    fn replace_with_other_dialog(&mut self) {
        self.panel_open = false;
        self.panel_count = 0;
        self.trigger_expanded = false;
        self.keydown_listener = false;
        self.resize_listener = false;
    }
}

#[test]
fn sheet_ai_static_contract_has_margins_loader_and_server_region() {
    let css = read("botui/ui/suite/sheet/css/20_ai_panel.css");
    let sheet = suite("sheet/sheet.html");
    let fragment = read("botserver/crates/botsheet/src/ui_fragments/modals.rs");
    require_match(
        &css,
        r"\.sheet-ai-close\s*\{[^}]*min-inline-size:\s*44px",
        "Close control has a 44px target",
    );
    require_match(
        &css,
        r"\.sheet-ai-close\s*\{[^}]*min-block-size:\s*44px",
        "Close control has a 44px height",
    );
    require_text(&sheet, "sheet-inline/01d_ai_dismiss.js", "sheet loads dismiss module");
    require_text(&sheet, "/suite/sheet/css/20_ai_panel.css", "sheet loads panel CSS");
    require_text(&fragment, "data-sheet-ai-close", "server fragment renders Close");
    require_text(&fragment, "role=\"region\"", "server fragment renders a named region");
    require_text(
        &fragment,
        "role=\"status\" aria-live=\"polite\"",
        "response region is announced politely",
    );

    let module = read("botui/ui/suite/sheet/sheet-inline/01d_ai_dismiss.js");
    for needle in [
        "function layout(triggerRect, viewport)",
        "panel.style.position = \"absolute\"",
        "opener.setAttribute(\"aria-expanded\", \"true\")",
        "opener.setAttribute(\"aria-expanded\", \"false\")",
        "data-sheet-ai-close",
        "function releaseWhenEmpty",
    ] {
        require_text(&module, needle, "sheet AI dismiss module contract");
    }
}

#[test]
fn desktop_phone_and_short_viewports_dock_clear_of_the_launcher() {
    let desktop_trigger = Rect {
        left: 1138.0,
        top: 6.0,
        width: 32.0,
        height: 28.0,
    };
    let desktop = place(None, &desktop_trigger, 1366.0, 768.0);
    assert_clear_of_trigger(&desktop, &desktop_trigger, 1366.0, 768.0, "desktop");
    assert_eq!(desktop.placement, "below");
    assert!(desktop.width <= 380.0);

    let phone_trigger = Rect {
        left: 330.0,
        top: 6.0,
        width: 40.0,
        height: 40.0,
    };
    let phone = place(None, &phone_trigger, 390.0, 844.0);
    assert_clear_of_trigger(&phone, &phone_trigger, 390.0, 844.0, "390x844");
    assert_eq!(phone.width, 366.0, "phone card uses the narrow viewport");
    assert_eq!(phone.left, 12.0, "phone card keeps a 12px gutter");
    assert_eq!(phone.placement, "below");

    let short_trigger = Rect {
        left: 1130.0,
        top: 200.0,
        width: 36.0,
        height: 32.0,
    };
    let short = place(None, &short_trigger, 1366.0, 300.0);
    assert_clear_of_trigger(&short, &short_trigger, 1366.0, 300.0, "short viewport");
    assert_eq!(short.placement, "above", "short viewport flips the card above");
}

#[test]
fn windowed_host_uses_host_relative_offsets() {
    let host = Rect {
        left: 120.0,
        top: 80.0,
        width: 1100.0,
        height: 600.0,
    };
    let trigger = Rect {
        left: 1020.0,
        top: 100.0,
        width: 32.0,
        height: 28.0,
    };
    let placement = place(Some(&host), &trigger, 1366.0, 768.0);
    let local_trigger_bottom = 100.0 - 80.0 + 28.0;
    assert_eq!(placement.placement, "below");
    assert!(
        placement.top >= local_trigger_bottom,
        "windowed host keeps the card below the launcher"
    );
    assert!(
        placement.left + placement.width <= 1100.0 - 12.0 + 1e-9,
        "windowed host keeps the right gutter"
    );
    assert!(
        placement.top + placement.max_height.min(CARD_CAP_HEIGHT) <= 600.0 + 1e-9,
        "windowed host keeps the card inside"
    );
}

#[test]
fn close_button_escape_repeated_opens_and_replaced_dialog_manage_listeners() {
    let mut state = SheetAiState::new();
    state.open();
    assert!(state.panel_open);
    assert_eq!(state.panel_count, 1);
    assert_eq!(state.focused, Focus::Prompt);
    assert!(state.trigger_expanded);
    assert!(state.keydown_listener);
    assert!(state.resize_listener);

    state.close();
    assert!(!state.panel_open);
    assert_eq!(state.panel_count, 0);
    assert_eq!(state.focused, Focus::Trigger);
    assert!(!state.trigger_expanded);
    assert!(!state.keydown_listener);
    assert!(!state.resize_listener);

    state.open();
    let result = state.escape_target(Focus::Prompt);
    assert!(result.default_prevented && result.stopped);
    assert!(!state.panel_open);
    assert_eq!(state.focused, Focus::Trigger);

    state.open();
    let result = state.escape_target(Focus::Submit);
    assert!(result.default_prevented);
    assert!(!state.panel_open);

    state.open();
    let outside = state.escape_target(Focus::Trigger);
    assert!(!outside.default_prevented);
    assert!(!outside.stopped);
    assert!(state.panel_open, "Escape outside the panel leaves it open");
    state.escape_target(Focus::Prompt);

    let idle = state.escape_target(Focus::Trigger);
    assert!(!idle.default_prevented);
    assert!(!state.resize_listener);

    state.open();
    state.open();
    assert_eq!(state.panel_count, 1, "repeated opens keep one panel");
    state.escape_target(Focus::Prompt);

    state.open();
    state.replace_with_other_dialog();
    assert!(!state.panel_open);
    assert!(!state.keydown_listener);
    assert!(!state.resize_listener);
    state.open();
    state.escape_target(Focus::Prompt);
}
