use super::support::{require_text, suite};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
struct AudiencePolicy {
    level: String,
    presence: String,
    cursor: bool,
    selection: bool,
    typing: String,
    follow: bool,
    activity: String,
    comments: String,
    mentions: bool,
    colors: bool,
    identities: bool,
    normal: bool,
}

#[derive(Clone, Copy)]
struct LevelPolicy {
    presence: &'static str,
    cursor: bool,
    selection: bool,
    typing: &'static str,
    follow: bool,
    activity: &'static str,
    comments: &'static str,
    mentions: bool,
    colors: bool,
}

fn level_policy(level: &str) -> (String, LevelPolicy) {
    let normalized = level.trim().to_lowercase();
    let known = matches!(
        normalized.as_str(),
        "unclassified" | "public" | "internal" | "confidential" | "restricted"
    );
    let level = if known {
        normalized
    } else {
        "unclassified".to_string()
    };
    let base = match level.as_str() {
        "confidential" => LevelPolicy {
            presence: "coarse",
            cursor: false,
            selection: false,
            typing: "aggregate",
            follow: false,
            activity: "aggregate",
            comments: "minimal",
            mentions: false,
            colors: false,
        },
        "restricted" => LevelPolicy {
            presence: "count",
            cursor: false,
            selection: false,
            typing: "none",
            follow: false,
            activity: "none",
            comments: "minimal",
            mentions: false,
            colors: false,
        },
        _ => LevelPolicy {
            presence: "full",
            cursor: true,
            selection: true,
            typing: "full",
            follow: true,
            activity: "full",
            comments: "full",
            mentions: true,
            colors: true,
        },
    };
    (level, base)
}

fn role_policy(role: &str) -> (String, LevelPolicy) {
    let normalized = role.trim().to_lowercase();
    let known = matches!(
        normalized.as_str(),
        "owner"
            | "editor"
            | "member"
            | "commenter"
            | "viewer"
            | "guest"
            | "anonymous"
    );
    let role = if known {
        normalized
    } else {
        "member".to_string()
    };
    let cap = match role.as_str() {
        "commenter" => LevelPolicy {
            presence: "full",
            cursor: false,
            selection: false,
            typing: "aggregate",
            follow: false,
            activity: "aggregate",
            comments: "full",
            mentions: true,
            colors: true,
        },
        "viewer" => LevelPolicy {
            presence: "coarse",
            cursor: false,
            selection: false,
            typing: "none",
            follow: false,
            activity: "aggregate",
            comments: "minimal",
            mentions: false,
            colors: false,
        },
        "guest" | "anonymous" => LevelPolicy {
            presence: "count",
            cursor: false,
            selection: false,
            typing: "none",
            follow: false,
            activity: "none",
            comments: "minimal",
            mentions: false,
            colors: false,
        },
        _ => LevelPolicy {
            presence: "full",
            cursor: true,
            selection: true,
            typing: "full",
            follow: true,
            activity: "full",
            comments: "full",
            mentions: true,
            colors: true,
        },
    };
    (role, cap)
}

fn presence_rank(value: &str) -> i32 {
    match value {
        "none" => 0,
        "count" => 1,
        "coarse" => 2,
        _ => 3,
    }
}

fn activity_rank(value: &str) -> i32 {
    match value {
        "none" => 0,
        "aggregate" => 1,
        _ => 2,
    }
}

fn comments_rank(value: &str) -> i32 {
    match value {
        "none" => 0,
        "minimal" => 1,
        _ => 2,
    }
}

fn typing_rank(value: &str) -> i32 {
    match value {
        "none" => 0,
        "aggregate" => 1,
        _ => 2,
    }
}

fn strictest<'a>(a: &'a str, b: &'a str, rank: fn(&str) -> i32) -> String {
    if rank(a) <= rank(b) {
        a.to_string()
    } else {
        b.to_string()
    }
}

fn policy(classification: Option<&str>, role: Option<&str>) -> AudiencePolicy {
    let (level, base) = level_policy(classification.unwrap_or(""));
    let (_role_name, cap) = role_policy(role.unwrap_or(""));
    let presence = strictest(base.presence, cap.presence, presence_rank);
    AudiencePolicy {
        identities: base.presence == "full",
        normal: level == "unclassified" || level == "public" || level == "internal",
        presence,
        cursor: base.cursor && cap.cursor,
        selection: base.selection && cap.selection,
        typing: strictest(base.typing, cap.typing, typing_rank),
        follow: base.follow && cap.follow,
        activity: strictest(base.activity, cap.activity, activity_rank),
        comments: strictest(base.comments, cap.comments, comments_rank),
        mentions: base.mentions && cap.mentions,
        colors: base.colors && cap.colors,
        level,
    }
}

fn coarse_date(value: Option<&Value>) -> Value {
    let text = value.and_then(|v| v.as_str()).unwrap_or("");
    if text.is_empty() {
        return json!("");
    }
    if text.len() >= 10 && text.as_bytes()[4] == b'-' && text.as_bytes()[7] == b'-' {
        json!(&text[..10])
    } else {
        json!("")
    }
}

fn visible_users(pol: &AudiencePolicy, users: &[Value], self_id: Option<&str>) -> Vec<Value> {
    if pol.presence == "count" || pol.presence == "none" {
        return Vec::new();
    }
    let filtered: Vec<&Value> = users
        .iter()
        .filter(|user| {
            user.is_object()
                && match self_id {
                    Some(id) => user.get("user_id").and_then(|v| v.as_str()) != Some(id),
                    None => true,
                }
        })
        .collect();
    if pol.presence == "full" && pol.identities {
        return filtered.into_iter().cloned().collect();
    }
    filtered
        .into_iter()
        .enumerate()
        .map(|(index, user)| {
            let color = if pol.colors {
                user.get("user_color")
                    .and_then(|v| v.as_str())
                    .unwrap_or("#64748b")
                    .to_string()
            } else {
                "#64748b".to_string()
            };
            let mut safe = Map::new();
            safe.insert("user_id".to_string(), json!(format!("participant-{}", index + 1)));
            safe.insert("user_name".to_string(), json!("Participant"));
            safe.insert("user_color".to_string(), json!(color));
            if let Some(status) = user.get("status") {
                if !status.is_null() {
                    safe.insert("status".to_string(), status.clone());
                }
            }
            Value::Object(safe)
        })
        .collect()
}

fn count(pol: &AudiencePolicy, users: &[Value]) -> usize {
    if pol.presence == "none" {
        0
    } else {
        users.len()
    }
}

fn activity_view(pol: &AudiencePolicy, item: &Value) -> Option<Value> {
    if item.is_null() || pol.activity == "none" {
        return None;
    }
    if pol.activity == "full" {
        return Some(item.clone());
    }
    let mut out = Map::new();
    out.insert("id".to_string(), item.get("id").cloned().unwrap_or(Value::Null));
    out.insert(
        "action".to_string(),
        item.get("action").cloned().unwrap_or(Value::Null),
    );
    out.insert(
        "created_at".to_string(),
        coarse_date(item.get("created_at")),
    );
    out.insert("actor_id".to_string(), json!(""));
    out.insert("actor_name".to_string(), json!("someone"));
    out.insert("payload".to_string(), Value::Null);
    out.insert("ip".to_string(), Value::Null);
    Some(Value::Object(out))
}

fn comment_view(pol: &AudiencePolicy, comment: &Value) -> Option<Value> {
    if comment.is_null() || pol.comments == "none" {
        return None;
    }
    if pol.comments == "full" {
        return Some(comment.clone());
    }
    let mut out = match comment.as_object() {
        Some(object) => object.clone(),
        None => return None,
    };
    out.insert("author_id".to_string(), json!(""));
    out.insert("author_name".to_string(), json!("someone"));
    out.insert("mentions".to_string(), json!([]));
    out.insert("resolved_by".to_string(), Value::Null);
    out.insert("reactions".to_string(), json!([]));
    out.insert("resource_id".to_string(), json!(""));
    out.insert(
        "created_at".to_string(),
        coarse_date(comment.get("created_at")),
    );
    out.insert(
        "updated_at".to_string(),
        coarse_date(comment.get("updated_at")),
    );
    out.insert("metadataHidden".to_string(), json!(true));
    let replies = comment
        .get("replies")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    let mapped: Vec<Value> = replies
        .iter()
        .filter_map(|reply| comment_view(pol, reply))
        .collect();
    out.insert("replies".to_string(), Value::Array(mapped));
    Some(Value::Object(out))
}

struct Collab {
    classification: Option<String>,
    role: Option<String>,
    known_users: BTreeMap<String, Value>,
    audience_ids: BTreeSet<String>,
    sent: Vec<Value>,
    presence_calls: Vec<Vec<Value>>,
    cursor_calls: usize,
    selection_calls: usize,
    typing_calls: usize,
    edit_calls: usize,
    message_calls: usize,
}

impl Collab {
    fn new(classification: Option<&str>, role: Option<&str>) -> Self {
        Self {
            classification: classification.map(|v| v.to_string()),
            role: role.map(|v| v.to_string()),
            known_users: BTreeMap::new(),
            audience_ids: BTreeSet::new(),
            sent: Vec::new(),
            presence_calls: Vec::new(),
            cursor_calls: 0,
            selection_calls: 0,
            typing_calls: 0,
            edit_calls: 0,
            message_calls: 0,
        }
    }

    fn audience(&self) -> AudiencePolicy {
        policy(self.classification.as_deref(), self.role.as_deref())
    }

    fn set_audience(&mut self, classification: Option<&str>, role: Option<&str>) {
        if let Some(value) = classification {
            self.classification = Some(value.to_string());
        }
        if let Some(value) = role {
            self.role = Some(value.to_string());
        }
        self.audience_ids.clear();
        self.known_users.clear();
        self.presence_calls.push(Vec::new());
    }

    fn dispatch(&mut self, msg: &Value) {
        let msg_type = msg.get("msg_type").and_then(|v| v.as_str()).unwrap_or("");
        let pol = self.audience();
        if matches!(msg_type, "join" | "leave" | "presence" | "pong") {
            if let Some(user_id) = msg.get("user_id").and_then(|v| v.as_str()) {
                if !user_id.is_empty() {
                    if msg_type == "leave" {
                        self.audience_ids.remove(user_id);
                    } else {
                        self.audience_ids.insert(user_id.to_string());
                    }
                    if msg_type != "leave" {
                        self.known_users.insert(user_id.to_string(), msg.clone());
                    } else {
                        self.known_users.remove(user_id);
                    }
                }
            }
            if pol.presence == "count" || pol.presence == "none" {
                self.known_users.clear();
            }
            let users: Vec<Value> = self.known_users.values().cloned().collect();
            let visible = visible_users(&pol, &users, None);
            self.presence_calls.push(visible);
            return;
        }
        if matches!(msg_type, "cursor" | "cell_select") && !pol.cursor {
            return;
        }
        if msg_type == "selection" && !pol.selection {
            return;
        }
        if matches!(msg_type, "typing_start" | "typing_stop") && pol.typing == "none" {
            return;
        }
        if msg_type == "mention" && !pol.mentions {
            return;
        }
        if matches!(msg_type, "typing_start" | "typing_stop") {
            self.typing_calls += 1;
        } else if msg_type == "selection" {
            self.selection_calls += 1;
        } else if matches!(
            msg_type,
            "edit" | "cell_update" | "slide_update" | "plan_update"
        ) {
            self.edit_calls += 1;
        } else {
            self.message_calls += 1;
            if msg_type == "cursor" {
                self.cursor_calls += 1;
            }
        }
    }

    fn allows(&self, kind: &str) -> bool {
        let pol = self.audience();
        match kind {
            "cursor" => pol.cursor,
            "selection" => pol.selection,
            "typing" => pol.typing != "none",
            "mention" => pol.mentions,
            _ => true,
        }
    }

    fn send(&mut self, msg_type: &str, payload: Value) -> bool {
        if msg_type == "cursor" || msg_type == "cell_select" {
            if !self.allows("cursor") {
                return false;
            }
        } else if msg_type == "selection" {
            if !self.allows("selection") {
                return false;
            }
        } else if msg_type == "typing_start" || msg_type == "typing_stop" {
            if !self.allows("typing") {
                return false;
            }
        } else if msg_type == "mention" && !self.allows("mention") {
            return false;
        }
        let mut message = Map::new();
        message.insert("msg_type".to_string(), json!(msg_type));
        message.insert("user_id".to_string(), json!("self"));
        message.insert("doc_id".to_string(), json!("doc-3719"));
        if let Value::Object(fields) = payload {
            for (key, value) in fields {
                message.insert(key, value);
            }
        }
        self.sent.push(Value::Object(message));
        true
    }

    fn position_payload(position: i64, col: Option<i64>) -> Value {
        match col {
            Some(col) => json!({ "row": position, "col": col }),
            None => json!({ "position": position }),
        }
    }

    fn send_cursor(&mut self, position: i64, col: i64) -> bool {
        if !self.allows("cursor") {
            return false;
        }
        self.send("cursor", Self::position_payload(position, Some(col)))
    }

    fn send_selection(&mut self, start: i64, end: i64) -> bool {
        if !self.allows("selection") {
            return false;
        }
        let content = json!({ "start": start, "end": end }).to_string();
        self.send(
            "selection",
            json!({ "position": start, "content": content }),
        )
    }

    fn send_typing_start(&mut self, position: i64, col: i64) -> bool {
        if !self.allows("typing") {
            return false;
        }
        self.send("typing_start", Self::position_payload(position, Some(col)))
    }

    fn send_mention(&mut self, to_user: &str, message: &str, position: i64) -> bool {
        if !self.allows("mention") {
            return false;
        }
        let content = json!({ "to_user_id": to_user, "message": message }).to_string();
        self.send(
            "mention",
            json!({ "position": position, "content": content }),
        )
    }

    fn known_users(&self) -> Vec<Value> {
        let pol = self.audience();
        let users: Vec<Value> = self.known_users.values().cloned().collect();
        visible_users(&pol, &users, None)
    }

    fn audience_count(&self) -> usize {
        self.audience_ids.len()
    }

    fn sent_types(&self) -> Vec<String> {
        self.sent
            .iter()
            .filter_map(|msg| msg.get("msg_type").and_then(|v| v.as_str()))
            .map(|value| value.to_string())
            .collect()
    }
}

fn peer_message() -> Value {
    json!({
        "msg_type": "join",
        "user_id": "peer-1",
        "user_name": "Peer One",
        "user_color": "#ff0000",
        "current_cell": "B2",
        "position": 42
    })
}

#[test]
fn collab_unclassified_keeps_full_audience_and_traffic() {
    let mut collab = Collab::new(None, None);
    let pol = collab.audience();
    assert_eq!(pol.level, "unclassified");
    assert_eq!(pol.presence, "full");
    assert!(pol.cursor);
    assert!(pol.selection);
    assert_eq!(pol.activity, "full");
    assert_eq!(pol.comments, "full");
    assert!(pol.normal);

    collab.dispatch(&peer_message());
    let users = collab.known_users();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["user_name"], json!("Peer One"));
    assert_eq!(users[0]["current_cell"], json!("B2"));
    collab.dispatch(&json!({ "msg_type": "cursor", "user_id": "peer-1", "row": 1, "col": 2 }));
    collab.dispatch(&json!({ "msg_type": "selection", "user_id": "peer-1", "content": "{\"start\":1,\"end\":2}" }));
    collab.dispatch(&json!({ "msg_type": "typing_start", "user_id": "peer-1", "row": 1, "col": 2 }));
    assert_eq!(collab.cursor_calls, 1);
    assert_eq!(collab.selection_calls, 1);
    assert_eq!(collab.typing_calls, 1);

    assert!(collab.send_cursor(3, 4));
    assert!(collab.send_selection(5, 9));
    assert!(collab.send_typing_start(3, 4));
    assert!(collab.send_mention("peer-1", "hi", 3));
    let types = collab.sent_types();
    for expected in ["cursor", "selection", "typing_start", "mention"] {
        assert!(types.iter().any(|item| item.as_str() == expected));
    }
    let cursor = collab
        .sent
        .iter()
        .find(|msg| msg["msg_type"] == json!("cursor"))
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(cursor["row"], json!(3));
    assert_eq!(cursor["col"], json!(4));
}

#[test]
fn collab_confidential_and_restricted_narrow_audience() {
    let mut collab = Collab::new(Some("restricted"), None);
    let pol = collab.audience();
    assert_eq!(pol.presence, "count");
    assert!(!pol.cursor);
    assert!(!pol.selection);
    assert_eq!(pol.typing, "none");
    assert!(!pol.follow);
    assert_eq!(pol.activity, "none");
    collab.dispatch(&peer_message());
    assert_eq!(collab.known_users().len(), 0);
    assert_eq!(collab.audience_count(), 1);
    assert_eq!(
        collab.presence_calls.last().map(|list| list.len()),
        Some(0)
    );

    collab.dispatch(&json!({ "msg_type": "cursor", "user_id": "peer-1", "row": 1, "col": 2 }));
    collab.dispatch(&json!({ "msg_type": "selection", "user_id": "peer-1", "content": "{\"start\":1,\"end\":2}" }));
    collab.dispatch(&json!({ "msg_type": "typing_start", "user_id": "peer-1", "row": 1, "col": 2 }));
    assert_eq!(collab.cursor_calls, 0);
    assert_eq!(collab.selection_calls, 0);
    assert_eq!(collab.typing_calls, 0);
    assert!(!collab.send_cursor(1, 2));
    assert!(!collab.send_selection(1, 2));
    assert!(!collab.send_typing_start(1, 2));
    assert!(!collab.send("cursor", json!({ "row": 1, "col": 2 })));
    assert!(!collab.send_mention("peer-1", "hi", 1));
    assert_eq!(collab.sent.len(), 0);

    let mut confidential = Collab::new(Some("confidential"), None);
    let pol = confidential.audience();
    assert_eq!(pol.presence, "coarse");
    assert!(!pol.cursor);
    assert_eq!(pol.activity, "aggregate");
    confidential.dispatch(&peer_message());
    let users = confidential.known_users();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["user_name"], json!("Participant"));
    assert!(users[0].get("current_cell").is_none());
    let activity_item = json!({
        "id": "a1", "actor_id": "peer-1", "actor_name": "Peer One", "action": "edit",
        "payload": { "cell": "B2", "value": "secret" }, "ip": "10.0.0.1",
        "created_at": "2026-12-15T10:11:12Z"
    });
    let activity = activity_view(&pol, &activity_item).unwrap_or(Value::Null);
    assert_eq!(activity["actor_name"], json!("someone"));
    assert_eq!(activity["payload"], Value::Null);
    assert_eq!(activity["ip"], Value::Null);
    assert_eq!(activity["created_at"], json!("2026-12-15"));

    let restricted = Collab::new(Some("restricted"), None);
    let rpol = restricted.audience();
    let comment = json!({
        "id": "c1", "author_id": "peer-1", "author_name": "Peer One", "body": "Please review",
        "mentions": ["@peer-1"], "resolved_by": "peer-2", "resource_id": "doc-1:cell:B2",
        "reactions": [{ "emoji": "👍", "user_id": "peer-2" }],
        "created_at": "2026-12-15T10:11:12Z", "updated_at": "2026-12-15T11:12:13Z",
        "replies": [{ "id": "c2", "author_id": "peer-2", "author_name": "Peer Two", "body": "ok", "mentions": [], "reactions": [] }]
    });
    let view = comment_view(&rpol, &comment).unwrap_or(Value::Null);
    assert_eq!(view["body"], json!("Please review"));
    assert_eq!(view["author_id"], json!(""));
    assert_eq!(view["author_name"], json!("someone"));
    assert_eq!(view["mentions"], json!([]));
    assert_eq!(view["resolved_by"], Value::Null);
    assert_eq!(view["resource_id"], json!(""));
    assert_eq!(view["reactions"], json!([]));
    assert_eq!(view["metadataHidden"], json!(true));
    assert_eq!(view["created_at"], json!("2026-12-15"));
    assert_eq!(view["replies"][0]["author_name"], json!("someone"));

    let users = vec![
        json!({ "user_id": "peer-1", "user_name": "Peer One", "current_cell": "B2" }),
        json!({ "user_id": "peer-2", "user_name": "Peer Two", "current_cell": "C3" }),
    ];
    assert_eq!(visible_users(&rpol, &users, None).len(), 0);
    assert_eq!(count(&rpol, &users), 2);
    assert!(activity_view(&rpol, &json!({ "id": "a1", "action": "edit" })).is_none());
}

#[test]
fn collab_roles_change_and_comment_consumers() {
    let viewer = policy(Some("internal"), Some("viewer"));
    assert_eq!(viewer.presence, "coarse");
    assert!(!viewer.cursor);
    assert!(!viewer.follow);
    assert_eq!(viewer.activity, "aggregate");
    let guest = policy(Some("internal"), Some("guest"));
    assert_eq!(guest.presence, "count");
    assert_eq!(guest.activity, "none");
    assert_eq!(guest.comments, "minimal");

    let mut collab = Collab::new(Some("restricted"), None);
    collab.dispatch(&peer_message());
    assert_eq!(collab.known_users().len(), 0);
    collab.set_audience(Some("internal"), None);
    collab.dispatch(&peer_message());
    assert_eq!(collab.known_users().len(), 1);
    assert_eq!(collab.known_users()[0]["user_name"], json!("Peer One"));
    collab.set_audience(Some("restricted"), None);
    assert_eq!(collab.known_users().len(), 0);

    let files = [
        "docs/docs.html",
        "sheet/sheet.html",
        "slides/slides.html",
        "project/project.html",
        "tasks/tasks.html",
    ];
    for rel in files {
        let html = suite(rel);
        let policy_at = html.find("/suite/js/collab-audience.js");
        let comments_at = html.find("/suite/js/collab-comments/01_helpers.js");
        assert!(policy_at.is_some(), "{rel} loads collab-audience.js");
        if let Some(comments_at) = comments_at {
            assert!(
                policy_at.unwrap_or(usize::MAX) < comments_at,
                "{rel} loads the policy before the comment panel"
            );
        }
    }
    require_text(suite("js/collab-audience.js"), "GBCollabAudience", "audience export");
}
