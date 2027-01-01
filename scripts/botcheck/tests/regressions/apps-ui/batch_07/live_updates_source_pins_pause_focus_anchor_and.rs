use super::support::{check, require_source};

const SOURCE: &str = "botui/ui/suite/js/live-updates.js";

#[test]
fn live_updates_source_pins_pause_focus_anchor_and_announcements() {
    require_source(
        SOURCE,
        &[
            ("module export", r#"window\.GBLiveUpdates = \{"#),
            ("announcer id", r#"ANNOUNCER_ID = "gb-live-announcer""#),
            ("batch ms", r#"BATCH_MS = 350"#),
            ("dedupe ms", r#"DEDUPE_MS = 5000"#),
            ("pending label", r#"live-updates-pending", "\{count\} updates pending""#),
            ("resume label", r#"live-updates-resume", "Resume updates""#),
            ("pause label", r#"live-updates-pause", "Pause updates""#),
            ("root paused attr", r#"this\.root\.setAttribute\("data-live-paused""#),
            ("pressed attr", r#"this\.pauseButton\.setAttribute\("aria-pressed""#),
            ("pending hidden", r#"this\.pendingNode\.hidden = this\.pending <= 0"#),
            ("offer returns false", r#"this\.hasQueued = true;\s*this\.pending \+= 1;\s*this\.sync\(\);\s*return false;"#),
            ("coalesce queued", r#"this\.queued = payload;"#),
            ("queue items", r#"this\.queuedItems\.push\(payload\)"#),
            ("paused callback", r#"if \(typeof this\.onPause === "function"\) this\.onPause\(\);"#),
            ("resume count", r#"var received = this\.pending;"#),
            ("coalesce apply latest", r#"this\.apply\(this\.queued\)"#),
            ("noncoalesce order", r#"for \(var i = 0; i < items\.length; i \+= 1\) self\.apply\(items\[i\]\);"#),
            ("resume callback", r#"if \(typeof this\.onResume === "function"\) this\.onResume\(received\);"#),
            ("with list", r#"function withList\(list, render\)"#),
            ("capture list", r#"function captureList\(list\)"#),
            ("restore list", r#"function restoreList\(list, snapshot\)"#),
            ("live key", r#"\[data-live-key\]"#),
            ("live action", r#"\[data-live-action=""#),
            ("anchor key", r#"anchorKey"#),
            ("anchor offset", r#"list\.scrollTop \+= offset - snapshot\.anchorOffset;"#),
            ("focus prevent scroll", r#"target\.focus\(\{ preventScroll: true \}\)"#),
            ("announce critical", r#"var assertive = priority === "critical" \|\| priority === "assertive";"#),
            ("assertive write", r#"write\(value, true\);"#),
            ("dedupe window", r#"if \(value === lastText && now - lastAt < dedupe\) return;"#),
            ("batch dedupe tail", r#"if \(outbox\.length && outbox\[outbox\.length - 1\] === value\) return;"#),
            ("batch join", r#"messages\.join\(" · "\)"#),
            ("more suffix", r#"live-updates-more", "\+\{count\} more""#),
            ("announcer role", r#"region\.setAttribute\("role", "status"\)"#),
            ("announcer live", r#"region\.setAttribute\("aria-live", assertive \? "assertive" : "polite"\)"#),
            ("reduced motion", r#"prefers-reduced-motion: reduce"#),
        ],
    );
}

#[derive(Clone)]
struct LiveView {
    coalesce: bool,
    paused: bool,
    pending: usize,
    queued: Option<String>,
    queued_items: Vec<String>,
    has_queued: bool,
    applied: Vec<String>,
    resumed: Vec<usize>,
    paused_calls: usize,
    root_paused: String,
    aria_pressed: String,
    pause_text: String,
    pending_hidden: bool,
    pending_text: String,
}

impl LiveView {
    fn create(coalesce: bool) -> Self {
        Self {
            coalesce,
            paused: false,
            pending: 0,
            queued: None,
            queued_items: Vec::new(),
            has_queued: false,
            applied: Vec::new(),
            resumed: Vec::new(),
            paused_calls: 0,
            root_paused: "false".into(),
            aria_pressed: "false".into(),
            pause_text: "Pause updates".into(),
            pending_hidden: true,
            pending_text: String::new(),
        }
    }

    fn sync(&mut self) {
        self.root_paused = if self.paused { "true" } else { "false" }.into();
        self.aria_pressed = if self.paused { "true" } else { "false" }.into();
        self.pause_text = if self.paused { "Resume updates" } else { "Pause updates" }.into();
        self.pending_hidden = self.pending == 0;
        if self.pending > 0 {
            self.pending_text = format!("{} updates pending", self.pending);
        }
    }

    fn offer(&mut self, payload: &str) -> bool {
        if !self.paused {
            self.applied.push(payload.to_string());
            return true;
        }
        if self.coalesce {
            self.queued = Some(payload.to_string());
        } else {
            self.queued_items.push(payload.to_string());
        }
        self.has_queued = true;
        self.pending += 1;
        self.sync();
        false
    }

    fn set_paused(&mut self, paused: bool) {
        if paused == self.paused {
            return;
        }
        self.paused = paused;
        self.sync();
        if self.paused {
            self.paused_calls += 1;
            return;
        }
        let received = self.pending;
        if self.has_queued {
            if self.coalesce {
                if let Some(payload) = self.queued.clone() {
                    self.applied.push(payload);
                }
            } else {
                let items = self.queued_items.clone();
                for item in items {
                    self.applied.push(item);
                }
            }
        }
        self.queued = None;
        self.queued_items.clear();
        self.has_queued = false;
        self.pending = 0;
        self.sync();
        self.resumed.push(received);
    }
}

#[test]
fn live_updates_fixture_pause_coalesce_queue_and_sync() {
    let mut view = LiveView::create(true);
    check(view.root_paused == "false", "the view starts live");
    check(view.aria_pressed == "false", "the pause control starts unpressed");
    check(view.pending_hidden, "no pending indicator before anything arrives");
    check(view.offer("first") && view.applied.join(",") == "first", "a live payload is applied immediately");

    view.set_paused(true);
    check(view.paused, "the view can be paused");
    check(view.root_paused == "true", "paused state is reflected on the root");
    check(view.aria_pressed == "true", "the control exposes pressed state");
    check(view.pause_text == "Resume updates", "the control names the resume action");
    check(view.paused_calls == 1, "pausing is reported once");

    check(!view.offer("second"), "paused offers are accepted, not lost");
    view.offer("third");
    view.offer("fourth");
    check(view.applied.join(",") == "first", "nothing is applied while paused");
    check(!view.pending_hidden, "the pending indicator appears");
    check(view.pending_text == "3 updates pending", "pending updates are coalesced into one count");

    view.set_paused(false);
    check(view.applied.join(",") == "first,fourth", "resume applies only the latest coalesced payload");
    check(view.pending_hidden, "the pending indicator clears after resume");
    check(view.pause_text == "Pause updates", "the control names the pause action again");
    check(view.resumed.len() == 1 && view.resumed[0] == 3, "resume reports how many updates were collected");

    let mut view2 = LiveView::create(false);
    view2.set_paused(true);
    view2.offer("1");
    view2.offer("2");
    view2.set_paused(false);
    check(view2.applied.join(",") == "1,2", "non-coalescing resume drains the queue in order");
}

#[derive(Clone)]
struct Row {
    key: String,
    top: f64,
    bottom: f64,
    action: Option<String>,
}

impl Row {
    fn rect(&self) -> Rect {
        Rect {
            top: self.top,
            bottom: self.bottom,
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    top: f64,
    bottom: f64,
}

struct ListSnapshot {
    key: Option<String>,
    action: Option<String>,
    wants_focus: bool,
    scroll_top: f64,
    anchor_key: Option<String>,
    anchor_offset: f64,
}

fn capture_list(rows: &[Row], box_rect: Rect, scroll_top: f64, active: Option<(&str, &str)>) -> ListSnapshot {
    let mut snapshot = ListSnapshot {
        key: None,
        action: None,
        wants_focus: false,
        scroll_top,
        anchor_key: None,
        anchor_offset: 0.0,
    };
    if let Some((key, action)) = active {
        snapshot.wants_focus = true;
        snapshot.key = Some(key.to_string());
        snapshot.action = Some(action.to_string());
    }
    for row in rows {
        let rect = row.rect();
        if rect.bottom > box_rect.top + 1.0 {
            snapshot.anchor_key = Some(row.key.clone());
            snapshot.anchor_offset = rect.top - box_rect.top;
            break;
        }
    }
    snapshot
}

fn restore_list(rows: &[Row], box_rect: Rect, snapshot: &ListSnapshot) -> (f64, Option<(String, Option<String>)>) {
    let mut scroll_top = snapshot.scroll_top;
    if let Some(anchor_key) = &snapshot.anchor_key {
        if let Some(anchor) = rows.iter().find(|row| &row.key == anchor_key) {
            let offset = anchor.rect().top - box_rect.top;
            scroll_top += offset - snapshot.anchor_offset;
        }
    }
    let focused = if snapshot.wants_focus {
        snapshot.key.as_ref().and_then(|key| {
            rows.iter().find(|row| &row.key == key).map(|row| {
                let target = if let Some(action) = &snapshot.action {
                    if row.action.as_deref() == Some(action.as_str()) {
                        Some(action.clone())
                    } else {
                        None
                    }
                } else {
                    row.action.clone()
                };
                (row.key.clone(), target)
            })
        })
    } else {
        None
    };
    (scroll_top, focused)
}

#[test]
fn live_updates_fixture_focus_anchor_and_announcements() {
    let list_rect = Rect { top: 0.0, bottom: 200.0 };
    let rows_before = vec![
        Row { key: "a".into(), top: -50.0, bottom: -10.0, action: None },
        Row { key: "b".into(), top: 10.0, bottom: 50.0, action: Some("open".into()) },
    ];
    let snapshot = capture_list(&rows_before, list_rect, 5.0, Some(("b", "open")));
    let rows_after = vec![
        Row { key: "n".into(), top: -40.0, bottom: 0.0, action: None },
        Row { key: "a".into(), top: -50.0, bottom: -10.0, action: None },
        Row { key: "b".into(), top: 80.0, bottom: 120.0, action: Some("open".into()) },
    ];
    let (scroll_top, focused) = restore_list(&rows_after, list_rect, &snapshot);
    check(
        focused.as_ref().is_some_and(|(key, action)| key == "b" && action.as_deref() == Some("open")),
        "focus returns to the same row action after a reorder",
    );
    check(
        focused.as_ref().is_some_and(|(key, _)| key == "b"),
        "the focused row is still the selected item",
    );
    check(scroll_top == 75.0, "the visible anchor keeps its offset after rows are inserted");

    let mut announcer = Announcer::new();
    announcer.announce("queued one", "normal");
    announcer.flush_timers();
    check(announcer.text == "queued one", "a low-priority update is announced once");
    announcer.announce("queued one", "normal");
    announcer.flush_timers();
    check(announcer.text == "queued one", "an identical update inside the dedupe window is not repeated");

    announcer.announce("alpha", "normal");
    announcer.announce("beta", "normal");
    announcer.announce("gamma", "normal");
    announcer.flush_timers();
    check(announcer.text == "alpha · beta · +1 more", "a burst is batched into one announcement");

    announcer.announce("queued low", "normal");
    announcer.announce("Database unavailable — critical", "critical");
    announcer.flush_timers();
    check(announcer.text == "Database unavailable — critical", "a critical state wins over queued chatter");
    check(announcer.aria_live == "assertive", "critical service states are assertive");
    announcer.announce("back to normal", "normal");
    announcer.flush_timers();
    check(announcer.aria_live == "polite", "ordinary updates return to polite announcements");

    check(
        prefers_reduced_motion("(prefers-reduced-motion: reduce)"),
        "reduced-motion preference is reported",
    );
    check(!prefers_reduced_motion("(min-width: 1px)"), "other media queries are not reduced motion");
}

fn prefers_reduced_motion(query: &str) -> bool {
    query.contains("prefers-reduced-motion: reduce")
}

struct Announcer {
    outbox: Vec<String>,
    last_text: String,
    last_at: i64,
    now: i64,
    text: String,
    aria_live: String,
    pending_write: Option<String>,
    flush_scheduled: bool,
}

impl Announcer {
    fn new() -> Self {
        Self {
            outbox: Vec::new(),
            last_text: String::new(),
            last_at: 0,
            now: 10_000,
            text: String::new(),
            aria_live: "polite".into(),
            pending_write: None,
            flush_scheduled: false,
        }
    }

    fn write(&mut self, text: &str, assertive: bool) {
        self.aria_live = if assertive { "assertive" } else { "polite" }.into();
        self.text.clear();
        self.pending_write = Some(text.to_string());
    }

    fn flush(&mut self) {
        if self.outbox.is_empty() {
            return;
        }
        let messages = std::mem::take(&mut self.outbox);
        let text = if messages.len() <= 2 {
            messages.join(" · ")
        } else {
            format!(
                "{} · +{} more",
                messages.iter().take(2).cloned().collect::<Vec<String>>().join(" · "),
                messages.len() - 2
            )
        };
        self.last_text = text.clone();
        self.last_at = self.now;
        self.write(&text, false);
    }

    fn announce(&mut self, text: &str, priority: &str) {
        let value = text.trim().to_string();
        if value.is_empty() {
            return;
        }
        let assertive = priority == "critical" || priority == "assertive";
        if assertive {
            self.flush_scheduled = false;
            self.outbox.clear();
            self.last_text = value.clone();
            self.last_at = self.now;
            self.write(&value, true);
            return;
        }
        if value == self.last_text && self.now - self.last_at < 5000 {
            return;
        }
        if self.outbox.last().is_some_and(|last| last == &value) {
            return;
        }
        self.outbox.push(value);
        self.flush_scheduled = true;
    }

    fn flush_timers(&mut self) {
        loop {
            let mut worked = false;
            if self.flush_scheduled {
                self.flush_scheduled = false;
                self.flush();
                worked = true;
            }
            if let Some(text) = self.pending_write.take() {
                self.text = text;
                worked = true;
            }
            if !worked {
                break;
            }
        }
    }
}
