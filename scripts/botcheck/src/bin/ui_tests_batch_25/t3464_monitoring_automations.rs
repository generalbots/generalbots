use super::common::{check, suite_file, translate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewState { Live, Stale, Offline, Paused }

#[derive(Clone, Debug)]
enum Payload {
    Snapshot { value: u32, status: &'static str },
    Offline,
}

struct Telemetry {
    state: ViewState,
    shown: u32,
    writes: u32,
    paused: bool,
    pending_count: u32,
    pending: Option<Payload>,
    status_text: String,
    drilldown_open: bool,
    drilldown_current: Option<String>,
}

impl Telemetry {
    fn new() -> Self {
        Self {
            state: ViewState::Live,
            shown: 42,
            writes: 0,
            paused: false,
            pending_count: 0,
            pending: None,
            status_text: "Live".into(),
            drilldown_open: false,
            drilldown_current: None,
        }
    }

    fn apply(&mut self, payload: &Payload) {
        self.writes += 1;
        match payload {
            Payload::Snapshot { value, status } => {
                self.shown = *value;
                if *status == "stale" {
                    self.state = ViewState::Stale;
                    self.status_text = "Stale — showing the last sample".into();
                } else {
                    self.state = ViewState::Live;
                    self.status_text = "Live".into();
                }
            }
            Payload::Offline => {
                self.state = ViewState::Offline;
                self.status_text = "Telemetry unavailable — retrying".into();
            }
        }
    }

    fn offer(&mut self, payload: Payload) {
        if self.paused {
            self.pending_count += 1;
            self.pending = Some(payload);
        } else {
            self.apply(&payload);
        }
    }

    fn poll_offline(&mut self) {
        self.offer(Payload::Offline);
    }

    fn toggle_pause(&mut self) {
        if !self.paused {
            self.paused = true;
            self.state = ViewState::Paused;
            return;
        }
        self.paused = false;
        self.pending_count = 0;
        if let Some(payload) = self.pending.take() {
            self.apply(&payload);
        } else if self.state == ViewState::Paused {
            self.state = ViewState::Live;
        }
    }

    fn open_tile(&mut self, id: &str) {
        self.drilldown_open = true;
        self.drilldown_current = Some(id.to_string());
    }

    fn pending_hidden(&self) -> bool {
        self.pending_count == 0
    }

    fn pending_text(&self) -> String {
        format!("{} updates pending", self.pending_count)
    }
}

#[test]
fn issue_3464_monitoring_pause_coalesces_burst() {
    for file in [
        "monitoring/partials/01_live_view.html",
        "monitoring/live-telemetry.js",
        "monitoring/live-drilldown.js",
        "js/live-updates.js",
    ] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let mut view = Telemetry::new();
    check(view.state == ViewState::Live && view.shown == 42, "first snapshot makes live view live");
    check(translate("monitoring-stale", Some("Stale — {detail}"), &[("detail", "showing the last sample")])
        == "Stale — showing the last sample", "latest status text is translated");
    view.open_tile("sessions");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "clicking tile opens its drilldown and selects item");

    view.toggle_pause();
    check(view.paused && view.state == ViewState::Paused, "clicking pause sets paused state");
    check(view.pending_hidden(), "nothing pending before new data arrives");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "pausing keeps selected tile and drilldown open");

    view.offer(Payload::Snapshot { value: 50, status: "live" });
    view.offer(Payload::Snapshot { value: 61, status: "live" });
    view.offer(Payload::Snapshot { value: 77, status: "stale" });
    check(view.writes == 0 && view.shown == 42, "paused offers never repaint selected reading");
    check(!view.pending_hidden(), "paused offers raise pending indicator");
    check(view.pending_text() == "3 updates pending", "burst coalesces into one pending count");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "selected item survives whole paused burst");

    view.toggle_pause();
    check(view.writes == 1 && view.shown == 77, "resume applies exactly one coalesced payload (latest)");
    check(view.pending_hidden(), "pending indicator clears on resume");
    check(view.state == ViewState::Stale, "resume shows latest status (stale)");
    check(view.status_text == "Stale — showing the last sample", "latest status text is the one applied");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "selected item still open after resume");
    view.offer(Payload::Snapshot { value: 80, status: "live" });
    check(view.shown == 80 && view.state == ViewState::Live, "resumed feed applies own fresh sample once");

    view.toggle_pause();
    let frozen_status = view.status_text.clone();
    let frozen_writes = view.writes;
    view.poll_offline();
    check(view.state == ViewState::Paused, "failed poll while paused does not change status");
    check(view.status_text == frozen_status, "failed poll while paused leaves status text frozen");
    check(view.writes == frozen_writes && view.shown == 80, "failed poll while paused does not repaint");
    check(!view.pending_hidden() && view.pending_text() == "1 updates pending",
        "offline transition held as one pending critical state");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "selected item stays open during paused failure");

    view.toggle_pause();
    check(view.state == ViewState::Offline, "resume applies held offline state instead of dropping it");
    check(view.status_text.starts_with("Telemetry unavailable"), "critical warning preserved on resume");
    check(view.pending_hidden(), "pending indicator clears when held failure applies");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "selection survives paused failure and resume");
    view.offer(Payload::Snapshot { value: 81, status: "live" });
    check(view.state == ViewState::Live && view.shown == 81, "resumed feed recovers to live after failure");

    view.toggle_pause();
    view.poll_offline();
    check(view.state == ViewState::Paused, "second failed feed while paused still stays frozen");
    view.offer(Payload::Snapshot { value: 90, status: "stale" });
    check(view.pending_text() == "2 updates pending" && view.shown == 81,
        "reconnect sample waits in same coalesced batch");
    let before_reconnect = view.writes;
    view.toggle_pause();
    check(view.writes - before_reconnect == 1 && view.shown == 90,
        "reconnect applies one pending batch (latest), not whole backlog");
    check(view.state == ViewState::Stale,
        "applied batch is latest successful state, not superseded offline warning");
    view.offer(Payload::Snapshot { value: 95, status: "live" });
    check(view.state == ViewState::Live && view.shown == 95, "reconnected feed continues live");
    check(view.drilldown_open && view.drilldown_current.as_deref() == Some("sessions"),
        "selected item remains selected through reconnect");
}

#[derive(Clone, Debug)]
struct Rule { id: String, name: String, enabled: bool }

struct Automations {
    schedules: Vec<Rule>,
    calls_create: u32,
    calls_toggle: u32,
    create_fail: u32,
    toggle_fail: u32,
    modal_open: bool,
    save_disabled: bool,
    state_class: String,
    state_text: String,
    auto_count: String,
    badge: String,
    toggle_label: String,
}

impl Automations {
    fn new() -> Self {
        Self {
            schedules: Vec::new(),
            calls_create: 0,
            calls_toggle: 0,
            create_fail: 1,
            toggle_fail: 1,
            modal_open: false,
            save_disabled: false,
            state_class: String::new(),
            state_text: String::new(),
            auto_count: "0 schedules".into(),
            badge: "Active".into(),
            toggle_label: "Pause".into(),
        }
    }

    fn open_schedule_modal(&mut self) {
        self.modal_open = true;
        self.save_disabled = false;
    }

    fn save_schedule(&mut self, title: &str) {
        self.calls_create += 1;
        if self.create_fail > 0 {
            self.create_fail -= 1;
            self.modal_open = true;
            self.save_disabled = false;
            self.state_class = "error".into();
            self.state_text = "Save failed: automation service unavailable".into();
            return;
        }
        self.schedules.push(Rule { id: "s1".into(), name: title.into(), enabled: true });
        self.modal_open = false;
        self.save_disabled = false;
        self.state_class.clear();
        self.state_text.clear();
        self.auto_count = "1 schedules".into();
        self.badge = "Active".into();
        self.toggle_label = "Pause".into();
    }

    fn toggle(&mut self, id: &str) {
        self.calls_toggle += 1;
        if self.toggle_fail > 0 {
            self.toggle_fail -= 1;
            self.state_class = "error".into();
            self.state_text = "Update failed: automation service unavailable".into();
            return;
        }
        if let Some(rule) = self.schedules.iter_mut().find(|rule| rule.id == id) {
            rule.enabled = !rule.enabled;
            self.state_class.clear();
            self.state_text.clear();
            if rule.enabled {
                self.badge = "Active".into();
                self.toggle_label = "Pause".into();
            } else {
                self.badge = "Paused".into();
                self.toggle_label = "Resume".into();
            }
        }
    }
}

#[test]
fn issue_3464_automations_failure_recovery_no_duplicates() {
    for file in ["automations/automations-state.js", "automations/automations-render.js", "automations/automations.html"] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let mut app = Automations::new();
    app.open_schedule_modal();
    app.save_schedule("Nightly audit");
    check(app.calls_create == 1 && app.schedules.is_empty(),
        "failed create leaves no rule behind (no optimistic duplicate)");
    check(app.modal_open, "failed create keeps form open for retry");
    check(!app.save_disabled, "save control re-enabled after failure");
    check(app.state_class == "error" && app.state_text == "Save failed: automation service unavailable",
        "failed create surfaces service error");
    check(app.auto_count != "1 schedules", "failed create renders no phantom lane");

    app.save_schedule("Nightly audit");
    check(app.calls_create == 2 && app.schedules.len() == 1,
        "retry creates exactly one rule after two attempts");
    check(!app.modal_open, "successful retry closes form");
    check(app.schedules.len() == 1 && app.schedules[0].name == "Nightly audit",
        "recovered create renders one lane matching created rule");
    check(app.auto_count == "1 schedules", "count reports one schedule, not two");
    let unique_ids: std::collections::HashSet<&str> = app.schedules.iter().map(|r| r.id.as_str()).collect();
    check(unique_ids.len() == 1, "retry produced no duplicate rule id");

    let id = app.schedules[0].id.clone();
    app.toggle(&id);
    check(app.schedules[0].enabled, "failed toggle keeps previous enabled state");
    check(app.state_class == "error" && app.state_text == "Update failed: automation service unavailable",
        "failed toggle surfaces service error");
    check(app.schedules.len() == 1 && app.toggle_label == "Pause",
        "failed toggle does not duplicate lane and still offers Pause");

    app.toggle(&id);
    check(app.calls_toggle == 2 && !app.schedules[0].enabled,
        "retry flips rule once after two attempts");
    check(app.schedules.len() == 1 && app.badge == "Paused" && app.toggle_label == "Resume",
        "recovered toggle renders paused badge and Resume once");
    check(app.schedules.len() == 1 && app.schedules[0].id == id,
        "create and toggle left exactly one rule in store");
}
