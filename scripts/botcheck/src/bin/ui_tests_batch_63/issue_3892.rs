use super::support::{read, regex, require_match, require_text, suite, LOCALES};

fn opening_tag(source: &str) -> String {
    let pattern = regex(r#"(?s)<div\s+class="rules-list"[\s\S]*?>"#);
    match pattern.find(source) {
        Some(found) => found.as_str().to_string(),
        None => {
            assert!(false, "the rules list markup is missing");
            String::new()
        }
    }
}

fn attr_from_tag(tag: &str, name: &str) -> String {
    let marker = format!("{name}=\"");
    let at = match tag.find(&marker) {
        Some(index) => index,
        None => return String::new(),
    };
    let rest = match tag.get(at + marker.len()..) {
        Some(text) => text,
        None => return String::new(),
    };
    match rest.find('"') {
        Some(end) => match rest.get(..end) {
            Some(value) => value.to_string(),
            None => String::new(),
        },
        None => String::new(),
    }
}

#[derive(Clone, Debug)]
pub struct StateBlock {
    pub kind: String,
    pub role: String,
    pub aria_live: String,
    pub aria_busy: Option<String>,
    pub title: String,
    pub desc: String,
    pub action: Option<String>,
}

pub struct RuleHost {
    tag: String,
    pub block: Option<StateBlock>,
    pub content_present: bool,
    pub inputs: usize,
    pub rule_items: usize,
    pub toggles: usize,
    pub toggle_checked: bool,
    pub content_text: String,
    pub host_aria_busy: Option<String>,
    pub triggers: Vec<String>,
}

impl RuleHost {
    fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_string(),
            block: None,
            content_present: false,
            inputs: 0,
            rule_items: 0,
            toggles: 0,
            toggle_checked: false,
            content_text: String::new(),
            host_aria_busy: None,
            triggers: Vec::new(),
        }
    }

    fn attr(&self, name: &str) -> String {
        attr_from_tag(&self.tag, name)
    }

    fn opted_in(&self) -> bool {
        !self.attr("data-gb-states").is_empty() || !self.attr("data-gb-empty-title").is_empty()
    }

    fn has_content(&self) -> bool {
        self.content_present || self.inputs > 0 || !self.content_text.trim().is_empty()
    }

    fn clear(&mut self) {
        self.block = None;
        self.host_aria_busy = None;
    }

    fn key_or_fallback(&self, key_attr: &str, fallback_attr: &str, default: &str) -> String {
        let fallback = self.attr(fallback_attr);
        if !fallback.is_empty() {
            return fallback;
        }
        let key = self.attr(key_attr);
        if key.is_empty() {
            default.to_string()
        } else {
            key
        }
    }

    fn skeleton(&mut self) {
        self.clear();
        self.block = Some(StateBlock {
            kind: "loading".to_string(),
            role: "status".to_string(),
            aria_live: "polite".to_string(),
            aria_busy: Some("true".to_string()),
            title: "Loading…".to_string(),
            desc: String::new(),
            action: None,
        });
        self.host_aria_busy = Some("true".to_string());
    }

    fn paint_empty(&mut self) {
        self.clear();
        let title = self.key_or_fallback(
            "data-gb-empty-title",
            "data-gb-empty-title-fallback",
            "Nothing here yet",
        );
        let desc = self.key_or_fallback(
            "data-gb-empty-desc",
            "data-gb-empty-desc-fallback",
            "There is nothing to show here yet.",
        );
        let action = self.key_or_fallback(
            "data-gb-empty-action",
            "data-gb-empty-action-fallback",
            "Create a rule",
        );
        self.block = Some(StateBlock {
            kind: "empty".to_string(),
            role: "status".to_string(),
            aria_live: "polite".to_string(),
            aria_busy: None,
            title,
            desc,
            action: if action.is_empty() { None } else { Some(action) },
        });
    }

    fn paint_error(&mut self) {
        self.clear();
        let title = self.key_or_fallback(
            "data-gb-error-title",
            "data-gb-error-title-fallback",
            "Something went wrong",
        );
        let desc = self.key_or_fallback(
            "data-gb-error-desc",
            "data-gb-error-desc-fallback",
            "This content could not be loaded. Try again.",
        );
        self.block = Some(StateBlock {
            kind: "error".to_string(),
            role: "alert".to_string(),
            aria_live: "assertive".to_string(),
            aria_busy: None,
            title,
            desc,
            action: Some("Try again".to_string()),
        });
    }

    fn before_request(&mut self) {
        if !self.opted_in() || self.has_content() {
            return;
        }
        // The skeleton is scheduled after a delay; responseError cancels it.
    }

    fn after_swap(&mut self) {
        if !self.opted_in() {
            return;
        }
        self.clear();
        if self.has_content() {
            return;
        }
        self.paint_empty();
    }

    fn response_error(&mut self) {
        if !self.opted_in() {
            return;
        }
        self.clear();
        self.paint_error();
    }

    fn retry(&mut self) {
        let trigger = self.attr("hx-trigger");
        if trigger.starts_with("load") {
            self.triggers.push("load".to_string());
        }
    }

    fn click_action(&mut self) {
        let kind = match &self.block {
            Some(block) => block.kind.clone(),
            None => return,
        };
        if kind == "error" {
            self.skeleton();
            self.retry();
        }
    }

    fn full_text(&self) -> String {
        let mut text = self.content_text.clone();
        if let Some(block) = &self.block {
            text.push_str(&block.title);
            text.push_str(&block.desc);
            if let Some(action) = &block.action {
                text.push_str(action);
            }
        }
        text
    }
}

#[test]
fn mail_rules_empty_and_error_runtime_states() {
    let html = suite("mail/mail.html");
    let tag = opening_tag(&html);

    let mut host = RuleHost::new(&tag);
    host.after_swap();
    let block = match &host.block {
        Some(value) => value.clone(),
        None => {
            assert!(false, "no shared state block was rendered");
            return;
        }
    };
    assert_eq!(block.kind, "empty", "empty 200 paints empty state");
    assert_eq!(block.role, "status", "empty state is status region");
    assert_eq!(block.aria_live, "polite", "empty state is polite");
    assert_eq!(block.title, "No rules yet", "localized empty title");
    assert_eq!(
        block.action.as_deref(),
        Some("Create a rule"),
        "empty state offers creating rule"
    );
    assert_eq!(host.inputs, 0, "empty mailbox renders no switch");
    assert!(!host.full_text().contains("Auto-archive newsletters"), "no invented rule");
    assert!(!host.full_text().contains("Label work emails"), "no invented label rule");

    let mut host = RuleHost::new(&tag);
    host.before_request();
    host.response_error();
    let block = match &host.block {
        Some(value) => value.clone(),
        None => {
            assert!(false, "no error state block rendered");
            return;
        }
    };
    assert_eq!(block.kind, "error", "failed 5xx paints error state");
    assert_eq!(block.role, "alert", "error state is alert");
    assert_eq!(block.aria_live, "assertive", "error state is assertive");
    assert_eq!(block.title, "Could not load your rules", "localized error title");
    assert_eq!(block.action.as_deref(), Some("Try again"), "error offers retry");
    assert_eq!(host.inputs, 0, "failed lookup renders no switch");
    assert!(!host.full_text().contains("No rules yet"), "failure not claimed empty");
    host.click_action();
    assert_eq!(host.triggers.len(), 1, "retry re-issues rules request");
    assert_eq!(host.triggers[0], "load", "retry uses load trigger");
    let loading = match &host.block {
        Some(value) => value.clone(),
        None => {
            assert!(false, "retry paints loading state");
            return;
        }
    };
    assert_eq!(loading.kind, "loading", "retry paints loading block");
    assert!(
        loading.aria_busy.as_deref() == Some("true")
            || host.host_aria_busy.as_deref() == Some("true"),
        "retry paints busy loading state"
    );

    let mut host = RuleHost::new(&tag);
    host.content_present = true;
    host.inputs = 1;
    host.rule_items = 1;
    host.toggles = 1;
    host.toggle_checked = true;
    host.content_text = "Vendor mail".to_string();
    host.after_swap();
    assert_eq!(host.rule_items, 1, "returned rule rendered exactly once");
    assert_eq!(host.toggles, 1, "returned rule keeps single switch");
    assert!(host.toggle_checked, "stored enabled state retained");
    assert!(host.block.is_none(), "empty state not painted over stored rule");
}

#[test]
fn mail_rules_static_handler_dialogs_and_locales() {
    let mail = suite("mail/mail.html");
    let partial = read("botui/ui/suite/mail/partials/06_dialogs.html");
    for (index, source) in [mail.as_str(), partial.as_str()].iter().enumerate() {
        let tag = opening_tag(source);
        assert!(
            tag.contains("data-gb-states=\"list\""),
            "rules list {index} uses shared states"
        );
        assert!(
            tag.contains("data-gb-empty-title=\"mail-rules-empty-title\""),
            "rules list {index} empty title key"
        );
        assert!(
            tag.contains("data-gb-empty-action=\"mail-rules-empty-action\""),
            "rules list {index} create action key"
        );
        assert!(
            tag.contains("data-gb-error-title=\"mail-rules-error-title\""),
            "rules list {index} error title key"
        );
        assert!(
            tag.contains("data-gb-error-desc=\"mail-rules-error-desc\""),
            "rules list {index} error desc key"
        );
    }

    let handler = read("botserver/crates/botemail/src/handlers/htmx/list_templates_htmx.rs");
    let start = match handler.find("pub async fn list_rules_htmx") {
        Some(index) => index,
        None => {
            assert!(false, "list_rules_htmx was not found");
            0
        }
    };
    let end = match handler.find("pub async fn update_rule_status") {
        Some(index) => index,
        None => {
            assert!(false, "update_rule_status was not found");
            0
        }
    };
    assert!(end > start, "handler slice bounds are valid");
    let source = match handler.get(start..end) {
        Some(text) => text,
        None => {
            assert!(false, "handler slice could not be read");
            ""
        }
    };
    assert!(!source.contains("Auto-archive newsletters"), "sample rule removed");
    assert!(!source.contains("Label work emails"), "sample label rule removed");
    require_match(
        source,
        r"if rules\.is_empty\(\)\s*\{\s*return axum::response::Html\(String::new\(\)\)(?:\.into_response\(\))?;",
        "empty lookup returns empty 200 body",
    );
    require_match(
        source,
        r"Ok\(Err\(error\)\)\s*=>\s*\{[\s\S]*?StatusCode::INTERNAL_SERVER_ERROR",
        "database error returns 5xx",
    );
    require_match(
        source,
        r"\n\s*Err\(error\)\s*=>\s*\{[\s\S]*?StatusCode::INTERNAL_SERVER_ERROR",
        "task failure returns 5xx",
    );

    let states = suite("js/gb-states.js");
    require_text(&states, "data-gb-states-block", "shared renderer mounts state blocks");
    require_text(&states, "empty-state-action", "shared renderer builds action nodes");
    require_text(&states, "gb-state-retry", "shared error retry key");

    for lang in LOCALES {
        let catalog = read(&format!("botlib/locales/{lang}/email.ftl"));
        for key in ["mail-rules-error-title", "mail-rules-error-desc"] {
            let pattern = format!(r"(?m)^{key} = (.+)$");
            let compiled = regex(&pattern);
            let value = compiled.captures(&catalog).and_then(|captures| {
                captures
                    .get(1)
                    .map(|found| found.as_str().trim().to_string())
            });
            assert!(
                matches!(value.as_deref(), Some(text) if !text.is_empty()),
                "{lang}/email.ftl is missing {key}"
            );
        }
    }
}
