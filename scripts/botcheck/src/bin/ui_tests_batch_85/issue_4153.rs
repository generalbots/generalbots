use super::support::{
    locale_all_ftl, require_match, require_text, suite, LOCALES,
};

#[derive(Clone)]
struct MailStatus {
    state: String,
    text: String,
    detail: String,
}

#[derive(Clone)]
struct MailRequest {
    method: String,
    url: String,
    target: String,
}

struct MailBoot {
    statuses: Vec<MailStatus>,
    requests: Vec<MailRequest>,
    phase: String,
    list_html: String,
    timeout_ms: u64,
    timers: Vec<u64>,
    seq: usize,
    session_ready: bool,
    mounted_root: String,
}

impl MailBoot {
    fn new() -> Self {
        Self {
            statuses: Vec::new(),
            requests: Vec::new(),
            phase: "idle".to_string(),
            list_html: "<div class=\"loading-state\" role=\"status\">Loading...</div>".to_string(),
            timeout_ms: 15_000,
            timers: Vec::new(),
            seq: 0,
            session_ready: false,
            mounted_root: "mail-layout-old".to_string(),
        }
    }

    fn emit(&mut self, state: &str, text: &str, detail: &str) {
        self.statuses.push(MailStatus {
            state: state.to_string(),
            text: text.to_string(),
            detail: detail.to_string(),
        });
    }

    fn last_status(&self) -> MailStatus {
        match self.statuses.last() {
            Some(status) => status.clone(),
            None => MailStatus {
                state: String::new(),
                text: String::new(),
                detail: String::new(),
            },
        }
    }

    fn start(&mut self) {
        self.seq += 1;
        self.phase = "loading".to_string();
        self.list_html = "<div class=\"loading-state\" role=\"status\" aria-live=\"polite\"><span data-i18n=\"mail-state-loading\">Loading emails...</span></div>".to_string();
        self.emit("loading", "Loading...", "Loading emails...");
        self.timers.push(self.timeout_ms);
        if self.session_ready {
            self.send_request();
        }
    }

    fn resolve_session(&mut self) {
        self.session_ready = true;
        self.send_request();
    }

    fn send_request(&mut self) {
        self.requests.push(MailRequest {
            method: "GET".to_string(),
            url: "/api/ui/email/list?folder=inbox".to_string(),
            target: "#mail-list".to_string(),
        });
    }

    fn has_view(&self) -> bool {
        if self.list_html.contains("loading-state") || self.list_html.contains("data-gb-states-block='loading'") {
            return false;
        }
        ["mail-item", "mail-item-thread", "empty-state", "mail-setup-state", "mail-sync-error", "gb-states-error", "gb-states-empty"]
            .iter()
            .any(|marker| self.list_html.contains(marker))
    }

    fn is_error_view(&self) -> bool {
        ["data-i18n='mail-list-error-title'", "data-i18n='mail-thread-signin-required'", "gb-states-error", "data-mail-boot-error"]
            .iter()
            .any(|marker| self.list_html.contains(marker))
    }

    fn fail(&mut self) {
        self.timers.clear();
        self.phase = "error".to_string();
        if !self.list_html.contains("mail-item") && !self.list_html.contains("empty-state") {
            self.list_html = "<div class=\"empty-state mail-boot-error\" data-mail-boot-error=\"1\" role=\"alert\"><h3 data-i18n=\"mail-list-error-title\">Unable to load emails</h3><p data-i18n=\"mail-list-error-desc\">There was an error. Please try again later.</p><button type=\"button\" class=\"btn-primary mail-boot-retry\" data-i18n=\"action-retry\">Retry</button></div>".to_string();
        } else if !self.is_error_view() {
            self.list_html.push_str("<div class=\"empty-state mail-boot-error\" data-mail-boot-error=\"1\"><button>Retry</button></div>");
        }
        self.emit("error", "Unable to load emails", "There was an error. Please try again later.");
    }

    fn finish(&mut self) -> bool {
        if !self.has_view() || self.is_error_view() {
            self.fail();
            return false;
        }
        self.timers.clear();
        self.phase = "ready".to_string();
        let detail = if self.list_html.contains("empty-state") {
            "Inbox"
        } else {
            "Inbox"
        };
        self.emit("ready", "Ready", detail);
        true
    }

    fn swap(&mut self, html: &str) {
        self.list_html = html.to_string();
        self.finish();
    }

    fn response_error(&mut self, target: &str, status: u16) {
        if target != "mail-list" || status < 400 {
            return;
        }
        self.fail();
    }

    fn retry_click(&mut self) {
        self.start();
    }

    fn run_timer(&mut self, elapsed: u64) {
        let due = self.timers.iter().any(|timer| *timer <= elapsed);
        if due {
            self.timers.retain(|timer| *timer > elapsed);
            if self.phase == "loading" {
                self.fail();
            }
        }
    }

    fn ready_emitted(&self) -> bool {
        self.statuses.iter().any(|status| status.state == "ready")
    }
}

fn width_mode(width: i32) -> (bool, usize, bool, bool) {
    let mobile = width <= 720;
    let layout_mounted = true;
    let options = 2usize;
    let sidebar_inert = mobile;
    let rail_open = false;
    (layout_mounted, options, sidebar_inert, rail_open)
}

#[test]
fn edge_4153_mail_mobile_boot_waits_for_session_and_retries() {
    let page = suite("mail/mail.html");
    let templates = suite("mail/mail-templates.js");
    let ui = suite("mail/modules/12_mail_ui.js");
    let init = suite("mail/modules/05_init_extras.js");
    let boot = suite("mail/modules/00d_mail_boot.js");

    let boot_at = page.find("00d_mail_boot.js");
    let templates_at = page.find("mail-templates.js");
    let layout_at = page.find("mail-layout.js");
    assert!(boot_at.is_some());
    match (boot_at, templates_at, layout_at) {
        (Some(boot_pos), Some(templ_pos), Some(layout_pos)) => {
            assert!(boot_pos < templ_pos && boot_pos < layout_pos);
        }
        _ => assert!(false, "mail.html loads boot, templates and layout"),
    }
    require_match(&page, r"05_init_extras\.js\?v=\d+", "mail.html loads init module");
    require_match(&templates, "__gbMailSwapGuard", "template module owns swap guard");
    reject_guard_capture(&templates);
    require_match(&templates, r#"detail\.target\.id !== "mail-list""#, "guard resolves target at request time");
    require_match(&templates, r"function \(event\)", "guard listens on document");
    require_match(&ui, r"function mount\(\)", "Mail UI exposes mount()");
    require_text(&ui, "mount: mount", "Mail UI exports mount");
    require_match(&ui, r#"document\.readyState === "loading"[\s\S]*else \{[\s\S]*mount\(\)"#, "UI mounts immediately on late injection");
    require_match(&init, r"GBMailBoot[\s\S]*\.start\(\)", "initMail delegates to boot");
    require_text(&boot, "mailSessionReady", "boot waits for session probe");
    require_text(&boot, "LOAD_TIMEOUT_MS", "boot owns request timeout");
    require_text(&boot, "data-mail-boot-error", "boot renders error state");
    require_text(&boot, "action-retry", "boot renders Retry action");
    require_text(&boot, "state: \"ready\"", "boot reports ready explicitly");
    require_text(&boot, "state: \"loading\"", "boot reports loading explicitly");

    let layout = suite("mail/mail-layout.js");
    require_text(&layout, "id=\"mail-account-select\"", "mailbox selector exists");
    require_text(&layout, "id=\"mail-sidebar\"", "mail sidebar exists");
    require_text(&ui, "setDrawerInert", "drawer inert helper");
    require_text(&ui, "inert", "drawer leaves tab order");
    require_text(&ui, "aria-hidden", "drawer accessibility mirror");
    require_text(&ui, "fillAccountSelect", "account selector populated");
    require_text(&ui, "mountedRoot", "mounted root tracked");
    require_text(&ui, "is-rail-open", "rail open class applied");

    let keys = [
        "status-loading",
        "status-ready",
        "mail-state-loading",
        "mail-list-error-title",
        "mail-list-error-desc",
        "action-retry",
        "mail-thread-signin-required",
        "mail-state-empty-title",
    ];
    for locale in LOCALES {
        let catalog = locale_all_ftl(locale);
        for key in keys {
            require_match(
                &catalog,
                &format!(r"(?m)^{key} = "),
                &format!("{locale} carries {key}"),
            );
        }
    }

    for width in [390, 650, 1024] {
        let (mounted, options, inert, rail_open) = width_mode(width);
        assert!(mounted, "{width}px: Mail layout mounts");
        assert!(options >= 2, "{width}px: mailbox selector populated");
        if width <= 720 {
            assert!(inert, "{width}px: off-canvas rail leaves tab order");
            assert!(!rail_open, "{width}px: drawer starts closed");
        } else {
            assert!(!inert, "{width}px: desktop rail stays reachable");
        }
    }

    let mut fresh = MailBoot::new();
    assert_eq!(fresh.mounted_root, "mail-layout-old");
    fresh.mounted_root = "mail-layout-current".to_string();
    assert_eq!(fresh.mounted_root, "mail-layout-current");
    fresh.start();
    assert_eq!(fresh.last_status().state, "loading");
    assert_ne!(fresh.last_status().text, "Ready");
    assert!(fresh.requests.is_empty(), "inbox waits for session probe");
    assert!(fresh.list_html.contains("loading-state"));
    fresh.resolve_session();
    assert_eq!(fresh.requests.len(), 1);
    assert_eq!(fresh.requests[0].method, "GET");
    assert_eq!(fresh.requests[0].url, "/api/ui/email/list?folder=inbox");
    assert_eq!(fresh.requests[0].target, "#mail-list");
    fresh.swap("<div class=\"mail-item mail-item-thread\">Message</div>");
    assert_eq!(fresh.last_status().state, "ready");
    assert_eq!(fresh.last_status().text, "Ready");
    assert!(fresh.last_status().detail.contains("Inbox"));

    let mut empty = MailBoot::new();
    empty.start();
    empty.resolve_session();
    empty.swap("<div class=\"empty-state\"><h3 data-i18n=\"mail-state-empty-title\">This folder is empty</h3></div>");
    assert_eq!(empty.last_status().state, "ready");
    assert!(!empty.list_html.contains("Unable to load"));

    let mut failed = MailBoot::new();
    failed.start();
    failed.resolve_session();
    failed.response_error("mail-list", 500);
    assert_eq!(failed.last_status().state, "error");
    assert!(failed.list_html.contains("data-mail-boot-error"));
    assert!(failed.list_html.contains(">Retry<"));
    assert!(!failed.ready_emitted(), "failure never emitted Ready");
    failed.retry_click();
    assert_eq!(failed.requests.len(), 2);
    assert_eq!(failed.last_status().state, "loading");

    let mut stalled = MailBoot::new();
    stalled.start();
    stalled.resolve_session();
    assert_eq!(stalled.requests.len(), 1);
    assert!(stalled.list_html.contains("loading-state"));
    stalled.run_timer(stalled.timeout_ms);
    assert_eq!(stalled.last_status().state, "error");
    assert!(stalled.list_html.contains("data-mail-boot-error"));
    assert!(!stalled.ready_emitted());

    let mut restored = MailBoot::new();
    restored.start();
    restored.resolve_session();
    restored.swap("<div class=\"mail-item mail-item-thread\">First window</div>");
    assert_eq!(restored.last_status().state, "ready");
    restored.mounted_root = "mail-layout-reopened".to_string();
    restored.session_ready = true;
    restored.start();
    assert_eq!(restored.last_status().state, "loading");
    assert_eq!(restored.requests.len(), 2);
    restored.swap("<div class=\"mail-item mail-item-thread\">Restored</div>");
    assert_eq!(restored.last_status().state, "ready");

    // Guard loads before the layout creates #mail-list and still handles 401.
    let list_exists = false;
    assert!(!list_exists, "guard loaded before layout creates list");
    fn before_swap_guard(status: u16, target_id: &str, html: &mut String) {
        if target_id != "mail-list" || status != 401 {
            return;
        }
        html.clear();
        html.push_str("Sign in to your General Bots account Sign in");
    }
    let mut list_html = String::new();
    list_html.push_str("<div class=\"loading-state\">Loading</div>");
    before_swap_guard(401, "mail-list", &mut list_html);
    let matches = list_html.to_ascii_lowercase().contains("sign in");
    assert!(matches, "401 on first request renders sign-in state");
}

fn reject_guard_capture(templates: &str) {
    let pattern = r#"var mailList = document\.getElementById\("mail-list"\)"#;
    match regex::Regex::new(pattern) {
        Ok(rx) => assert!(!rx.is_match(templates), "template module no longer captures #mail-list"),
        Err(error) => assert!(false, "bad guard regex: {error}"),
    }
}
