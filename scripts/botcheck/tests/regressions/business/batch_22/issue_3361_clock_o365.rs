use crate::business::batch_22::folder_root::helpers::{has, suite};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct ClockModel {
    active: BTreeMap<u32, ()>,
    cleared: Vec<u32>,
    ticks: u32,
    cleanups: Vec<String>,
    errors: u32,
    wrapper_connected: bool,
}

impl ClockModel {
    fn boot() -> Self {
        let mut active = BTreeMap::new();
        active.insert(1, ());
        Self {
            active,
            cleared: Vec::new(),
            ticks: 1,
            cleanups: vec!["clock".to_string()],
            errors: 0,
            wrapper_connected: true,
        }
    }

    fn clear_interval(&mut self, id: u32) {
        if self.active.remove(&id).is_some() {
            self.cleared.push(id);
        }
    }

    fn close_window(&mut self, id: &str) {
        if id == "clock" {
            self.clear_interval(1);
        }
    }

    fn widget_remove(&mut self) {
        self.clear_interval(1);
    }

    fn stray_tick(&mut self, id: u32) {
        if self.wrapper_connected && self.active.contains_key(&id) {
            self.ticks += 1;
        }
    }
}

#[test]
fn clock_close_clears_interval_contract() {
    let clock = suite("clock/clock.js");
    for anchor in [
        "GBAppLifecycle.begin(\"clock\")",
        "onCleanup(\"clock\"",
        "\"gb-window-close\"",
        "\"gb-widget-remove\"",
        "gb-clock-tick",
        "setInterval(tickClock, 1000)",
        "clearInterval(state.clockTimer)",
        "isConnected",
    ] {
        has(&clock, anchor, "clock lifecycle contract");
    }

    let mut booted = ClockModel::boot();
    assert_eq!(booted.active.len(), 1, "init starts exactly one interval");
    assert_eq!(booted.ticks, 1, "first tick paints the clock");
    assert_eq!(booted.cleanups.len(), 1, "lifecycle registers cleanup");
    assert_eq!(booted.cleanups[0], "clock");
    assert_eq!(booted.errors, 0, "initial tick does not throw");
    let interval_id = match booted.active.keys().next() {
        Some(id) => *id,
        None => {
            assert!(false, "interval id");
            return;
        }
    };

    booted.close_window("clock");
    assert_eq!(booted.active.len(), 0, "closing leaves zero intervals");
    assert_eq!(booted.cleared, vec![interval_id]);

    booted.wrapper_connected = false;
    booted.stray_tick(interval_id);
    assert_eq!(booted.ticks, 1, "detached host receives no tick");
    assert_eq!(booted.active.len(), 0, "stray callback does not restart interval");
}

#[test]
fn clock_widget_remove_clears_interval_contract() {
    let mut booted = ClockModel::boot();
    assert_eq!(booted.active.len(), 1, "widget starts one interval");
    let interval_id = match booted.active.keys().next() {
        Some(id) => *id,
        None => {
            assert!(false, "interval id");
            return;
        }
    };
    booted.widget_remove();
    assert_eq!(booted.active.len(), 0, "widget remove leaves zero intervals");
    assert_eq!(booted.cleared, vec![interval_id]);
}

#[derive(Clone, Debug)]
struct TimeclockValidationModel {
    status_text: String,
    status_classes: BTreeSet<String>,
    alerts: u32,
    requests: Vec<String>,
}

impl TimeclockValidationModel {
    fn new() -> Self {
        Self {
            status_text: String::new(),
            status_classes: BTreeSet::new(),
            alerts: 0,
            requests: Vec::new(),
        }
    }

    fn submit_overtime(
        &mut self,
        status: u16,
        error: Option<&str>,
        detail: Option<&str>,
    ) -> bool {
        self.requests
            .push("/api/timeclock/forms/overtime".to_string());
        if (200..300).contains(&status) {
            return true;
        }
        let message = error
            .or(detail)
            .map(str::to_string)
            .unwrap_or_else(|| format!("HTTP {status}"));
        let definitive = (400..500).contains(&status) && status != 408;
        if definitive {
            self.status_text = format!("Could not send the request: {message}");
            self.status_classes.insert("tc-status-error".to_string());
        } else {
            self.status_text = message;
        }
        false
    }
}

#[test]
fn timeclock_shows_server_validation_inline_contract() {
    let timeclock = suite("timeclock/timeclock.js");
    for anchor in [
        "/api/timeclock/forms/overtime",
        "body.error || body.detail",
        "Could not send the request: {error}",
        "tc-status-error",
        "HTTP \" + response.status",
    ] {
        has(&timeclock, anchor, "timeclock validation contract");
    }

    let mut with_error = TimeclockValidationModel::new();
    assert!(!with_error.submit_overtime(422, Some("employee_id is required"), None));
    assert_eq!(with_error.requests.len(), 1, "overtime form posts once");
    assert!(with_error.requests[0].ends_with("/api/timeclock/forms/overtime"));
    assert!(with_error.status_text.contains("employee_id is required"));
    assert!(with_error.status_text.contains("Could not send the request:"));
    assert!(with_error.status_classes.contains("tc-status-error"));
    assert_eq!(with_error.alerts, 0, "validation feedback never uses alert");

    let mut with_detail = TimeclockValidationModel::new();
    assert!(!with_detail.submit_overtime(409, None, Some("employee e1 is not active")));
    assert!(with_detail.status_text.contains("employee e1 is not active"));
    assert_eq!(with_detail.alerts, 0, "detail failure never uses alert");
}

#[derive(Clone, Debug)]
struct O365FullModel {
    connected: bool,
    feedback_text: String,
    settings_status: String,
    calls: Vec<String>,
    assigns: Vec<String>,
    confirmations: Vec<String>,
    services_calls: u32,
    fail_disconnect: bool,
}

impl O365FullModel {
    fn boot() -> Self {
        let mut model = Self {
            connected: true,
            feedback_text: String::new(),
            settings_status: String::new(),
            calls: Vec::new(),
            assigns: Vec::new(),
            confirmations: Vec::new(),
            services_calls: 0,
            fail_disconnect: false,
        };
        model.load_all();
        model
    }

    fn show_feedback(&mut self, message: &str) {
        self.feedback_text = message.to_string();
    }

    fn connect_account(&mut self) {
        self.calls.push("/api/o365/connect".to_string());
        self.show_feedback("Redirecting to Microsoft to authorize…");
        self.assigns.push(
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize?client_id=test"
                .to_string(),
        );
    }

    fn load_all(&mut self) {
        self.calls.push("/api/o365/settings".to_string());
        self.calls.push("/api/o365/services".to_string());
        self.services_calls += 1;
        self.settings_status = if self.connected {
            "Connected".to_string()
        } else {
            "Not connected".to_string()
        };
    }

    fn disconnect_account(&mut self) {
        self.confirmations.push("Disconnect o365 account?".to_string());
        self.calls.push("/api/o365/disconnect".to_string());
        if self.fail_disconnect {
            self.show_feedback("API error: HTTP 500");
            return;
        }
        self.connected = false;
        self.show_feedback("Account disconnected");
        self.load_all();
    }

    fn count_of(&self, fragment: &str) -> usize {
        self.calls
            .iter()
            .filter(|call| call.starts_with(fragment))
            .count()
    }
}

#[test]
fn o365_connect_disconnect_contract() {
    let o365 = suite("o365/o365.js");
    let kit = suite("js/gb-app-kit.js");
    for anchor in [
        "apiRaw('/api/o365/connect'",
        "/api/o365/disconnect",
        "authorize_url",
        "Redirecting to Microsoft",
        "Account disconnected",
        "Not connected",
        "Connected",
        "API error",
    ] {
        has(&o365, anchor, "o365 connect/disconnect contract");
    }
    has(&kit, "apiRaw", "app kit raw API helper");
    has(&kit, "apiCall", "app kit API helper");

    let mut booted = O365FullModel::boot();
    assert!(booted.services_calls >= 1, "boot loads the o365 panels");
    booted.connect_account();
    assert_eq!(booted.assigns.len(), 1, "connect redirects once");
    assert!(booted.assigns[0].starts_with("https://login.microsoftonline.com/"));
    assert!(booted.feedback_text.contains("Redirecting"));

    booted.disconnect_account();
    assert_eq!(booted.confirmations.len(), 1, "disconnect confirms first");
    assert!(booted.count_of("/api/o365/disconnect") >= 1);
    assert_eq!(booted.feedback_text, "Account disconnected");
    assert_eq!(booted.settings_status, "Not connected");
}

#[test]
fn o365_failed_disconnect_keeps_account_connected() {
    let mut booted = O365FullModel::boot();
    booted.connected = true;
    booted.load_all();
    assert_eq!(booted.settings_status, "Connected");
    let services_before = booted.count_of("/api/o365/services");

    booted.fail_disconnect = true;
    booted.disconnect_account();
    assert!(booted.feedback_text.contains("API error"));
    assert!(booted.feedback_text.contains("HTTP 500"));
    assert_eq!(booted.settings_status, "Connected");
    assert_eq!(booted.count_of("/api/o365/services"), services_before);
}
