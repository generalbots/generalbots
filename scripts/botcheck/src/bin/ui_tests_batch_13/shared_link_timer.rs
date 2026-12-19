use std::collections::HashMap;

use super::read_repo;

const REVALIDATE_INTERVAL_MS: u64 = 60000;

#[derive(Clone, Debug)]
struct Timer {
    id: u64,
    ms: u64,
}

#[derive(Clone, Debug)]
struct CachedNode {
    hidden: bool,
    child: Option<&'static str>,
}

impl CachedNode {
    fn new() -> Self {
        Self {
            hidden: false,
            child: Some("cached-body"),
        }
    }

    fn first_child(&self) -> Option<&'static str> {
        self.child
    }

    fn clear(&mut self) {
        self.child = None;
        self.hidden = true;
    }
}

struct GuardEnv {
    visibility_state: String,
    hidden: bool,
    doc_listeners: HashMap<String, bool>,
    win_listeners: HashMap<String, bool>,
    intervals: Vec<Timer>,
    cleared: Vec<u64>,
    next_timer_id: u64,
    calls: usize,
    status: u16,
    running: bool,
    stopped: bool,
    interval_ms: u64,
    cached: CachedNode,
    revoked_calls: usize,
}

impl GuardEnv {
    fn new() -> Self {
        Self {
            visibility_state: "visible".to_string(),
            hidden: false,
            doc_listeners: HashMap::new(),
            win_listeners: HashMap::new(),
            intervals: Vec::new(),
            cleared: Vec::new(),
            next_timer_id: 1,
            calls: 0,
            status: 200,
            running: false,
            stopped: false,
            interval_ms: REVALIDATE_INTERVAL_MS,
            cached: CachedNode::new(),
            revoked_calls: 0,
        }
    }

    fn visible(&self) -> bool {
        self.visibility_state != "hidden" && !self.hidden
    }

    fn start_timer(&mut self) {
        if self.stopped || !self.intervals.is_empty() || !self.visible() {
            return;
        }
        let id = self.next_timer_id;
        self.next_timer_id += 1;
        self.intervals.push(Timer {
            id,
            ms: self.interval_ms,
        });
    }

    fn stop_timer(&mut self) {
        if let Some(timer) = self.intervals.pop() {
            self.cleared.push(timer.id);
        }
    }

    /// Mirrors GBSharedLink.check: increments the live request counter and
    /// clears the cached body when the server reports revocation.
    fn check_once(&mut self) -> bool {
        self.calls += 1;
        if matches!(self.status, 401 | 403 | 404 | 410) {
            self.revoked_calls += 1;
            self.cached.clear();
            false
        } else {
            self.status >= 200 && self.status < 300
        }
    }

    fn revalidate_now(&mut self) {
        if self.running {
            return;
        }
        self.running = true;
        self.check_once();
        self.running = false;
    }

    fn watch(&mut self, interval_override: Option<u64>) {
        if let Some(ms) = interval_override {
            if ms > 0 {
                self.interval_ms = ms;
            }
        }
        self.doc_listeners
            .insert("visibilitychange".to_string(), true);
        self.win_listeners.insert("focus".to_string(), true);
        self.win_listeners.insert("pageshow".to_string(), true);
        self.win_listeners.insert("pagehide".to_string(), true);
        self.start_timer();
    }

    fn visibility_change(&mut self) {
        if self.visible() {
            self.revalidate_now();
            self.start_timer();
        } else {
            self.stop_timer();
        }
    }

    fn on_return(&mut self) {
        if !self.visible() {
            return;
        }
        self.revalidate_now();
        self.start_timer();
    }

    fn page_hide(&mut self) {
        self.stop_timer();
    }

    fn tick(&mut self) {
        let ids: Vec<u64> = self.intervals.iter().map(|t| t.id).collect();
        for id in ids {
            if self.intervals.iter().any(|t| t.id == id) {
                self.revalidate_now();
            }
        }
    }

    fn unwatch(&mut self) {
        self.stopped = true;
        self.stop_timer();
        self.doc_listeners.remove("visibilitychange");
        self.win_listeners.remove("focus");
        self.win_listeners.remove("pageshow");
        self.win_listeners.remove("pagehide");
    }
}

#[test]
fn shared_link_timer_maps_default_bounded_interval() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/js/shared-link-guard.js")?;
    assert!(source.contains("var REVALIDATE_INTERVAL_MS = 60000;"));
    assert!(source.contains("intervalMs = REVALIDATE_INTERVAL_MS"));
    assert!(source.contains("timer = setTimer(revalidate, intervalMs);"));
    assert!(source.contains("var setTimer = win.setInterval"));

    let mut env = GuardEnv::new();
    assert_eq!(REVALIDATE_INTERVAL_MS, 60000);
    env.watch(None);
    assert_eq!(env.intervals.len(), 1);
    assert_eq!(env.intervals[0].ms, REVALIDATE_INTERVAL_MS);
    env.tick();
    assert_eq!(env.calls, 1);
    env.tick();
    assert_eq!(env.calls, 2);
    Ok(())
}

#[test]
fn shared_link_timer_honours_per_view_override() {
    let mut env = GuardEnv::new();
    env.watch(Some(5000));
    assert_eq!(env.intervals.len(), 1);
    assert_eq!(env.intervals[0].ms, 5000);
    assert_eq!(REVALIDATE_INTERVAL_MS, 60000);
}

#[test]
fn shared_link_timer_suspends_when_hidden_and_resumes_when_visible() {
    let mut env = GuardEnv::new();
    env.watch(Some(5000));
    env.visibility_state = "hidden".to_string();
    env.hidden = true;
    env.visibility_change();
    assert!(env.intervals.is_empty());
    let hidden_calls = env.calls;
    env.tick();
    assert_eq!(env.calls, hidden_calls);

    env.visibility_state = "visible".to_string();
    env.hidden = false;
    env.visibility_change();
    assert_eq!(env.intervals.len(), 1);
    assert_eq!(env.calls, hidden_calls + 1);
    env.tick();
    assert_eq!(env.calls, hidden_calls + 2);
}

#[test]
fn shared_link_timer_unload_pageshow_and_unwatch() {
    let mut env = GuardEnv::new();
    env.watch(None);
    assert_eq!(env.intervals.len(), 1);
    env.page_hide();
    assert!(env.intervals.is_empty());
    env.on_return();
    assert_eq!(env.intervals.len(), 1);
    env.unwatch();
    assert!(env.intervals.is_empty());
    assert!(!env.cleared.is_empty());
    assert!(!env.doc_listeners.contains_key("visibilitychange"));
    assert!(!env.win_listeners.contains_key("focus"));
    assert!(!env.win_listeners.contains_key("pageshow"));
    assert!(!env.win_listeners.contains_key("pagehide"));
    env.on_return();
    assert!(env.intervals.is_empty());
}

#[test]
fn shared_link_timer_revocation_clears_cached_content() {
    for status in [401u16, 403, 410] {
        let mut env = GuardEnv::new();
        env.watch(Some(5000));
        env.tick();
        assert_eq!(env.calls, 1);
        assert!(env.cached.first_child().is_some());
        env.status = status;
        env.tick();
        assert_eq!(env.calls, 2);
        assert!(env.cached.hidden);
        assert!(env.cached.first_child().is_none());
        assert_eq!(env.revoked_calls, 1);
    }

    let mut live = GuardEnv::new();
    live.watch(Some(5000));
    let ok = live.check_once();
    assert!(ok);
    assert_eq!(live.revoked_calls, 0);
    assert!(live.cached.first_child().is_some());
}
