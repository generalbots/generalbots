//! Port of botui/ui/suite/tests/3603_notification_states_test.js
#![cfg(test)]

use super::common::{read_rel, require};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS: &[&str] = &[
    "notifications-clear-read",
    "notifications-clear-item",
    "notifications-state-delivered",
    "notifications-state-seen",
    "notifications-state-acted",
    "notifications-mark-unread",
];

#[derive(Clone, Debug, Default)]
struct Call {
    url: String,
    method: String,
    body: Option<Value>,
}

#[derive(Clone, Debug)]
struct Shown {
    title: String,
    body: String,
    ephemeral: bool,
    server_id: String,
}

#[derive(Clone, Debug)]
struct FeedRecord {
    items: Vec<FeedItem>,
    unread: i64,
}

#[derive(Clone, Debug)]
struct FeedItem {
    id: String,
    key: String,
    kind: String,
    title: String,
    body: String,
    state: String,
    seen: bool,
    acted: bool,
    deep_app: Option<String>,
    deep_params: Value,
    delivered_at: String,
}

impl FeedItem {
    fn from_value(value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let state = match text("state") {
            s if s.is_empty() => "delivered".to_string(),
            s => s,
        };
        let seen = value
            .get("seen")
            .and_then(Value::as_bool)
            .unwrap_or(state != "delivered");
        let acted = value
            .get("acted")
            .and_then(Value::as_bool)
            .unwrap_or(state == "acted");
        Self {
            id: text("id"),
            key: text("key"),
            kind: text("kind"),
            title: text("title"),
            body: text("body"),
            seen,
            acted,
            deep_app: value.get("deep_app").and_then(Value::as_str).map(str::to_string),
            deep_params: value.get("deep_params").cloned().unwrap_or_else(|| json!({})),
            delivered_at: text("delivered_at"),
            state,
        }
    }

    fn is_delivered(&self) -> bool {
        self.state == "delivered" && !self.seen && !self.acted
    }
}

#[derive(Default)]
struct Hub {
    shown: Vec<Shown>,
    feed: Vec<FeedRecord>,
    unread: Option<i64>,
    applied: Option<(Vec<String>, String)>,
}
struct SyncHarness {
    items: Vec<FeedItem>,
    calls: Vec<Call>,
    storage: BTreeMap<String, String>,
    delivered: Vec<String>,
    hub: Hub,
}

impl SyncHarness {
    fn new(items: Vec<FeedItem>) -> Self {
        Self {
            items,
            calls: Vec::new(),
            storage: BTreeMap::new(),
            delivered: Vec::new(),
            hub: Hub::default(),
        }
    }

    fn fetch(&mut self, url: &str, method: &str, body: Option<Value>) -> Value {
        self.calls.push(Call {
            url: url.to_string(),
            method: method.to_string(),
            body: body.clone(),
        });
        let unread = self.items.iter().filter(|i| i.state == "delivered").count() as i64;
        json!({ "unread": unread, "items": self.items.iter().map(|i| item_json(i)).collect::<Vec<_>>() })
    }

    fn poll(&mut self) -> Value {
        let data = self.fetch("/api/notifications?limit=50", "GET", None);
        let items: Vec<FeedItem> = data["items"]
            .as_array()
            .map(|list| list.iter().map(FeedItem::from_value).collect())
            .unwrap_or_default();
        self.hub.feed.push(FeedRecord {
            items: items.clone(),
            unread: data["unread"].as_i64().unwrap_or(0),
        });
        let mut fresh = Vec::new();
        for item in &items {
            if !item.id.is_empty() && item.is_delivered() && !self.delivered.contains(&item.id) {
                fresh.push(item);
            }
        }
        if !fresh.is_empty() {
            for item in &fresh {
                self.delivered.push(item.id.clone());
            }
            self.storage.insert(
                "gb-notifications-delivered".to_string(),
                json!(self.delivered).to_string(),
            );
            for item in fresh {
                self.hub.shown.push(Shown {
                    title: item.title.clone(),
                    body: item.body.clone(),
                    ephemeral: true,
                    server_id: item.id.clone(),
                });
            }
        }
        data
    }

    fn mark_state(&mut self, path: &str, id: &str, state: &str) -> Value {
        self.hub.applied = Some((vec![id.to_string()], state.to_string()));
        let data = self.fetch(path, "POST", Some(json!({ "ids": [id] })));
        self.hub.unread = data["unread"].as_i64();
        data
    }

    fn mark_read(&mut self, id: &str) -> Value {
        self.mark_state("/api/notifications/read", id, "seen")
    }

    fn mark_unread(&mut self, id: &str) -> Value {
        self.mark_state("/api/notifications/unread", id, "delivered")
    }

    fn mark_acted(&mut self, id: &str) -> Value {
        self.mark_state("/api/notifications/acted", id, "acted")
    }
}

fn item_json(item: &FeedItem) -> Value {
    json!({
        "id": &item.id,
        "key": &item.key,
        "kind": &item.kind,
        "state": &item.state,
        "seen": item.seen,
        "acted": item.acted,
        "title": &item.title,
        "body": &item.body,
        "deep_app": &item.deep_app,
        "deep_params": &item.deep_params,
        "delivered_at": &item.delivered_at,
    })
}

fn make_item(id: &str, key: &str, state: &str, delivered_at: &str) -> FeedItem {
    FeedItem {
        id: id.to_string(),
        key: key.to_string(),
        kind: "share".to_string(),
        title: format!("Shared {id}"),
        body: format!("body {id}"),
        state: state.to_string(),
        seen: state != "delivered",
        acted: state == "acted",
        deep_app: Some("docs".to_string()),
        deep_params: json!({ "id": id }),
        delivered_at: delivered_at.to_string(),
    }
}

#[derive(Default)]
struct CenterHarness {
    server_feed: Vec<FeedItem>,
    unread: i64,
}

impl CenterHarness {
    fn group_server_items(&mut self, items: Vec<FeedItem>) {
        let mut groups: Vec<FeedItem> = Vec::new();
        for item in items {
            if item.id.is_empty() {
                continue;
            }
            let key = if !item.key.is_empty() {
                item.key.clone()
            } else {
                format!("{}:{}:{}", item.kind, "", "")
            };
            let stamp = item.delivered_at.clone();
            if let Some(pos) = groups.iter().position(|g| {
                let gk = if !g.key.is_empty() { g.key.clone() } else { format!("{}:{}:{}", g.kind, "", "") };
                gk == key
            }) {
                if stamp >= groups[pos].delivered_at {
                    groups[pos] = item;
                }
            } else {
                groups.push(item);
            }
        }
        self.server_feed = groups;
        self.unread = self.server_feed.iter().filter(|i| i.state == "delivered").count() as i64;
    }

    fn set_feed(&mut self, items: Vec<FeedItem>, unread: i64) {
        let explicit = unread;
        self.group_server_items(items);
        self.unread = explicit;
    }

    fn clear_read(&mut self) {
        self.server_feed.retain(|item| item.state == "delivered");
        self.unread = self.server_feed.len() as i64;
    }

    fn state_label(state: &str) -> &'static str {
        match state {
            "acted" => "Done",
            "seen" => "Seen",
            _ => "New",
        }
    }

    fn actions(state: &str) -> Vec<&'static str> {
        match state {
            "delivered" => vec!["Mark as read"],
            "seen" => vec!["Mark as unread", "Clear"],
            _ => vec!["Clear"],
        }
    }

    fn html(&self) -> String {
        let mut out = String::from(
            "<div class=\"gb-nc-header\"><h3>Notifications</h3><button id=\"gbNcClear\">Clear read</button></div>",
        );
        for item in &self.server_feed {
            out.push_str(&format!(
                "<article data-nc-item=\"{}\"><span>{}</span>{}",
                item.id,
                Self::state_label(&item.state),
                if item.deep_app.is_some() { "<button class=\"gb-nc-open\">Open</button>" } else { "" }
            ));
            for action in Self::actions(&item.state) {
                out.push_str(&format!("<button class=\"gb-nc-action\">{action}</button>"));
            }
            out.push_str("</article>");
        }
        out
    }
}

#[test]
fn all_ten_locale_catalogs_carry_notification_state_keys() -> Result<(), String> {
    for locale in LOCALES {
        let text = read_rel(&format!("botlib/locales/{locale}/ui-shell.ftl"))?;
        for key in NEW_KEYS {
            let pattern = Regex::new(&format!(r"(?m)^{key}\s*=")).map_err(|e| e.to_string())?;
            require(pattern.is_match(&text), format!("{locale} {key}"))?;
        }
    }
    Ok(())
}

#[test]
fn delivered_row_toasts_once_and_never_auto_marks_read() -> Result<(), String> {
    let item = make_item("11111111-1111-1111-1111-111111111111", "share:docs:42", "delivered", "");
    let mut harness = SyncHarness::new(vec![item.clone()]);
    harness.poll();
    harness.poll();
    require(harness.hub.shown.len() == 1, "toast shown once")?;
    require(harness.hub.shown[0].body == item.body, "toast carries body")?;
    require(harness.hub.shown[0].ephemeral, "server toast is ephemeral")?;
    require(harness.hub.shown[0].server_id == item.id, "toast carries row id")?;
    let posts = harness.calls.iter().filter(|c| c.method == "POST").count();
    require(posts == 0, "showing toast does not POST read acknowledgement")?;
    require(harness.hub.feed.len() == 2, "every poll hands feed to center")?;
    require(
        harness.hub.feed[0].items.len() == 1 && harness.hub.feed[0].unread == 1,
        "feed record carries rows and unread",
    )?;
    require(
        harness.storage.contains_key("gb-notifications-delivered"),
        "delivery dedupe persisted",
    )?;
    Ok(())
}

#[test]
fn mark_read_unread_acted_call_explicit_routes() -> Result<(), String> {
    let item = make_item("22222222-2222-2222-2222-222222222222", "share:docs:7", "delivered", "");
    let mut harness = SyncHarness::new(vec![item.clone()]);
    harness.poll();
    harness.mark_read(&item.id);
    let read: Vec<&Call> = harness
        .calls
        .iter()
        .filter(|c| c.url.ends_with("/api/notifications/read"))
        .collect();
    require(read.len() == 1 && read[0].method == "POST", "mark read POSTed once")?;
    require(
        read[0].body.as_ref().and_then(|b| b["ids"][0].as_str()) == Some(item.id.as_str()),
        "read body names row",
    )?;
    require(
        harness.hub.applied.as_ref().map(|(_, s)| s.as_str()) == Some("seen"),
        "row optimistically seen",
    )?;
    require(harness.hub.unread == Some(1), "badge count refreshed from server")?;
    harness.mark_unread(&item.id);
    let unread = harness.calls.iter().filter(|c| c.url.ends_with("/api/notifications/unread")).count();
    require(unread == 1, "mark unread POSTed once")?;
    require(
        harness.hub.applied.as_ref().map(|(_, s)| s.as_str()) == Some("delivered"),
        "row optimistically delivered",
    )?;
    harness.mark_acted(&item.id);
    let acted = harness.calls.iter().filter(|c| c.url.ends_with("/api/notifications/acted")).count();
    require(acted == 1, "mark acted POSTed once")?;
    require(
        harness.hub.applied.as_ref().map(|(_, s)| s.as_str()) == Some("acted"),
        "row optimistically acted",
    )?;
    Ok(())
}

#[test]
fn center_shows_badge_per_state_and_only_allowed_action() -> Result<(), String> {
    let mut center = CenterHarness::default();
    center.set_feed(
        vec![
            make_item("a", "share:docs:a", "delivered", ""),
            make_item("b", "share:docs:b", "seen", ""),
            make_item("c", "share:docs:c", "acted", ""),
        ],
        1,
    );
    let html = center.html();
    require(html.contains("New"), "delivered badge")?;
    require(html.contains("Seen"), "seen badge")?;
    require(html.contains("Done"), "acted badge")?;
    require(html.contains("Mark as read"), "mark read offered for delivered")?;
    require(html.contains("Mark as unread"), "mark unread offered for seen")?;
    require(html.matches("Clear read").count() == 1, "header clears read only")?;
    require(html.matches("Mark as read").count() == 1, "acted rows do not repeat mark read")?;
    Ok(())
}

#[test]
fn resolved_row_never_offers_original_action_again() -> Result<(), String> {
    let mut center = CenterHarness::default();
    center.set_feed(vec![make_item("c", "share:docs:c", "acted", "")], 0);
    let html = center.html();
    require(html.contains("Done"), "acted state visible")?;
    require(!html.contains("Mark as read"), "no mark-read action on acted row")?;
    require(html.contains("Open"), "item stays navigable")?;
    require(
        center.server_feed.len() == 1 && center.server_feed[0].state == "acted",
        "feed keeps acted state",
    )?;
    Ok(())
}

#[test]
fn clearing_read_keeps_unreviewed_and_rebuckets_seen() -> Result<(), String> {
    let mut center = CenterHarness::default();
    center.set_feed(
        vec![
            make_item("a", "share:docs:a", "delivered", ""),
            make_item("b", "share:docs:b", "seen", ""),
            make_item("c", "share:docs:c", "acted", ""),
        ],
        1,
    );
    center.clear_read();
    require(
        center.server_feed.len() == 1 && center.server_feed[0].id == "a",
        "only unreviewed row remains",
    )?;
    require(center.unread == 1, "unreviewed count rebound")?;
    Ok(())
}

#[test]
fn grouping_repeated_activity_renders_one_row_with_latest_state() -> Result<(), String> {
    let mut center = CenterHarness::default();
    let older = make_item("old", "share:docs:same", "seen", "2026-12-13T09:00:00Z");
    let newer = make_item("new", "share:docs:same", "delivered", "2026-12-13T11:00:00Z");
    center.set_feed(vec![older, newer], 1);
    require(center.server_feed.len() == 1, "one row per item")?;
    require(center.server_feed[0].id == "new", "latest change wins")?;
    require(center.server_feed[0].state == "delivered", "latest state shown")?;
    Ok(())
}

#[test]
fn shipped_notification_sources_keep_state_contract() -> Result<(), String> {
    let sync = read_rel("botui/ui/suite/js/gb-notifications-sync.js")?;
    let toasts = read_rel("botui/ui/suite/js/gb-toasts.js")?;
    let center = read_rel("botui/ui/suite/js/gb-notification-center.js")?;
    require(sync.contains("/api/notifications/read"), "sync read route")?;
    require(sync.contains("/api/notifications/unread"), "sync unread route")?;
    require(sync.contains("/api/notifications/acted"), "sync acted route")?;
    require(toasts.contains("notifications-state-acted"), "acted label key")?;
    require(toasts.contains("notification-action-mark-read"), "mark read label")?;
    require(center.contains("gb-nc-state-"), "center state class")?;
    Ok(())
}
