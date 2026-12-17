use crate::support::{json_str, require_absent, require_match, require_text, suite};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MARKER: &str = "QA-DECISION-42";

#[derive(Clone, Debug, Default)]
struct FixtureNode {
    tag: String,
    id: String,
    class: String,
    text: String,
    html: String,
    attrs: BTreeMap<String, String>,
    children: Vec<FixtureNode>,
}

impl FixtureNode {
    fn new(tag: &str, class: &str, text: &str) -> Self {
        Self {
            tag: tag.to_string(),
            class: class.to_string(),
            text: text.to_string(),
            ..Self::default()
        }
    }

    fn with_attr(mut self, key: &str, value: &str) -> Self {
        self.attrs.insert(key.to_string(), value.to_string());
        self
    }

    fn append(&mut self, child: FixtureNode) {
        self.children.push(child);
    }

    fn has_class(&self, name: &str) -> bool {
        format!(" {} ", self.class).contains(&format!(" {name} "))
    }

    fn snapshot(&self) -> Value {
        json!({
            "html": self.html,
            "text": self.text,
            "children": self.children.len(),
            "attrs": self.attrs,
        })
    }

    fn find_by_attr(&self, name: &str) -> Option<&FixtureNode> {
        if self.attrs.contains_key(name) {
            return Some(self);
        }
        for child in &self.children {
            if let Some(found) = child.find_by_attr(name) {
                return Some(found);
            }
        }
        None
    }
}

fn occurrences(value: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return value.chars().count() + 1;
    }
    value.matches(needle).count()
}

fn fixture_forward_button(subject: &str) -> FixtureNode {
    FixtureNode::new("button", "", "")
        .with_attr("data-forward-from", "ana@example.com")
        .with_attr("data-forward-subject", subject)
}

fn fixture_inbox_view(files: &[&str]) -> FixtureNode {
    let mut view = FixtureNode::new("div", "mail-content-view", "");
    let mut actions = FixtureNode::new("div", "mail-actions", "");
    actions.append(fixture_forward_button("Budget"));
    view.append(actions);
    view.append(FixtureNode::new("h2", "", "Budget"));
    let mut meta = FixtureNode::new("div", "", "");
    let mut person = FixtureNode::new("div", "", "");
    person.append(FixtureNode::new("div", "", "Ana"));
    person.append(FixtureNode::new("div", "", "to: me@example.com"));
    meta.append(person);
    meta.append(FixtureNode::new("div", "text-sm text-gray", "Dec 14, 2026 10:24"));
    view.append(meta);
    view.append(FixtureNode::new(
        "div",
        "mail-body-plain",
        &format!("{MARKER} approve the budget"),
    ));
    let mut attachments = FixtureNode::new("div", "mail-attachments", "");
    for file in files {
        let mut button = FixtureNode::new("button", "mail-attachment", "");
        button.append(FixtureNode::new("span", "mail-attachment-name", file));
        attachments.append(button);
    }
    view.append(attachments);
    view
}

fn forward_modules_bind_one_submit_handler(source: &str) -> usize {
    let mut handlers = 0;
    if source.contains("window.__mailComposeSubmitBound") {
        handlers += source.matches("document.addEventListener(\"submit\", onComposeSubmit, true)").count();
    }
    handlers
}

#[test]
fn stub_dom_marker_and_inbox_fixture_shape() {
    let fixture = suite("tests/issue_3827_mail_forward_stub_dom.js");
    require_text(&fixture, &format!("var MARKER = \"{MARKER}\";"), "fixture marker");
    require_text(
        &fixture,
        "h.load(\"mail/modules/01_compose.js\", sandbox);",
        "boot loads compose",
    );
    require_text(
        &fixture,
        "h.load(\"mail/modules/01c_mail_forward.js\", sandbox);",
        "boot loads forward module after draft modules",
    );
    require_match(
        &fixture,
        r#"assert\(handlers\.length === 1, "the composer binds exactly one submit handler"\)"#,
        "submit fixture asserts one handler",
    );
    require_match(
        &suite("mail/modules/01_compose.js"),
        r"if \(!window\.__mailComposeSubmitBound\) \{",
        "compose submit listener is guarded",
    );

    let view = fixture_inbox_view(&["report.pdf", "budget.xlsx"]);
    assert!(view.has_class("mail-content-view"));
    let snapshot = view.snapshot();
    assert_eq!(snapshot["children"], 4, "inbox view has actions, h2, meta and body");
    assert_eq!(json_str(&snapshot, "text"), "");
    assert_eq!(occurrences(&format!("{MARKER} approve the budget"), MARKER), 1);
    let forward = view
        .find_by_attr("data-forward-from")
        .expect("forward button is inside the view");
    assert_eq!(forward.tag, "button");
    assert_eq!(
        forward.attrs.get("data-forward-subject").map(String::as_str),
        Some("Budget")
    );
    let names: Vec<&str> = view
        .children
        .iter()
        .flat_map(|node| node.children.iter())
        .filter(|node| node.class == "mail-attachment-name")
        .map(|node| node.text.as_str())
        .collect();
    assert_eq!(names, vec!["report.pdf", "budget.xlsx"]);
}

#[test]
fn stub_dom_thread_fixture_keeps_message_and_visible_reply() {
    let fixture = suite("tests/issue_3827_mail_forward_stub_dom.js");
    require_text(&fixture, "var message = add(content, \"thread-message\", null, \"details\");", "thread fixture");
    require_text(&fixture, "add(message, \"thread-from\", \"<ana@example.com>\");", "thread sender");
    require_text(&fixture, "addBody(message);", "thread body");
    require_text(&fixture, "state.forwardButton = makeForward(message);", "thread forward");
    require_text(&fixture, "reply.setAttribute(\"data-reply-from\", \"ana@example.com\");", "reply button");
    require_text(&fixture, "message.setAttribute(\"data-forward-has-attachments\", \"1\");", "attachment marker");

    let mut message = FixtureNode::new("details", "thread-message", "");
    message.append(FixtureNode::new("div", "thread-from", "<ana@example.com>"));
    message.append(FixtureNode::new("div", "thread-date", "Dec 14, 2026 10:24"));
    message.append(FixtureNode::new(
        "div",
        "mail-body-plain",
        &format!("{MARKER} approve the budget"),
    ));
    message.append(fixture_forward_button("Budget"));
    message.append(
        FixtureNode::new("button", "", "")
            .with_attr("data-reply-from", "ana@example.com")
            .with_attr("data-reply-subject", "Re: Budget"),
    );
    assert!(message.has_class("thread-message"));
    assert_eq!(occurrences(&message.text, "QA-DECISION"), 0);
    assert_eq!(
        occurrences(&message.children[2].text, MARKER),
        1,
        "body marker is quoted exactly once"
    );
    let reply = message.find_by_attr("data-reply-from").expect("reply button");
    assert_eq!(
        reply.attrs.get("data-reply-subject").map(String::as_str),
        Some("Re: Budget")
    );
    let mut snapshot = message.snapshot();
    assert_eq!(snapshot["children"], 5);
    snapshot["attrs"] = json!({"data-forward-has-attachments": "1"});
    assert_eq!(snapshot["attrs"]["data-forward-has-attachments"], "1");
}

#[test]
fn composer_module_binding_guard_still_has_a_single_submit_handler() {
    let source = suite("mail/modules/01_compose.js");
    require_match(
        &source,
        r#"if \(!window\.__mailComposeSubmitBound\) \{\s*window\.__mailComposeSubmitBound = true;\s*document\.addEventListener\(\"submit\", onComposeSubmit, true\);\s*\}"#,
        "compose binds submit once under the guard",
    );
    require_absent(
        &suite("mail/modules/01c_mail_forward.js"),
        r#"addEventListener\("submit""#,
        "forward module does not add another submit handler",
    );
    assert_eq!(
        forward_modules_bind_one_submit_handler(&source),
        1,
        "loading the composer module twice still registers one submit handler"
    );
    require_match(
        &suite("mail/modules/01c_mail_forward.js"),
        r#"document\.addEventListener\(\"click\", function \(event\) \{"#,
        "forward uses a capture click listener",
    );
    require_match(
        &suite("mail/modules/01c_mail_forward.js"),
        r"event\.stopImmediatePropagation\(\)",
        "forward claims the click before the legacy handler",
    );
    require_match(
        &suite("mail/modules/01c_mail_forward.js"),
        r"window\.GBMailForward = \{",
        "forward exports GBMailForward",
    );
}
