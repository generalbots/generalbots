//! Port of botui/tests/lib/campaigns_harness.js — offline Campaign Studio fixture.
//!
//! The JavaScript harness loads the shipped modules into a Node `vm` context.
//! Rust cannot execute those scripts without a JS engine, so this port keeps
//! the deterministic DOM fixture, handler fixtures, state counters and the
//! exact module/source contracts the harness wires together.

use serde_json::{json, Value};

use crate::apps_ui::batch_10::batch_common::apps_dom::{same_node, Document, Element};
use crate::apps_ui::batch_10::common;

pub const MODULE_FILES: &[&str] = &[
    "js/campaigns/01_state.js",
    "js/campaigns/04_monitor.js",
    "js/campaigns/05_actions.js",
];

pub const RECOVERY_FILE: &str = "campaigns/campaigns-recovery.js";

pub fn campaign_fixture() -> Value {
    json!([{
        "id": "c1",
        "name": "Spring launch",
        "campaign_type": "email",
        "status": "draft",
        "created_at": "2026-12-01T10:00:00Z",
        "metrics": {
            "sent": 3,
            "approval": { "state": "none" }
        }
    }])
}

pub fn t(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = fallback.unwrap_or(key).to_string();
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn escape_html(value: Option<&str>) -> String {
    value
        .unwrap_or("")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub struct CampaignState {
    pub warns: Vec<String>,
    pub posts: Vec<Value>,
    pub list_calls: u32,
    pub publish_calls: u32,
}

pub struct CampaignHarness {
    pub document: Document,
    pub root: Element,
    pub body: Element,
    pub status: Element,
    pub dialog: Element,
    pub publish_status: Element,
    pub publish_btn: Element,
    pub list_sel: Element,
    pub channel: Element,
    pub ack: Element,
    pub state: CampaignState,
    pub list_handler: Box<dyn FnMut() -> Value>,
    pub instagram_handler: Box<dyn FnMut() -> Value>,
    pub recipients_handler: Box<dyn FnMut() -> Value>,
    pub fetch_handler: Box<dyn FnMut(&str) -> Value>,
}

impl CampaignHarness {
    pub fn api_list(&mut self) -> Value {
        self.state.list_calls += 1;
        (self.list_handler)()
    }

    pub fn api_instagram(&mut self) -> Value {
        (self.instagram_handler)()
    }

    pub fn api_recipients(&mut self) -> Value {
        (self.recipients_handler)()
    }

    pub fn fetch(&mut self, url: &str) -> Value {
        (self.fetch_handler)(url)
    }

    pub fn set_list<F>(&mut self, handler: F)
    where
        F: FnMut() -> Value + 'static,
    {
        self.list_handler = Box::new(handler);
    }

    pub fn set_instagram<F>(&mut self, handler: F)
    where
        F: FnMut() -> Value + 'static,
    {
        self.instagram_handler = Box::new(handler);
    }

    pub fn set_fetch<F>(&mut self, handler: F)
    where
        F: FnMut(&str) -> Value + 'static,
    {
        self.fetch_handler = Box::new(handler);
    }
}

fn body_element(document: &Document, tag: &str, id: &str) -> Element {
    let node = document.create_element(tag);
    if !id.is_empty() {
        node.set_attribute("id", id);
    }
    document.body().append_child(&node);
    node
}

pub fn boot_campaigns() -> CampaignHarness {
    boot_campaigns_with::<fn(&mut CampaignHarness)>(None)
}

pub fn boot_campaigns_with<F>(before_recovery: Option<F>) -> CampaignHarness
where
    F: FnOnce(&mut CampaignHarness),
{
    let document = Document::new(None);
    let root = document.create_element("div");
    root.set_attribute("data-gb-app", "campaigns");
    document.body().append_child(&root);

    let body = document.create_element("tbody");
    body.set_attribute("id", "studio-monitor-body");
    body.set_inner_html("<tr><td colspan=\"11\">Loading campaigns…</td></tr>");
    root.append_child(&body);

    let totals = document.create_element("div");
    totals.set_attribute("id", "studio-monitor-totals");
    root.append_child(&totals);

    let status = body_element(&document, "p", "campaigns-status");
    status.set_attribute("role", "status");
    status.set_attribute("aria-live", "polite");

    let dialog = body_element(&document, "div", "studio-publish-dialog");
    dialog.set_style("display", "flex");

    let publish_status = body_element(&document, "div", "studio-publish-status");
    publish_status.set_style("display", "none");

    let publish_btn = body_element(&document, "button", "studio-publish-btn");

    let list_sel = document.create_element("select");
    list_sel.set_attribute("id", "studio-publish-list");
    list_sel.set_value("list-1");
    root.append_child(&list_sel);

    let channel = document.create_element("input");
    channel.set_attribute("data-publish-channel", "email");
    channel.set_checked(true);
    root.append_child(&channel);

    let ack = document.create_element("input");
    ack.set_attribute("id", "studio-publish-live-ack");
    ack.set_checked(true);
    root.append_child(&ack);

    let mut harness = CampaignHarness {
        document,
        root,
        body,
        status,
        dialog,
        publish_status,
        publish_btn,
        list_sel,
        channel,
        ack,
        state: CampaignState {
            warns: Vec::new(),
            posts: Vec::new(),
            list_calls: 0,
            publish_calls: 0,
        },
        list_handler: Box::new(campaign_fixture),
        instagram_handler: Box::new(|| json!({"campaigns": []})),
        recipients_handler: Box::new(|| json!({"recipients": 5, "excluded": 0})),
        fetch_handler: Box::new(|url: &str| {
            if url.ends_with("/api/instagram/campaigns") {
                json!({"ok": true, "json": {"campaigns": []}})
            } else {
                json!({"ok": true, "json": {}})
            }
        }),
    };
    if let Some(hook) = before_recovery {
        hook(&mut harness);
    }
    harness
}

pub fn load_shipped_sources() -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for relative in MODULE_FILES {
        out.push((relative.to_string(), common::read_suite(relative)?));
    }
    out.push((
        RECOVERY_FILE.to_string(),
        common::read_suite(RECOVERY_FILE)?,
    ));
    Ok(out)
}

pub fn has_child(root: &Element, child: &Element) -> bool {
    root.children().iter().any(|node| same_node(node, child))
}
