//! Rust model of the #3185 tour engine used by 100_tour_app_scope.js.

use super::tour_dom::Dom;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Def {
    root: String,
    steps: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Waiter {
    delay: i64,
    elapsed: i64,
    timeout: i64,
    pub timer: Option<u64>,
    done: bool,
    force: bool,
}

#[derive(Clone, Debug)]
struct WindowRecord {
    id: String,
    owner_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TourModel {
    pub dom: Dom,
    defs: BTreeMap<String, Def>,
    pub waiters: BTreeMap<String, Waiter>,
    state: Option<String>,
    pub prompt_state: Option<String>,
    pub active_window_id: Option<String>,
    open_windows: Vec<WindowRecord>,
    pub prompt_calls: Vec<String>,
    now: i64,
    next_timer: u64,
    pending: Vec<(u64, i64, String)>,
}

impl TourModel {
    pub fn new() -> Self {
        Self {
            dom: Dom::new(),
            defs: BTreeMap::new(),
            waiters: BTreeMap::new(),
            state: None,
            prompt_state: None,
            active_window_id: Some("chat".to_string()),
            open_windows: vec![
                WindowRecord { id: "chat".to_string(), owner_id: None },
                WindowRecord { id: "drive".to_string(), owner_id: None },
            ],
            prompt_calls: Vec::new(),
            now: 0,
            next_timer: 0,
            pending: Vec::new(),
        }
    }

    fn define(&mut self, app_id: &str, root: &str, target: &str) {
        self.defs.insert(
            app_id.to_string(),
            Def {
                root: root.to_string(),
                steps: vec![target.to_string()],
            },
        );
    }

    pub fn define_all(&mut self) {
        self.define("chat", "#chat-app", "[data-tour=\"chat.messages\"]");
        self.define("drive", "#drive-app", "[data-tour=\"drive.nav\"]");
        self.define(
            "integrations",
            "[data-integrations-app]",
            "[data-tour=\"integrations.header\"]",
        );
    }

    pub fn app_root(&self, app_id: &str) -> Option<usize> {
        let def = self.defs.get(app_id)?;
        let body_id = format!("window-body-{app_id}");
        if let Some(body) = self.dom.find_id(&body_id) {
            if !def.root.is_empty() {
                if let Some(inner) = self.dom.query_selector(body, &def.root) {
                    return Some(inner);
                }
            }
            if let Some(app) = self.dom.query_selector(body, "[data-gb-app]") {
                return Some(app);
            }
            return Some(body);
        }
        if !def.root.is_empty() {
            return self.dom.query_selector(0, &def.root);
        }
        None
    }

    pub fn resolve_target(&self, selector: &str, root: usize) -> Option<usize> {
        if selector.is_empty() {
            return None;
        }
        let target = self.dom.query_selector(root, selector)?;
        if !self.dom.contains(root, target) {
            return None;
        }
        Some(target)
    }

    fn foreground_app(&self) -> Option<String> {
        if let Some(id) = &self.active_window_id {
            if !id.is_empty() && self.dom.find_id(&format!("window-{id}")).is_some() {
                return Some(id.clone());
            }
        }
        for node in &self.dom.nodes {
            if node.classes.split_whitespace().any(|c| c == "window-focused") {
                if let Some(id) = node.id.strip_prefix("window-") {
                    return Some(id.to_string());
                }
            }
        }
        None
    }

    fn is_app_in_front(&self, app_id: &str) -> bool {
        match self.foreground_app() {
            None => true,
            Some(front) if front == app_id => true,
            Some(front) => self
                .open_windows
                .iter()
                .any(|record| record.id == front && record.owner_id.as_deref() == Some(app_id)),
        }
    }

    fn show_prompt(&mut self, app_id: &str) -> bool {
        if self.state.is_some() || self.prompt_state.is_some() {
            return false;
        }
        self.prompt_calls.push(app_id.to_string());
        self.prompt_state = Some(app_id.to_string());
        true
    }

    fn start_tour(&mut self, app_id: &str) -> bool {
        self.prompt_calls.push(format!("start:{app_id}"));
        self.prompt_state = None;
        self.state = Some(app_id.to_string());
        true
    }

    fn close(&mut self) {
        self.prompt_state = None;
        self.state = None;
    }

    fn remove_waiter(&mut self, app_id: &str) {
        if let Some(mut waiter) = self.waiters.remove(app_id) {
            waiter.done = true;
            if let Some(timer) = waiter.timer {
                self.pending.retain(|(id, _, _)| *id != timer);
            }
        }
    }

    fn schedule_waiter(&mut self, app_id: &str) {
        let should_remove = match self.waiters.get(app_id) {
            Some(waiter) => waiter.elapsed >= waiter.timeout,
            None => return,
        };
        if should_remove {
            self.remove_waiter(app_id);
            return;
        }
        self.next_timer += 1;
        let timer_id = self.next_timer;
        let now = self.now;
        let at = match self.waiters.get_mut(app_id) {
            Some(waiter) => {
                waiter.elapsed += waiter.delay;
                let delay = ((waiter.delay as f64) * 1.5).round() as i64;
                waiter.delay = delay.min(900);
                waiter.timer = Some(timer_id);
                now + waiter.delay
            }
            None => return,
        };
        self.pending.push((timer_id, at, app_id.to_string()));
    }

    fn replace_stale_prompt(&mut self, app_id: &str) -> bool {
        match &self.prompt_state {
            Some(prompt) if prompt != app_id => {
                self.close();
                true
            }
            _ => false,
        }
    }

    fn attempt_waiter(&mut self, app_id: &str) {
        let (done, force) = match self.waiters.get(app_id) {
            Some(waiter) => (waiter.done, waiter.force),
            None => return,
        };
        if done {
            return;
        }
        if self.state.is_some() {
            self.schedule_waiter(app_id);
            return;
        }
        let target = self
            .defs
            .get(app_id)
            .and_then(|def| def.steps.first().cloned());
        let resolves = match (self.app_root(app_id), target) {
            (Some(root), Some(selector)) => self.resolve_target(&selector, root).is_some(),
            _ => false,
        };
        if !resolves || !(force || self.is_app_in_front(app_id)) {
            self.schedule_waiter(app_id);
            return;
        }
        if force {
            self.remove_waiter(app_id);
            self.start_tour(app_id);
            return;
        }
        self.replace_stale_prompt(app_id);
        let shown = self.show_prompt(app_id);
        let owns_prompt = self.prompt_state.as_deref() == Some(app_id);
        if shown || owns_prompt {
            self.remove_waiter(app_id);
            return;
        }
        if self.prompt_state.is_some() {
            self.schedule_waiter(app_id);
        } else {
            self.remove_waiter(app_id);
        }
    }

    pub fn auto_start(&mut self, app_id: &str, force: bool) {
        if !self.defs.contains_key(app_id) || self.waiters.contains_key(app_id) {
            return;
        }
        self.waiters.insert(
            app_id.to_string(),
            Waiter {
                delay: 150,
                elapsed: 0,
                timeout: 8000,
                timer: None,
                done: false,
                force,
            },
        );
        self.attempt_waiter(app_id);
    }

    pub fn run_clock(&mut self, limit: usize) -> usize {
        let mut steps = 0;
        while !self.pending.is_empty() && steps < limit {
            let mut best = 0;
            for index in 1..self.pending.len() {
                if self.pending[index].1 < self.pending[best].1 {
                    best = index;
                }
            }
            let (_, at, app_id) = self.pending.remove(best);
            self.now = at;
            self.attempt_waiter(&app_id);
            steps += 1;
        }
        steps
    }
}

