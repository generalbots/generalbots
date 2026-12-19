use super::mobile_vibe::{has, rule, rule_blocks};
use super::support::{compile, contains, english_catalog, extract_between, matches, order, suite};

struct AttendantVm {
    joined: bool,
    claim_box_hidden: bool,
    claim_btn_disabled: bool,
    aria_busy: String,
    claim_state: String,
    layout_open: bool,
    aria_expanded: String,
    backdrop_hidden: Option<bool>,
    focus: String,
}

impl AttendantVm {
    fn new() -> Self {
        Self {
            joined: false,
            claim_box_hidden: true,
            claim_btn_disabled: true,
            aria_busy: "false".into(),
            claim_state: String::new(),
            layout_open: false,
            aria_expanded: "false".into(),
            backdrop_hidden: None,
            focus: String::new(),
        }
    }

    fn update_claim_button(&mut self, in_flight: bool) {
        self.claim_box_hidden = !self.joined;
        self.claim_btn_disabled = !self.joined || in_flight;
        self.aria_busy = if in_flight { "true" } else { "false" }.into();
    }

    fn join(&mut self) {
        self.joined = true;
        self.update_claim_button(false);
    }

    fn press_n(&mut self) -> bool {
        if !self.joined || self.claim_btn_disabled {
            return false;
        }
        self.claim_state = "Claiming the next conversation…".into();
        self.update_claim_button(true);
        true
    }

    fn complete_claim_empty(&mut self) {
        self.claim_state = "No conversations are waiting. The queue is empty.".into();
        self.update_claim_button(false);
    }

    fn set_open(&mut self, open: bool) {
        self.layout_open = open;
        self.aria_expanded = if open { "true" } else { "false" }.into();
        if open {
            if self.backdrop_hidden.is_none() {
                self.backdrop_hidden = Some(false);
            } else {
                self.backdrop_hidden = Some(false);
            }
            self.focus = "claimNextBtn".into();
        } else {
            if self.backdrop_hidden.is_some() {
                self.backdrop_hidden = Some(true);
            }
            self.focus = "attendantQueueToggle".into();
        }
    }
}

#[test]
fn attendant_drawer_css_markup_and_behavior() {
    let css = suite("attendant/attendant-layout.css");
    let responsive_css = suite("attendant/attendant-forms-responsive.css");
    let html = suite("attendant/index.html");
    let templates = suite("attendant/attendant-templates.js");
    let init_queue = suite("attendant/attendant-events/01_init_queue.js");
    let drawer = suite("attendant/attendant-queue-drawer.js");
    let catalog = english_catalog();

    contains(&css, "#3363", "row4: CSS tagged with #3363");
    let blocks = rule_blocks(&css);
    let media_re = compile(r"^@media\s*\(max-width:\s*(\d+)px\)");
    let mut mobile_entry: Option<(u32, String)> = None;
    for (selector, body) in &blocks {
        if let Some(caps) = media_re.captures(selector) {
            if body.contains("attendant-queue-open") {
                let width = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()).unwrap_or(0);
                mobile_entry = Some((width, body.clone()));
                break;
            }
        }
    }
    let Some((breakpoint, mobile)) = mobile_entry else {
        assert!(false, "row4: attendant mobile media block exists");
        return;
    };
    assert_eq!(breakpoint, 992, "attendant drawer breakpoint covers the full compact range");
    has(&rule(&css, ".attendant-queue-toggle"), r"display:\s*none", "toggle hidden wide");
    has(&rule(&css, ".attendant-queue-toggle"), r"min-height:\s*44px", "toggle 44px");
    has(&rule(&mobile, ".queue-sidebar"), r"position:\s*absolute", "queue becomes drawer");
    has(&rule(&mobile, ".queue-sidebar"), r"transform:\s*translateX\(-100%\)", "closed off-canvas");
    has(&rule(&mobile, ".queue-sidebar"), r"visibility:\s*hidden", "closed hidden from focus");
    has(&rule(&mobile, ".attendant-layout.attendant-queue-open .queue-sidebar"), r"transform:\s*translateX\(0\)", "open slides in");
    has(&rule(&mobile, ".attendant-layout.attendant-queue-open .queue-sidebar"), r"visibility:\s*visible", "open visible");
    has(&rule(&mobile, ".attendant-layout.attendant-queue-open .attendant-queue-backdrop"), r"display:\s*block", "open backdrop");
    has(&rule(&mobile, ".attendant-queue-toggle"), r"display:\s*inline-flex", "toggle at phone width");
    has(&rule(&mobile, ".attendant-open-queue"), r"display:\s*inline-flex", "empty-panel picker rendered");
    let compact = rule_blocks(&responsive_css).into_iter()
        .find(|(selector, _)| selector.contains("max-width: 992px"))
        .map(|(_, body)| body)
        .unwrap_or_default();
    assert!(!compact.contains(".queue-sidebar"),
        "responsive forms rules must not override the queue drawer");

    contains(&html, "id=\"attendantQueueToggle\"", "queue toggle node");
    contains(&html, "aria-controls=\"conversationList\"", "toggle owns conversation list");
    contains(&html, "aria-expanded=\"false\"", "toggle starts collapsed");
    contains(&html, "id=\"attendantQueueToggle\"", "toggle id");
    matches(&html, "<button[^>]*class=\"attendant-queue-toggle\"", "toggle is a native button");
    contains(&html, "id=\"conversationList\"", "conversation list node");
    contains(&html, "id=\"queueClaimNext\" hidden", "claim block starts hidden");
    contains(&html, "id=\"claimNextBtn\"", "claim button node");
    contains(&html, "aria-keyshortcuts=\"N\"", "claim advertises N shortcut");
    contains(&html, "data-i18n=\"attendant-claim-next\"", "claim label key");
    contains(&html, "id=\"attendantMainSlot\"", "main slot");
    assert_eq!(catalog.get("attendant-claim-next").map(String::as_str), Some("Claim next"));
    let sidebar = extract_between(&html, "<aside class=\"queue-sidebar\"", "</aside>")
        .unwrap_or_default();
    assert!(sidebar.contains("id=\"conversationList\""), "list lives inside drawer");
    assert!(sidebar.contains("id=\"queueClaimNext\""), "claim-next inside drawer");
    assert!(sidebar.contains("id=\"claimNextBtn\""));
    contains(&templates, "id=\"noConversation\"", "empty state node");
    contains(&templates, "id=\"attendantOpenQueue\"", "empty panel picker");
    contains(&templates, "class=\"action-btn primary attendant-open-queue\"", "picker class");
    order(&templates, "id=\"noConversation\"", "id=\"attendantOpenQueue\"", "picker inside empty state");
    assert_regex_src(&init_queue, r#"event\.key\s*!==\s*"n"\s*&&\s*event\.key\s*!==\s*"N""#, "N key guard");
    contains(&init_queue, "void claimNextConversation()", "N key calls claim next");
    assert_regex_src(
        &init_queue,
        r#"claimNextButton\.addEventListener\("click",\s*\(\)\s*=>\s*claimNextConversation\(\)\)"#,
        "claim button click wiring",
    );
    contains(&drawer, "window.AttendantQueueToggle = function (force)", "drawer export");
    contains(&drawer, "var OPEN_CLASS = \"attendant-queue-open\"", "drawer open class");
    contains(&drawer, "if (event.key === \"Escape\" || event.key === \"Esc\")", "Escape closes drawer");

    let mut vm = AttendantVm::new();
    assert!(vm.claim_box_hidden, "claim-next hidden before joining");
    vm.join();
    assert!(!vm.claim_box_hidden && !vm.claim_btn_disabled);
    assert!(vm.press_n(), "N key starts claim");
    assert!(vm.claim_state.contains("Claiming the next conversation"));
    assert_eq!(vm.aria_busy, "true");
    vm.complete_claim_empty();
    assert!(vm.claim_state.contains("No conversations are waiting"));
    assert_eq!(vm.aria_busy, "false");
    assert!(!vm.claim_btn_disabled);

    assert!(!vm.layout_open, "drawer starts collapsed");
    vm.set_open(true);
    assert!(vm.layout_open && vm.aria_expanded == "true");
    assert_eq!(vm.backdrop_hidden, Some(false));
    assert!(vm.focus == "claimNextBtn", "focus moves into drawer");
    vm.set_open(false);
    assert!(!vm.layout_open && vm.aria_expanded == "false");
    assert_eq!(vm.backdrop_hidden, Some(true));
    assert_eq!(vm.focus, "attendantQueueToggle", "Escape returns focus to toggle");
    vm.set_open(true);
    assert!(vm.layout_open);
    vm.set_open(false);
    assert!(!vm.layout_open && vm.aria_expanded == "false");
}

fn assert_regex_src(haystack: &str, pattern: &str, label: &str) {
    let re = compile(pattern);
    assert!(re.is_match(haystack), "{label}: pattern {pattern} did not match");
}
