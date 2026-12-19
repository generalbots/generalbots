use super::support::{file_exists, require_text};
use std::collections::BTreeMap;

struct HtmxQueue {
    in_flight: BTreeMap<String, String>,
    queued: BTreeMap<String, String>,
    calls: Vec<(String, String)>,
}

impl HtmxQueue {
    fn new() -> Self {
        Self {
            in_flight: BTreeMap::new(),
            queued: BTreeMap::new(),
            calls: Vec::new(),
        }
    }

    fn dispatch(&mut self, source: &str, request: &str) -> bool {
        if self.in_flight.contains_key(source) {
            self.queued.insert(source.to_string(), request.to_string());
            return false;
        }
        self.in_flight
            .insert(source.to_string(), request.to_string());
        self.calls.push((source.to_string(), request.to_string()));
        true
    }

    fn settle(&mut self, source: &str, request: &str) -> Option<String> {
        match self.in_flight.get(source) {
            Some(current) if current == request => {
                self.in_flight.remove(source);
            }
            _ => {}
        }
        let next = self.queued.remove(source)?;
        self.in_flight
            .insert(source.to_string(), next.clone());
        self.calls.push((source.to_string(), next.clone()));
        Some(next)
    }
}

#[test]
fn slides_open_modules_exist_and_publish_open_contract() {
    for module in [
        "botui/ui/suite/slides/modules/98_open_guard.js",
        "botui/ui/suite/slides/modules/99_init.js",
        "botui/ui/suite/slides/modules/04_events.js",
    ] {
        assert!(file_exists(module), "slides open module missing: {module}");
    }
    let guard = read_suite("slides/modules/98_open_guard.js");
    require_text(&guard, "__gbSlidesOpenState", "slides open state");
    require_text(&guard, "gbSlidesOpenGeneration", "slides open generation");
    let init = read_suite("slides/modules/99_init.js");
    require_text(&init, "function loadDeckById(id)", "deck loader");
}

fn read_suite(rel: &str) -> String {
    let path = format!("botui/ui/suite/{rel}");
    super::support::read(&path)
}

#[test]
fn slides_open_queue_keeps_view_and_filmstrip_sources_separate() {
    let mut queue = HtmxQueue::new();
    let view = "slides-content";
    let thumbs = "sidebar-thumbs";
    assert!(queue.dispatch(view, "view:A"), "A view reaches htmx first");
    assert!(queue.dispatch(thumbs, "thumbs:A"), "A filmstrip has its own source");
    assert!(!queue.dispatch(view, "view:B"), "B view waits on the canvas source");
    assert!(!queue.dispatch(thumbs, "thumbs:B"), "B filmstrip waits on the rail source");
    assert!(!queue.dispatch(view, "view:C"), "C view uses queue:last on the canvas");
    assert!(!queue.dispatch(thumbs, "thumbs:C"), "C filmstrip uses queue:last on the rail");

    assert_eq!(queue.settle(view, "view:A"), Some("view:C".to_string()));
    assert_eq!(queue.settle(thumbs, "thumbs:A"), Some("thumbs:C".to_string()));
    let mut view_calls: Vec<&str> = Vec::new();
    let mut saw_b = false;
    for (source, request) in &queue.calls {
        if source.as_str() == view && request.starts_with("view:") {
            view_calls.push(request.as_str());
        }
        if request.as_str() == "view:B" || request.as_str() == "thumbs:B" {
            saw_b = true;
        }
    }
    assert_eq!(view_calls, vec!["view:A", "view:C"]);
    assert!(!saw_b, "superseded B never reaches the server");
}
