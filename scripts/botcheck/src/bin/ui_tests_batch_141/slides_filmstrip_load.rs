#[derive(Clone, Debug)]
struct LoadState {
    content: String,
    active_key: String,
    current_key: String,
    status: String,
    retry: Option<usize>,
    pending: Option<(usize, usize)>,
    next_token: usize,
    calls: Vec<usize>,
}

impl LoadState {
    fn new() -> Self {
        Self {
            content: "Slide 1 de 5".to_string(),
            active_key: "slide-0".to_string(),
            current_key: "slide-0".to_string(),
            status: String::new(),
            retry: None,
            pending: None,
            next_token: 0,
            calls: Vec::new(),
        }
    }

    fn request(&mut self, slide: usize) -> usize {
        self.next_token += 1;
        let token = self.next_token;
        self.calls.push(slide);
        self.active_key = format!("slide-{slide}");
        self.pending = Some((token, slide));
        self.status.clear();
        self.retry = None;
        token
    }

    fn respond_success(&mut self, token: usize, slide: usize) -> bool {
        let Some((latest, _)) = self.pending else {
            return false;
        };
        if token != latest {
            return false;
        }
        self.content = format!("Slide {} de 5", slide + 1);
        self.active_key = format!("slide-{slide}");
        self.current_key = format!("slide-{slide}");
        self.pending = None;
        self.retry = None;
        self.status.clear();
        true
    }

    fn respond_invalid(&mut self, token: usize) -> bool {
        let Some((latest, slide)) = self.pending else {
            return false;
        };
        if token != latest {
            return false;
        }
        self.active_key = self.current_key.clone();
        self.status = "The current deck was not changed; retry the slide.".to_string();
        self.retry = Some(slide);
        self.pending = None;
        false
    }
}

#[test]
fn slides_filmstrip_failure_and_stale_completion_model() {
    let mut failed = LoadState::new();
    let original = failed.content.clone();
    let token = failed.request(2);
    assert_eq!(failed.active_key, "slide-2", "optimistic thumb while loading");
    let swapped = failed.respond_invalid(token);
    assert!(!swapped, "error fragment is never swapped");
    assert_eq!(failed.content, original, "previous page markup preserved");
    assert_eq!(failed.active_key, "slide-0", "current highlight rolls back");
    assert_eq!(failed.current_key, "slide-0", "current key rolls back");
    assert!(failed.status.contains("current deck was not changed"));
    assert_eq!(failed.retry, Some(2), "retry re-requests same slide");
    let retry_token = failed.request(2);
    assert_eq!(failed.calls, vec![2, 2]);
    assert!(failed.respond_success(retry_token, 2));
    assert!(failed.content.contains("Slide 3 de 5"));
    assert_eq!(failed.retry, None, "success clears retry control");

    let mut stale = LoadState::new();
    let older = stale.request(1);
    let newer = stale.request(3);
    assert_eq!(stale.calls, vec![1, 3], "two rapid clicks issue two requests");
    assert_eq!(stale.active_key, "slide-3", "newest clicked thumb owns state");
    assert!(stale.respond_success(newer, 3), "newer response swaps");
    assert!(stale.content.contains("Slide 4 de 5"));
    assert!(!stale.respond_success(older, 1), "older completion rejected before swap");
    assert!(stale.content.contains("Slide 4 de 5"), "stale response leaves newer page");
    assert_eq!(stale.current_key, "slide-3", "stable key remains newer slide");
}
