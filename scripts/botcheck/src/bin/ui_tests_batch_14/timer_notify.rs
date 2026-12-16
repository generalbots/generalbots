use super::common::{read_rel, Checks};

const NOTIFY_KEY: &str = "gb-timer-notify-chat";
const MAX_CUSTOM_SECONDS: i64 = 24 * 60 * 60;

#[derive(Clone)]
struct Event {
    kind: String,
    delivered: bool,
    opt_in: Option<bool>,
}

enum Interval {
    Tick,
    Retry { text: String, attempts: i64 },
}

struct TimerHarness {
    total_seconds: i64,
    remaining: i64,
    running: bool,
    ends_at: Option<i64>,
    sessions: i64,
    mode_min: i64,
    mode_label: Option<String>,
    mode_type: String,
    completed_key: Option<i64>,
    opt_in: bool,
    composer: bool,
    clock: i64,
    sent: Vec<String>,
    events: Vec<Event>,
    deep_links: Vec<String>,
    intervals: Vec<Option<Interval>>,
    clears: usize,
    sessions_text: String,
}

impl TimerHarness {
    fn new(has_composer: bool, opt_in: bool, clock: i64) -> Self {
        Self {
            total_seconds: 25 * 60,
            remaining: 25 * 60,
            running: false,
            ends_at: None,
            sessions: 0,
            mode_min: 25,
            mode_label: None,
            mode_type: "fixed".to_string(),
            completed_key: None,
            opt_in,
            composer: has_composer,
            clock,
            sent: Vec::new(),
            events: Vec::new(),
            deep_links: Vec::new(),
            intervals: Vec::new(),
            clears: 0,
            sessions_text: String::new(),
        }
    }

    fn next_mode_min(min: i64) -> i64 {
        match min {
            5 => 15,
            15 => 25,
            _ => 5,
        }
    }

    fn label_for(&self, min: i64) -> String {
        match min {
            5 => "Short Break".to_string(),
            15 => "Long Break".to_string(),
            _ => "Focus".to_string(),
        }
    }

    fn current_label(&self) -> String {
        match &self.mode_label {
            Some(label) => label.clone(),
            None => self.label_for(self.mode_min),
        }
    }

    fn clear_interval(&mut self, index: usize) {
        if let Some(slot) = self.intervals.get_mut(index) {
            if slot.is_some() {
                *slot = None;
                self.clears += 1;
            }
        }
    }

    fn sync_sessions(&mut self) {
        if self.sessions > 0 {
            self.sessions_text = if self.sessions == 1 {
                "1 session completed".to_string()
            } else {
                format!("{} sessions completed", self.sessions)
            };
        }
    }

    fn timer_message(label: &str, minutes: i64) -> String {
        format!(
            "[Timer] {label} finished ({minutes} min). Please confirm the session is over and suggest the next step."
        )
    }

    fn notify(&mut self, text: &str) -> bool {
        let mut delivered = false;
        if !self.opt_in {
            self.events.push(Event {
                kind: "gb-timer-complete".to_string(),
                delivered: false,
                opt_in: Some(false),
            });
            return false;
        }
        if self.composer {
            self.sent.push(text.to_string());
            delivered = true;
        }
        if !delivered {
            self.deep_links.push("chat".to_string());
            self.intervals.push(Some(Interval::Retry {
                text: text.to_string(),
                attempts: 0,
            }));
        }
        self.events.push(Event {
            kind: "gb-timer-complete".to_string(),
            delivered,
            opt_in: None,
        });
        delivered
    }

    fn fire_retry(&mut self, index: usize) {
        let (text, attempts) = match self.intervals.get(index) {
            Some(Some(Interval::Retry { text, attempts })) => (text.clone(), *attempts + 1),
            _ => return,
        };
        if let Some(Some(Interval::Retry { attempts: a, .. })) = self.intervals.get_mut(index) {
            *a = attempts;
        }
        if self.composer {
            self.clear_interval(index);
            self.sent.push(text);
            return;
        }
        if attempts >= 20 {
            self.clear_interval(index);
        }
    }

    fn apply_mode(&mut self, min: i64) {
        let mins = if min == 0 { 25 } else { min };
        self.mode_min = mins;
        self.mode_label = None;
        self.mode_type = "fixed".to_string();
        self.total_seconds = mins * 60;
        self.remaining = self.total_seconds;
        self.running = false;
        self.ends_at = None;
        self.completed_key = None;
        self.intervals.clear();
    }

    fn set_mode(&mut self, min: i64, _label: &str) -> bool {
        let mins = if min == 0 { 25 } else { min };
        if mins == self.mode_min && self.mode_type == "fixed" {
            return true;
        }
        let paused = !self.running && self.remaining > 0 && self.remaining < self.total_seconds;
        if self.running || paused {
            return false;
        }
        self.apply_mode(mins);
        true
    }

    fn enter_ready(&mut self, from_min: i64, at: i64) {
        let to_min = Self::next_mode_min(from_min);
        self.mode_min = to_min;
        self.mode_label = None;
        self.mode_type = "fixed".to_string();
        self.total_seconds = to_min * 60;
        self.remaining = self.total_seconds;
        self.running = false;
        self.ends_at = None;
    }

    fn complete_phase(&mut self, finished_at: Option<i64>) {
        let key = finished_at.unwrap_or(self.clock);
        if self.completed_key == Some(key) {
            return;
        }
        self.completed_key = Some(key);
        let from_min = self.mode_min;
        let minutes = (self.total_seconds + 59) / 60;
        let label = self.current_label();
        self.sessions += 1;
        self.sync_sessions();
        self.enter_ready(from_min, key);
        let _ = self.notify(&Self::timer_message(&label, minutes));
    }

    fn start(&mut self) {
        if self.running {
            return;
        }
        if self.remaining <= 0 {
            self.remaining = self.total_seconds;
        }
        self.running = true;
        self.ends_at = Some(self.clock + self.remaining * 1000);
        self.intervals.push(Some(Interval::Tick));
    }

    fn fire_interval(&mut self, index: usize) {
        let kind = match self.intervals.get(index) {
            Some(Some(Interval::Tick)) => 0,
            Some(Some(Interval::Retry { .. })) => 1,
            _ => return,
        };
        if kind == 1 {
            self.fire_retry(index);
            return;
        }
        if self.running {
            if let Some(ends_at) = self.ends_at {
                let diff = ends_at - self.clock;
                self.remaining = if diff <= 0 { 0 } else { (diff + 999) / 1000 };
            }
        } else {
            self.remaining -= 1;
        }
        if self.remaining <= 0 {
            self.remaining = 0;
            self.complete_phase(self.ends_at);
        }
    }
}

#[test]
fn timer_notify_opt_in_contract() {
    let source = read_rel("botui/ui/suite/timer/timer.js");
    let mut checks = Checks::new();
    checks.check(source.contains("var NOTIFY_KEY = \"gb-timer-notify-chat\";"), "NOTIFY_KEY constant");
    checks.check(source.contains("notify: notifyBot"), "notify is exposed on GBTimer");
    checks.check(source.contains("typeof window.openDeepLink === \"function\""), "opens chat deep link");
    checks.check(source.contains("openDeepLink(\"chat\", {})"), "deep link app is chat");
    checks.check(source.contains("attempts >= 20"), "retry is bounded to 20 attempts");
    checks.check(source.contains("}, 250);"), "retry interval is 250ms");
    checks.check(source.contains("gb-timer-complete"), "completion event dispatched");
    checks.check(MAX_CUSTOM_SECONDS == 86400, "custom duration cap");

    let quiet = TimerHarness::new(true, false, 1_000);
    let mut quiet = quiet;
    checks.check(!quiet.notify("[Timer] Focus finished (25 min)."), "quiet notify returns false");
    checks.check_eq(quiet.sent.len(), 0, "nothing sent by default");
    checks.check_eq(quiet.events.len(), 1, "completion event still dispatched");
    checks.check_eq(quiet.events[0].kind.as_str(), "gb-timer-complete", "event name");
    checks.check_eq(quiet.events[0].delivered, false, "event reports no delivery");
    checks.check_eq(quiet.events[0].opt_in, Some(false), "event names missing opt-in");
    checks.check_eq(quiet.deep_links.len(), 0, "no chat window without opt-in");
    checks.check_eq(quiet.intervals.len(), 0, "no retry without opt-in");

    let mut open = TimerHarness::new(true, true, 1_000);
    checks.check(open.notify("[Timer] Focus finished (25 min)."), "delivered when opt-in + composer");
    checks.check_eq(open.sent.len(), 1, "bot receives exactly one message");
    checks.check(open.sent[0].starts_with("[Timer]"), "message tagged as timer event");
    checks.check_eq(open.events.len(), 1, "gb-timer-complete event dispatched");
    checks.check_eq(open.events[0].delivered, true, "event reports delivery");
    checks.check_eq(open.deep_links.len(), 0, "no chat open when composer exists");
    checks.check_eq(open.intervals.len(), 0, "no retry when composer exists");

    let mut closed = TimerHarness::new(false, true, 1_000);
    checks.check(!closed.notify("[Timer] Short Break finished (5 min)."), "no delivery while chat closed");
    checks.check_eq(closed.deep_links.len(), 1, "chat app opened");
    checks.check_eq(closed.deep_links.first().map(String::as_str), Some("chat"), "chat is opened");
    checks.check_eq(closed.intervals.len(), 1, "one bounded retry scheduled");
    checks.check_eq(closed.sent.len(), 0, "nothing sent before composer exists");
    closed.fire_interval(0);
    checks.check_eq(closed.sent.len(), 0, "missing composer still does not send");
    closed.composer = true;
    closed.fire_interval(0);
    checks.check_eq(closed.sent.len(), 1, "retry delivers once composer exists");
    checks.check(closed.intervals[0].is_none(), "retry stops after one delivery");

    let mut bounded = TimerHarness::new(false, true, 1_000);
    bounded.notify("[Timer] Long Break finished (15 min).");
    for _ in 0..25 {
        if bounded.intervals[0].is_some() {
            bounded.fire_interval(0);
        }
    }
    checks.check(bounded.clears > 0, "missing composer retry is bounded and cleared");

    let clock = 1_700_000_000_000_i64;
    let mut run = TimerHarness::new(true, true, clock);
    run.set_mode(0, "Focus");
    run.start();
    checks.check_eq(run.intervals.len(), 1, "countdown interval armed");
    run.clock += 25 * 60 * 1000;
    run.fire_interval(0);
    checks.check_eq(run.sent.len(), 1, "time up notifies bot once opt-in on");
    checks.check(run.sent[0].contains("Focus finished"), "label and duration travel with it");
    checks.check_eq(run.sessions_text.as_str(), "1 session completed", "session counter works");

    let _ = NOTIFY_KEY;
    checks.finish("timer_notify");
}
