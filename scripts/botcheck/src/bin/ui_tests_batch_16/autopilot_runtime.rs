//! Runtime/lifecycle port of the 3227 autopilot harness:
//! polling timer, legend popover toggle and window-close disposal.

use std::collections::BTreeMap;

use super::autopilot_render::render_autopilot_legend;
use super::autopilot_app::AutopilotApp;

pub const POLL_MS: u64 = 8000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeElement {
    pub id: String,
    pub hidden: bool,
    pub inner_html: String,
    attributes: BTreeMap<String, String>,
}

impl FakeElement {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            hidden: false,
            inner_html: String::new(),
            attributes: BTreeMap::new(),
        }
    }

    pub fn set_attr(&mut self, name: &str, value: &str) {
        self.attributes.insert(name.to_string(), value.to_string());
    }

    pub fn get_attr(&self, name: &str) -> Option<String> {
        self.attributes.get(name).cloned()
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attributes.remove(name);
    }

    pub fn closest_matches(&self, selector: &str) -> bool {
        selector.starts_with('#') && &selector[1..] == self.id.as_str()
    }

    pub fn contains_id(&self, _target_id: &str) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    pub id: u32,
    pub ms: u64,
}

#[derive(Debug, Default)]
pub struct Timers {
    pub intervals: Vec<Timer>,
    pub cleared: Vec<u32>,
    next_id: u32,
}

impl Timers {
    pub fn new() -> Self {
        Self {
            intervals: Vec::new(),
            cleared: Vec::new(),
            next_id: 1,
        }
    }

    pub fn set_interval(&mut self, ms: u64) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.intervals.push(Timer { id, ms });
        id
    }

    pub fn clear_interval(&mut self, id: u32) {
        self.cleared.push(id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListenerKind {
    WindowClose,
    KrClick,
    LegendClick,
    OutsideClick,
    Keydown,
}

#[derive(Debug, Clone)]
struct Listener {
    event: &'static str,
    kind: ListenerKind,
}

pub struct AutopilotRuntime {
    pub app: AutopilotApp,
    pub elements: BTreeMap<String, FakeElement>,
    pub timers: Timers,
    pub poll_timer: Option<u32>,
    pub bound_host: String,
    listeners: Vec<Listener>,
    window_listeners: Vec<&'static str>,
}

pub struct RuntimeOptions {
    pub elements: BTreeMap<String, FakeElement>,
    pub empty_i18n: bool,
}

impl Default for RuntimeOptions {
    fn default() -> Self {
        Self {
            elements: BTreeMap::new(),
            empty_i18n: false,
        }
    }
}

impl AutopilotRuntime {
    pub fn scenario(options: RuntimeOptions) -> Self {
        let mut runtime = Self {
            app: AutopilotApp::new(options.empty_i18n),
            elements: options.elements,
            timers: Timers::new(),
            poll_timer: None,
            bound_host: String::new(),
            listeners: Vec::new(),
            window_listeners: Vec::new(),
        };
        runtime.add_listener("gb-window-close", ListenerKind::WindowClose);
        runtime.add_listener("click", ListenerKind::KrClick);
        runtime.add_listener("click", ListenerKind::LegendClick);
        runtime.add_listener("click", ListenerKind::OutsideClick);
        runtime.add_listener("keydown", ListenerKind::Keydown);
        runtime.window_listeners.push("localeChanged");
        runtime.bound_host = runtime.host_window_id();
        runtime.paint_autopilot_legend();
        runtime.set_legend_open(false);
        runtime.start_polling();
        runtime
    }

    fn add_listener(&mut self, event: &'static str, kind: ListenerKind) {
        self.listeners.push(Listener { event, kind });
    }

    fn host_window_id(&self) -> String {
        String::new()
    }

    pub fn paint_autopilot_legend(&mut self) {
        let title = self
            .app
            .translate("goals-autopilot-legend-title", "Autopilot states", &[]);
        let legend_html = render_autopilot_legend(&self.app);
        if let Some(host) = self.elements.get_mut("goals-autopilot-legend-body") {
            host.inner_html = legend_html;
        }
        if let Some(trigger) = self.elements.get_mut("goals-autopilot-legend-btn") {
            trigger.set_attr("aria-label", &title);
            trigger.set_attr("title", &title);
            let expanded = trigger.get_attr("aria-expanded").unwrap_or_default();
            if expanded.is_empty() {
                trigger.set_attr("aria-expanded", "false");
            }
        }
        // `setTimeout(0)` in the harness runs synchronously and only repairs a
        // blank aria-label written by an empty i18n catalogue.
        if let Some(trigger) = self.elements.get_mut("goals-autopilot-legend-btn") {
            let label = trigger.get_attr("aria-label").unwrap_or_default();
            if label.is_empty() {
                trigger.set_attr("aria-label", &title);
                let current_title = trigger.get_attr("title").unwrap_or_default();
                if current_title.is_empty() {
                    trigger.set_attr("title", &title);
                }
            }
        }
    }

    pub fn legend_open(&self) -> bool {
        self.elements
            .get("goals-autopilot-legend-body")
            .map(|panel| !panel.hidden)
            .unwrap_or(false)
    }

    pub fn set_legend_open(&mut self, open: bool) {
        if let Some(panel) = self.elements.get_mut("goals-autopilot-legend-body") {
            panel.hidden = !open;
        }
        if let Some(button) = self.elements.get_mut("goals-autopilot-legend-btn") {
            button.set_attr("aria-expanded", if open { "true" } else { "false" });
        }
    }

    pub fn start_polling(&mut self) -> u32 {
        self.stop_polling();
        if self.bound_host.is_empty() {
            self.bound_host = self.host_window_id();
        }
        let id = self.timers.set_interval(POLL_MS);
        self.poll_timer = Some(id);
        id
    }

    pub fn stop_polling(&mut self) {
        if let Some(id) = self.poll_timer.take() {
            self.timers.clear_interval(id);
        }
    }

    pub fn is_polling(&self) -> bool {
        self.poll_timer.is_some()
    }

    pub fn dispose(&mut self) {
        self.stop_polling();
        self.listeners.retain(|listener| {
            !matches!(
                listener.kind,
                ListenerKind::WindowClose
                    | ListenerKind::KrClick
                    | ListenerKind::LegendClick
                    | ListenerKind::OutsideClick
                    | ListenerKind::Keydown
            )
        });
        self.window_listeners
            .retain(|event| *event != "localeChanged");
        self.bound_host.clear();
    }

    fn target_closest(&self, target_id: &str, selector: &str) -> Option<String> {
        self.elements
            .get(target_id)
            .filter(|element| element.closest_matches(selector))
            .map(|element| element.id.clone())
    }

    pub fn emit_click(&mut self, target_id: &str) {
        let kinds: Vec<ListenerKind> = self
            .listeners
            .iter()
            .filter(|listener| listener.event == "click")
            .map(|listener| listener.kind)
            .collect();
        for kind in kinds {
            match kind {
                ListenerKind::KrClick => {
                    let _trigger = self.target_closest(target_id, "[data-kr-autopilot]");
                }
                ListenerKind::LegendClick => {
                    let Some(_trigger) =
                        self.target_closest(target_id, "#goals-autopilot-legend-btn")
                    else {
                        continue;
                    };
                    let open = !self.legend_open();
                    self.set_legend_open(open);
                }
                ListenerKind::OutsideClick => {
                    if !self.legend_open() {
                        continue;
                    }
                    if self
                        .target_closest(target_id, "#goals-autopilot-legend-btn")
                        .is_some()
                    {
                        continue;
                    }
                    let inside = self
                        .elements
                        .get("goals-autopilot-legend-body")
                        .map(|panel| panel.contains_id(target_id))
                        .unwrap_or(false);
                    if inside {
                        continue;
                    }
                    self.set_legend_open(false);
                }
                _ => {}
            }
        }
    }

    pub fn emit_keydown(&mut self, key: &str) {
        let has_keydown = self
            .listeners
            .iter()
            .any(|listener| listener.event == "keydown" && listener.kind == ListenerKind::Keydown);
        if !has_keydown || key != "Escape" {
            return;
        }
        if self.legend_open() {
            self.set_legend_open(false);
        }
    }

    pub fn dispatch_window_close(&mut self, id: &str) {
        let kind = self
            .listeners
            .iter()
            .find(|listener| listener.event == "gb-window-close")
            .map(|listener| listener.kind);
        if kind != Some(ListenerKind::WindowClose) {
            return;
        }
        if !self.bound_host.is_empty() {
            if !id.is_empty() && id != self.bound_host {
                return;
            }
            self.dispose();
            return;
        }
        if id.is_empty() {
            self.dispose();
        }
    }

    pub fn document_listener_count(&self, event: &str) -> usize {
        self.listeners
            .iter()
            .filter(|listener| listener.event == event)
            .count()
    }
}
