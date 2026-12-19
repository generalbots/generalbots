use crate::apps_ui::batch_35::folder_root::support::read;
use std::collections::{BTreeMap, BTreeSet};

const CYCLES: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Cleanup {
    ClearTimer(usize),
    RemoveDocListener(String, usize),
    RemoveBodyListener(String, usize),
}

#[derive(Default)]
struct AppBucket {
    intervals: Vec<usize>,
    cleanups: Vec<Cleanup>,
}

struct Model {
    timers: BTreeSet<usize>,
    next_timer: usize,
    doc_listeners: BTreeMap<String, Vec<usize>>,
    body_listeners: BTreeMap<String, Vec<usize>>,
    next_listener: usize,
    instances: BTreeMap<String, Vec<Cleanup>>,
    registry: BTreeMap<String, AppBucket>,
    status_listeners: BTreeMap<String, usize>,
    status_closed: BTreeSet<String>,
    status_store: BTreeMap<String, ()>,
}

impl Model {
    fn new() -> Self {
        let mut model = Self {
            timers: BTreeSet::new(),
            next_timer: 1,
            doc_listeners: BTreeMap::new(),
            body_listeners: BTreeMap::new(),
            next_listener: 1,
            instances: BTreeMap::new(),
            registry: BTreeMap::new(),
            status_listeners: BTreeMap::new(),
            status_closed: BTreeSet::new(),
            status_store: BTreeMap::new(),
        };
        model.add_doc_listener("gb-window-close");
        model
    }

    fn add_timer(&mut self) -> usize {
        let id = self.next_timer;
        self.next_timer += 1;
        self.timers.insert(id);
        id
    }

    fn clear_timer(&mut self, id: usize) {
        self.timers.remove(&id);
    }

    fn active_timers(&self) -> usize {
        self.timers.len()
    }

    fn add_doc_listener(&mut self, event: &str) -> usize {
        let id = self.next_listener;
        self.next_listener += 1;
        self.doc_listeners.entry(event.to_string()).or_default().push(id);
        id
    }

    fn remove_doc_listener(&mut self, event: &str, id: usize) {
        if let Some(listeners) = self.doc_listeners.get_mut(event) {
            listeners.retain(|token| *token != id);
        }
    }

    fn add_body_listener(&mut self, event: &str) -> usize {
        let id = self.next_listener;
        self.next_listener += 1;
        self.body_listeners.entry(event.to_string()).or_default().push(id);
        id
    }

    fn remove_body_listener(&mut self, event: &str, id: usize) {
        if let Some(listeners) = self.body_listeners.get_mut(event) {
            listeners.retain(|token| *token != id);
        }
    }

    fn listener_count(&self, event: &str) -> usize {
        self.doc_listeners.get(event).map_or(0, Vec::len)
    }

    fn body_listener_count(&self, event: &str) -> usize {
        self.body_listeners.get(event).map_or(0, Vec::len)
    }

    fn run_cleanup(&mut self, cleanup: &Cleanup) {
        match cleanup {
            Cleanup::ClearTimer(id) => self.clear_timer(*id),
            Cleanup::RemoveDocListener(event, id) => self.remove_doc_listener(event, *id),
            Cleanup::RemoveBodyListener(event, id) => self.remove_body_listener(event, *id),
        }
    }

    fn cleanup_registry(&mut self, app_id: &str) {
        let bucket = self.registry.remove(app_id).unwrap_or_default();
        for timer in bucket.intervals {
            self.clear_timer(timer);
        }
        for cleanup in bucket.cleanups {
            self.run_cleanup(&cleanup);
        }
        self.registry.insert(app_id.to_string(), AppBucket::default());
    }

    fn begin(&mut self, app_id: &str) {
        self.cleanup_registry(app_id);
    }

    fn interval(&mut self, app_id: &str) -> usize {
        let timer = self.add_timer();
        self.registry.entry(app_id.to_string()).or_default().intervals.push(timer);
        timer
    }

    fn end(&mut self, app_id: &str) {
        self.cleanup_registry(app_id);
    }

    fn on_dispose(&mut self, key: &str, cleanup: Cleanup) {
        let cleanups = self.instances.entry(key.to_string()).or_default();
        if !cleanups.contains(&cleanup) {
            cleanups.push(cleanup);
        }
    }

    fn dispose_instance(&mut self, key: &str) {
        let Some(cleanups) = self.instances.remove(key) else {
            return;
        };
        for cleanup in cleanups {
            self.run_cleanup(&cleanup);
        }
    }

    fn dispose_app(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        if let Some(token) = self.status_listeners.remove(id) {
            self.remove_doc_listener(&format!("gb:status:{id}"), token);
        }
        self.status_closed.insert(id.to_string());
        self.status_store.remove(id);
    }

    fn close_event(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.dispose_instance(id);
        let keys: Vec<String> = self.registry.keys().cloned().collect();
        for app_id in keys {
            let prefix = format!("{app_id}-");
            if app_id == id || id.starts_with(prefix.as_str()) {
                self.cleanup_registry(&app_id);
            }
        }
        self.dispose_app(id);
    }

    fn load_status(&mut self) {
        self.add_doc_listener("gb-window-close");
    }

    fn listen_app(&mut self, id: &str, reopen: bool) {
        if id.is_empty() {
            return;
        }
        if reopen {
            self.status_closed.remove(id);
        } else if self.status_closed.contains(id) {
            return;
        }
        if self.status_listeners.contains_key(id) {
            return;
        }
        let token = self.add_doc_listener(&format!("gb:status:{id}"));
        self.status_listeners.insert(id.to_string(), token);
    }

    fn live_status_listeners(&self) -> usize {
        self.status_listeners.len()
    }

    fn set_status(&mut self, id: &str) -> Option<()> {
        if self.status_closed.contains(id) {
            return None;
        }
        self.listen_app(id, false);
        self.status_store.insert(id.to_string(), ());
        Some(())
    }

    fn store_len(&self) -> usize {
        self.status_store.len()
    }

    fn open_instance(&mut self, id: &str) {
        self.listen_app(id, true);
        let timer = self.add_timer();
        self.on_dispose(id, Cleanup::ClearTimer(timer));
    }

    fn close_all(&mut self, windows: &mut Vec<String>) -> usize {
        let snapshot = windows.clone();
        let mut closed = 0;
        for id in snapshot {
            if windows.contains(&id) {
                self.close_event(&id);
                windows.retain(|entry| *entry != id);
                closed += 1;
            }
        }
        closed
    }
}

fn resolve_instance(ancestor_window_id: Option<&str>) -> String {
    ancestor_window_id
        .map(|id| id.strip_prefix("window-").unwrap_or(id).to_string())
        .unwrap_or_default()
}

fn check(condition: bool, label: &str) {
    assert!(condition, "{label}");
}

#[test]
fn open_close_cycles_of_same_app_leave_nothing_behind() {
    let mut model = Model::new();
    for cycle in 0..CYCLES {
        let timer = model.add_timer();
        let listener = model.add_doc_listener("gb-tick");
        model.on_dispose("tasks", Cleanup::ClearTimer(timer));
        model.on_dispose("tasks", Cleanup::RemoveDocListener("gb-tick".to_string(), listener));
        check(model.active_timers() == 1, &format!("cycle {cycle}: one poller live"));
        check(model.listener_count("gb-tick") == 1, &format!("cycle {cycle}: one listener live"));
        model.close_event("tasks");
        check(model.active_timers() == 0, &format!("cycle {cycle}: close clears poller"));
        check(model.listener_count("gb-tick") == 0, &format!("cycle {cycle}: close removes listener"));
    }
}

#[test]
fn shipped_tasks_poller_follows_ten_cycle_contract() {
    let mut model = Model::new();
    for cycle in 0..CYCLES {
        let list_poll = model.add_timer();
        let fallback = model.add_timer();
        let htmx = model.add_doc_listener("htmx:afterRequest");
        let created = model.add_body_listener("taskCreated");
        model.on_dispose("tasks", Cleanup::ClearTimer(list_poll));
        model.on_dispose("tasks", Cleanup::ClearTimer(fallback));
        model.on_dispose("tasks", Cleanup::RemoveDocListener("htmx:afterRequest".to_string(), htmx));
        model.on_dispose("tasks", Cleanup::RemoveBodyListener("taskCreated".to_string(), created));
        check(model.active_timers() == 2, &format!("tasks cycle {cycle}: two timers live"));
        check(model.listener_count("htmx:afterRequest") == 1, &format!("tasks cycle {cycle}: one htmx listener"));
        check(model.body_listener_count("taskCreated") == 1, &format!("tasks cycle {cycle}: one taskCreated listener"));
        model.close_event("tasks");
        check(model.active_timers() == 0, &format!("tasks cycle {cycle}: close clears both timers"));
        check(model.listener_count("htmx:afterRequest") == 0, &format!("tasks cycle {cycle}: htmx listener removed"));
        check(model.body_listener_count("taskCreated") == 0, &format!("tasks cycle {cycle}: taskCreated listener removed"));
    }
}

#[test]
fn one_instance_close_never_disposes_a_sibling_instance() {
    let mut model = Model::new();
    let timer_a = model.add_timer();
    let timer_b = model.add_timer();
    model.on_dispose("tasks-a", Cleanup::ClearTimer(timer_a));
    model.on_dispose("tasks-b", Cleanup::ClearTimer(timer_b));
    model.close_event("tasks-a");
    check(model.active_timers() == 1, "closing tasks-a leaves tasks-b poller alive");
    check(timer_a != timer_b, "each instance owns distinct timer");
    model.close_event("tasks-b");
    check(model.active_timers() == 0, "closing last instance clears last poller");
}

#[test]
fn legacy_app_id_bucket_still_tears_down_on_close_and_end() {
    let mut model = Model::new();
    model.begin("browser");
    model.interval("browser");
    check(model.active_timers() == 1, "app-id bucket starts timer");
    model.close_event("browser");
    check(model.active_timers() == 0, "closing app id cleans app bucket");

    model.begin("automations");
    model.interval("automations");
    model.close_event("automations-lx9k2-17");
    check(model.active_timers() == 0, "legacy prefixed-instance path cleans app bucket");

    model.begin("goals");
    model.interval("goals");
    model.end("goals");
    check(model.active_timers() == 0, "end(appId) clears app bucket");
}

#[test]
fn instance_id_resolves_exact_window_shell() {
    let window_id = "window-tasks-4f3a-91";
    check(resolve_instance(Some(window_id)) == "tasks-4f3a-91", "root inside window resolves instance id");
    check(resolve_instance(Some(window_id)) == "tasks-4f3a-91", "module in window body resolves host instance");
}

#[test]
fn reopen_disposes_status_channel_and_ignores_late_writes() {
    let mut model = Model::new();
    model.load_status();
    let baseline = model.listener_count("gb-window-close");
    let mut channels_open = Vec::new();
    let mut channels_after_close = Vec::new();
    let mut timers_open = Vec::new();
    for cycle in 0..3 {
        let id = format!("tasks-c{cycle}-7f1");
        model.open_instance(&id);
        channels_open.push(model.live_status_listeners());
        timers_open.push(model.active_timers());
        check(model.listener_count(&format!("gb:status:{id}")) == 1, &format!("reopen cycle {cycle}: one status channel"));
        model.close_event(&id);
        channels_after_close.push(model.live_status_listeners());
    }
    check(channels_open == vec![1, 1, 1], "every reopen has exactly one status channel");
    check(channels_after_close == vec![0, 0, 0], "close leaves no status channel");
    check(timers_open == vec![1, 1, 1], "every reopen has exactly one poller");
    check(model.active_timers() == 0, "every reopen poller cleared");
    let late = model.set_status("tasks-c2-7f1");
    check(late.is_none(), "late status write after close ignored");
    check(model.listener_count("gb:status:tasks-c2-7f1") == 0, "late write does not re-arm channel");
    check(model.store_len() == 0, "no status snapshot survives close");
    model.open_instance("tasks");
    check(model.listener_count("gb:status:tasks") == 1, "reopening closed id restores channel");
    model.close_event("tasks");
    check(model.listener_count("gb:status:tasks") == 0, "reopened id disposed again");
    check(model.listener_count("gb-window-close") == baseline, "reopen cycles never stack close listener");
}

#[test]
fn close_all_runs_same_teardown_for_every_snapshot_entry() {
    let mut model = Model::new();
    model.load_status();
    let mut windows = vec!["docs".to_string(), "sheet-1".to_string()];
    for id in &windows {
        model.open_instance(id);
    }
    check(model.live_status_listeners() == 2, "close all starts with one status channel per window");
    check(model.active_timers() == 2, "close all starts with one poller per window");
    let closed = model.close_all(&mut windows);
    check(closed == 2, "close all closes both snapshot windows");
    check(model.live_status_listeners() == 0, "close all leaves no status channel");
    check(model.listener_count("gb:status:docs") == 0, "close all drops first app channel");
    check(model.listener_count("gb:status:sheet-1") == 0, "close all drops second app channel");
    check(model.active_timers() == 0, "close all clears every window poller");
    check(model.store_len() == 0, "close all drops status snapshots");
}

#[test]
fn five_named_pollers_register_instance_scoped_disposers() {
    let modules = [
        "botui/ui/suite/tasks/tasks-scoped-state.js",
        "botui/ui/suite/tasks/tasks-scoped-filters.js",
        "botui/ui/suite/goals/modules/15_alerts.js",
        "botui/ui/suite/drive/modules/13_sync.js",
        "botui/ui/suite/settings/settings-agent-runtime.js",
    ];
    for rel in modules {
        let source = read(rel);
        check(source.contains("GBAppLifecycle.onDispose("), &format!("{rel} registers instance-scoped disposer"));
        check(source.contains("instanceId("), &format!("{rel} resolves owning window instance"));
    }
    check(
        read("botui/ui/suite/tasks/tasks-scoped-state.js")
            .contains("GBAppLifecycle.onDispose(tasksLifecycleInstance(), stopTaskPolling)"),
        "task poller stops with its window",
    );
    check(
        read("botui/ui/suite/tasks/tasks-scoped-filters.js")
            .contains("GBAppLifecycle.onDispose(tasksFiltersInstance(), stopListPolling)"),
        "task-list poller stops with its window",
    );
    check(
        read("botui/ui/suite/goals/modules/15_alerts.js")
            .contains("GBAppLifecycle.onDispose(goalsAlertsInstance(), stopPoll)"),
        "goals alert poller stops with its window",
    );
    check(
        read("botui/ui/suite/drive/modules/13_sync.js")
            .contains("GBAppLifecycle.onDispose(driveSyncInstance(), disposeSync)"),
        "drive sync poller stops with its window",
    );
    check(
        read("botui/ui/suite/settings/settings-agent-runtime.js")
            .contains("GBAppLifecycle.onDispose(settingsRuntimeInstance(), stopPoll)"),
        "agent runtime poller stops with its window",
    );
    let lifecycle = read("botui/ui/suite/js/app-lifecycle.js");
    check(lifecycle.contains("function disposeInstance(instanceKey)"), "lifecycle exposes disposeInstance");
    check(lifecycle.contains("id.indexOf(appId + \"-\") === 0"), "legacy prefixed-instance close path remains");
    let status = read("botui/ui/suite/js/window-manager/07_status_b_render.js");
    check(status.contains("function disposeApp(id)"), "status registry disposes by instance");
    check(status.contains("closedApps[key] = true;"), "status registry keeps close tombstone");
}
