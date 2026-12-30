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

#[path = "level_policy/part2.rs"]
mod part2;
