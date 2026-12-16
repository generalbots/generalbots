use super::support::{encode_uri_component, percent_decode};
use regex::Regex;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type FetchFn = Rc<RefCell<Box<dyn FnMut(&str) -> Response>>>;
type DocCb = Rc<RefCell<Box<dyn FnMut(&Value)>>>;
type VoidCb = Rc<RefCell<Box<dyn FnMut()>>>;
type ErrorCb = Rc<RefCell<Box<dyn FnMut(&str)>>>;

#[derive(Clone)]
pub struct Response {
    pub status: u16,
    pub body: Value,
}

impl Response {
    pub fn new(status: u16, body: Value) -> Self {
        Self { status, body }
    }
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

pub fn void_cb<F: FnMut() + 'static>(f: F) -> VoidCb {
    Rc::new(RefCell::new(Box::new(f)))
}

pub fn doc_cb<F: FnMut(&Value) + 'static>(f: F) -> DocCb {
    Rc::new(RefCell::new(Box::new(f)))
}

pub fn err_cb<F: FnMut(&str) + 'static>(f: F) -> ErrorCb {
    Rc::new(RefCell::new(Box::new(f)))
}

pub fn fetch_fn<F: FnMut(&str) -> Response + 'static>(f: F) -> FetchFn {
    Rc::new(RefCell::new(Box::new(f)))
}

#[derive(Clone, Default)]
pub struct Callbacks {
    pub on_document: Option<DocCb>,
    pub on_revoked: Option<VoidCb>,
    pub on_error: Option<ErrorCb>,
}

pub struct CheckOptions {
    pub endpoint: String,
    pub token: String,
    pub callbacks: Callbacks,
    pub fetch: Option<FetchFn>,
}

pub struct WatchOptions {
    pub endpoint: String,
    pub token: String,
    pub callbacks: Callbacks,
    pub interval_ms: u64,
    pub fetch: Option<FetchFn>,
}

#[derive(Clone)]
pub struct Child {
    pub text: Option<String>,
}

#[derive(Clone)]
pub struct Node {
    pub hidden: bool,
    pub child: Option<Child>,
}

impl Node {
    pub fn new() -> Self {
        Self {
            hidden: false,
            child: Some(Child { text: None }),
        }
    }
}

pub fn clear_node(node: &Rc<RefCell<Node>>) {
    let mut n = node.borrow_mut();
    n.child = None;
    n.hidden = true;
}

pub fn first_child_text(node: &Rc<RefCell<Node>>) -> Option<String> {
    node.borrow()
        .child
        .as_ref()
        .and_then(|c| c.text.clone())
}

pub fn first_child_exists(node: &Rc<RefCell<Node>>) -> bool {
    node.borrow().child.is_some()
}

pub fn token_from_search(search: &str) -> String {
    let Ok(re) = Regex::new(r"[?&]link=([^&#]+)") else {
        return String::new();
    };
    match re.captures(search) {
        Some(caps) => caps
            .get(1)
            .map(|m| percent_decode(m.as_str()))
            .unwrap_or_default(),
        None => String::new(),
    }
}

enum Outcome {
    Revoked,
    Document(Value),
    Error(String),
}

fn outcome_of(fetch: &FetchFn, endpoint: &str, token: &str) -> Outcome {
    let url = format!("{}{}", endpoint, encode_uri_component(token));
    let response = {
        let mut f = fetch.borrow_mut();
        (&mut **f)(&url)
    };
    if matches!(response.status, 401 | 403 | 404 | 410) {
        Outcome::Revoked
    } else if !response.ok() {
        Outcome::Error(format!("http {}", response.status))
    } else {
        Outcome::Document(response.body)
    }
}

fn apply_outcome(outcome: &Outcome, callbacks: &Callbacks) -> bool {
    match outcome {
        Outcome::Revoked => {
            if let Some(cb) = &callbacks.on_revoked {
                let mut f = cb.borrow_mut();
                (&mut **f)();
            }
            false
        }
        Outcome::Document(body) => {
            if let Some(cb) = &callbacks.on_document {
                let mut f = cb.borrow_mut();
                (&mut **f)(body);
            }
            true
        }
        Outcome::Error(msg) => {
            if let Some(cb) = &callbacks.on_error {
                let mut f = cb.borrow_mut();
                (&mut **f)(msg);
            }
            false
        }
    }
}

pub struct WatchState {
    pub stopped: bool,
    pub running: bool,
    pub timer: Option<u64>,
    pub interval_ms: u64,
    pub endpoint: String,
    pub token: String,
    pub callbacks: Callbacks,
    pub fetch: Option<FetchFn>,
}

struct Pending {
    outcome: Outcome,
    callbacks: Callbacks,
    watch: Option<Rc<RefCell<WatchState>>>,
}

pub struct SharedLinkEnv {
    fetch: FetchFn,
    pub visibility_state: String,
    pub hidden: bool,
    doc_listeners: HashMap<String, Vec<Rc<RefCell<WatchState>>>>,
    win_listeners: HashMap<String, Vec<Rc<RefCell<WatchState>>>>,
    next_timer: u64,
    intervals: Vec<(u64, Rc<RefCell<WatchState>>)>,
    pending: Vec<Pending>,
}

impl SharedLinkEnv {
    pub fn new(fetch: FetchFn) -> Self {
        Self {
            fetch,
            visibility_state: "visible".to_string(),
            hidden: false,
            doc_listeners: HashMap::new(),
            win_listeners: HashMap::new(),
            next_timer: 1,
            intervals: Vec::new(),
            pending: Vec::new(),
        }
    }

    pub fn check(&mut self, opts: CheckOptions) -> bool {
        let token = opts.token.trim().to_string();
        if token.is_empty() {
            if let Some(cb) = &opts.callbacks.on_revoked {
                let mut f = cb.borrow_mut();
                (&mut **f)();
            }
            return false;
        }
        let fetch = opts.fetch.unwrap_or_else(|| self.fetch.clone());
        let outcome = outcome_of(&fetch, &opts.endpoint, &token);
        apply_outcome(&outcome, &opts.callbacks)
    }

    pub fn watch(&mut self, opts: WatchOptions) -> Rc<RefCell<WatchState>> {
        let interval_ms = if opts.interval_ms == 0 {
            60000
        } else {
            opts.interval_ms
        };
        let watch = Rc::new(RefCell::new(WatchState {
            stopped: false,
            running: false,
            timer: None,
            interval_ms,
            endpoint: opts.endpoint,
            token: opts.token,
            callbacks: opts.callbacks,
            fetch: opts.fetch,
        }));
        self.doc_listeners
            .entry("visibilitychange".to_string())
            .or_default()
            .push(watch.clone());
        for event in ["focus", "pageshow", "pagehide"] {
            self.win_listeners
                .entry(event.to_string())
                .or_default()
                .push(watch.clone());
        }
        self.start_timer(&watch);
        watch
    }

    fn visible(&self) -> bool {
        self.visibility_state != "hidden" && !self.hidden
    }

    fn start_timer(&mut self, watch: &Rc<RefCell<WatchState>>) {
        let (stopped, has_timer) = {
            let w = watch.borrow();
            (w.stopped, w.timer.is_some())
        };
        if stopped || has_timer || !self.visible() {
            return;
        }
        let id = self.next_timer;
        self.next_timer += 1;
        watch.borrow_mut().timer = Some(id);
        self.intervals.push((id, watch.clone()));
    }

    fn stop_timer(&mut self, watch: &Rc<RefCell<WatchState>>) {
        let id = watch.borrow_mut().timer.take();
        if let Some(id) = id {
            self.intervals.retain(|(tid, _)| *tid != id);
        }
    }

    fn revalidate(&mut self, watch: &Rc<RefCell<WatchState>>) {
        {
            let mut w = watch.borrow_mut();
            if w.running {
                return;
            }
            w.running = true;
        }
        let (endpoint, token, callbacks, watch_fetch) = {
            let w = watch.borrow();
            (
                w.endpoint.clone(),
                w.token.clone(),
                w.callbacks.clone(),
                w.fetch.clone(),
            )
        };
        let fetch = watch_fetch.unwrap_or_else(|| self.fetch.clone());
        let outcome = if token.trim().is_empty() {
            Outcome::Revoked
        } else {
            outcome_of(&fetch, &endpoint, token.trim())
        };
        self.pending.push(Pending {
            outcome,
            callbacks,
            watch: Some(watch.clone()),
        });
    }

    pub fn flush(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for entry in pending {
            apply_outcome(&entry.outcome, &entry.callbacks);
            if let Some(watch) = entry.watch {
                watch.borrow_mut().running = false;
            }
        }
    }

    fn on_visibility(&mut self, watch: &Rc<RefCell<WatchState>>) {
        if self.visible() {
            self.revalidate(watch);
            self.start_timer(watch);
        } else {
            self.stop_timer(watch);
        }
    }

    fn on_return(&mut self, watch: &Rc<RefCell<WatchState>>) {
        if !self.visible() {
            return;
        }
        self.revalidate(watch);
        self.start_timer(watch);
    }

    pub fn dispatch_document(&mut self, event: &str) {
        let watches = self
            .doc_listeners
            .get(event)
            .cloned()
            .unwrap_or_default();
        for watch in watches {
            if event == "visibilitychange" {
                self.on_visibility(&watch);
            }
        }
    }

    pub fn dispatch_window(&mut self, event: &str) {
        let watches = self
            .win_listeners
            .get(event)
            .cloned()
            .unwrap_or_default();
        for watch in watches {
            match event {
                "focus" | "pageshow" => self.on_return(&watch),
                "pagehide" => self.stop_timer(&watch),
                _ => {}
            }
        }
    }

    pub fn tick(&mut self) {
        let watches: Vec<Rc<RefCell<WatchState>>> =
            self.intervals.iter().map(|(_, w)| w.clone()).collect();
        for watch in watches {
            self.revalidate(&watch);
        }
    }

    pub fn interval_count(&self) -> usize {
        self.intervals.len()
    }

    pub fn unwatch(&mut self, watch: &Rc<RefCell<WatchState>>) {
        watch.borrow_mut().stopped = true;
        self.stop_timer(watch);
        for list in self.doc_listeners.values_mut() {
            list.retain(|w| !Rc::ptr_eq(w, watch));
        }
        for list in self.win_listeners.values_mut() {
            list.retain(|w| !Rc::ptr_eq(w, watch));
        }
    }
}

