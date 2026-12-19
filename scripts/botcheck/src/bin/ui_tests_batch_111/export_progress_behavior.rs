//! Rust model of the stubbed-DOM assertions in 84_export_progress_cancel.js.
//! Covers the fast-settle and slow-progress/Cancel flows without a JS VM.

#[derive(Clone, Debug, Default)]
struct Region {
    role: Option<String>,
    live: Option<String>,
    atomic: Option<String>,
    text: Option<String>,
    cancel: Option<String>,
    raw: String,
}

#[derive(Clone, Debug)]
struct ExportMenu {
    delay_ms: u64,
    timer_armed: bool,
    timer_id: Option<u64>,
    next_timer: u64,
    signal_aborted: bool,
    aborts: usize,
    toasts: usize,
    region: Region,
}

impl ExportMenu {
    fn new() -> Self {
        Self {
            delay_ms: 200,
            timer_armed: false,
            timer_id: None,
            next_timer: 0,
            signal_aborted: false,
            aborts: 0,
            toasts: 0,
            region: Region::default(),
        }
    }

    fn start(&mut self) {
        self.next_timer += 1;
        let id = self.next_timer;
        self.timer_armed = true;
        self.timer_id = Some(id);
    }

    fn clear_progress(&mut self) {
        self.timer_armed = false;
        self.timer_id = None;
        self.region = Region::default();
    }

    fn run_timers(&mut self) {
        if self.timer_armed && self.timer_id.is_some() {
            self.region = Region {
                role: Some("status".to_string()),
                live: Some("polite".to_string()),
                atomic: Some("true".to_string()),
                text: Some("In Progress".to_string()),
                cancel: Some("Cancel".to_string()),
                raw: "In ProgressCancel".to_string(),
            };
        }
    }

    fn cancel(&mut self) {
        self.signal_aborted = true;
        self.aborts += 1;
        self.clear_progress();
    }

    fn settle(&mut self, outcome: &str) {
        self.clear_progress();
        if outcome != "cancelled" && outcome == "fallback" {
            self.toasts += 1;
        }
    }
}

#[test]
fn fast_export_settles_before_delay_and_paints_no_progress() {
    let mut menu = ExportMenu::new();
    assert_eq!(menu.delay_ms, 200);
    menu.start();
    assert!(menu.timer_id.is_some(), "delayed paint is armed");
    menu.settle("success");
    assert!(menu.timer_id.is_none(), "settle clears delayed paint");
    menu.run_timers();
    assert!(menu.region.text.is_none());
    assert!(menu.region.cancel.is_none());
    assert_eq!(menu.toasts, 0, "no spurious toast on fast path");
}

#[test]
fn slow_export_paints_polite_status_and_cancel_aborts_to_idle() {
    let mut menu = ExportMenu::new();
    menu.start();
    menu.run_timers();
    assert_eq!(menu.region.role.as_deref(), Some("status"));
    assert_eq!(menu.region.live.as_deref(), Some("polite"));
    assert_eq!(menu.region.atomic.as_deref(), Some("true"));
    assert_eq!(menu.region.text.as_deref(), Some("In Progress"));
    assert_eq!(menu.region.cancel.as_deref(), Some("Cancel"));
    menu.cancel();
    assert_eq!(menu.aborts, 1, "Cancel aborted in-flight request");
    assert!(menu.signal_aborted, "exporter signal is aborted");
    assert!(menu.region.text.is_none());
    assert!(menu.region.cancel.is_none());
    assert_eq!(menu.region.raw, "");
    menu.settle("cancelled");
    assert_eq!(menu.toasts, 0, "cancelled export announces no toast");
    assert_eq!(menu.region.raw, "");
}
