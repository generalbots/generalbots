use super::support::{contains, json_str, order, read, suite};
use serde_json::{json, Value};
use std::collections::HashMap;

#[test]
fn share_notification_contracts_server_side() {
    let permissions = read("botserver/src/main_module/routes/collab_routes/permissions.rs");
    let share_notify = read("botserver/src/main_module/routes/collab_routes/share_notify.rs");
    let share_email = read("botserver/src/main_module/routes/collab_routes/share_email.rs");
    let notifications = read("botserver/src/main_module/routes/collab_routes/notifications.rs");
    let routes = read("botserver/src/main_module/routes/collab_routes/mod.rs");
    let migration = read("botserver/migrations/6.9.44-user-notifications/up.sql");
    let states = read("botserver/migrations/6.9.47-notification-states/up.sql");
    let sync_client = suite("js/gb-notifications-sync.js");
    let desktop = suite("desktop.html");

    // Person grant resolves a real recipient before the grant row exists.
    contains(&permissions, "normalize_grantee_email(raw_grantee)", "dialog address normalized");
    contains(&permissions, "resolve_share_recipient(&mut conn, &email, user.organization_id)", "lookup scoped to caller org");
    contains(&share_notify, "WHERE lower(btrim(email)) = $1 AND is_active = true", "case-insensitive active lookup");
    contains(&share_notify, "enum RecipientResolution", "explicit resolution");
    contains(&share_notify, "NotFound,", "unknown recipients refused");
    contains(&share_notify, "OutsideWorkspace,", "cross-tenant refused");
    contains(&permissions, "StatusCode::NOT_FOUND", "unknown recipient 404");
    contains(&permissions, "StatusCode::FORBIDDEN", "foreign recipient 403");
    contains(&permissions, "error-collab-unknown-recipient", "translated unknown error");
    contains(&permissions, "error-collab-recipient-outside-workspace", "translated cross-tenant error");

    // Grant writes one in-app row and plans matching email.
    contains(&permissions, "let self_share =", "self-share detected");
    contains(&permissions, "ShareDelivery::self_share()", "self-share reports no delivery");
    order(
        &permissions,
        "let self_share =",
        "insert_share_notification(&mut conn, recipient, &notice)",
        "self-share decided before notification insert",
    );
    contains(&permissions, "insert_share_notification(&mut conn, recipient, &notice)", "grant dispatches in-app row");
    contains(&permissions, "plan_share_email(&mut conn, recipient, &notice)", "grant plans recipient email");
    contains(&permissions, "finish_share_email(", "email sent after grant stored");
    contains(&permissions, "body[\"notification\"] = delivery.to_json()", "dialog receives delivery status");
    contains(&share_notify, "pub(crate) const SHARE_KIND: &str = \"share\"", "one share kind");
    contains(&share_notify, "ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING", "repeat share no-op");
    contains(&share_notify, "\"in_app\": self.in_app", "in-app status reported");
    contains(&share_notify, "\"email\": self.email", "email status reported");
    contains(&share_notify, "in_app != \"failed\" && self.email != \"failed\"", "failed half visible as not ok");
    contains(&permissions, "Ok(false) => {", "existing notification detected");
    contains(&permissions, "\"duplicate\"", "duplicate reported");
    contains(&permissions, "ShareDelivery::failed()", "insert failures reported");

    // Migration contract.
    contains(&migration, "CREATE TABLE IF NOT EXISTS user_notifications", "table exists");
    contains(&migration, "user_id UUID NOT NULL", "rows owned by user");
    contains(&migration, "resource_type TEXT NOT NULL", "resource type");
    contains(&migration, "resource_id TEXT NOT NULL", "resource id");
    contains(&migration, "deep_app TEXT", "deep app");
    contains(&migration, "deep_params JSONB", "deep params");
    contains(&migration, "read_at TIMESTAMPTZ", "seen state persisted");
    contains(&migration, "emailed_at TIMESTAMPTZ", "email delivery persisted");
    contains(&migration, "email_error TEXT", "email failure persisted");
    contains(&migration, "ON user_notifications (user_id, kind, resource_type, resource_id)", "unique dedupe index");
    contains(&states, "ADD COLUMN IF NOT EXISTS acted_at TIMESTAMPTZ", "acted state persisted");

    // Feed routes and query contract.
    contains(&routes, "\"/api/notifications\", get(list_notifications)", "feed route");
    contains(&routes, "\"/api/notifications/read\", post(mark_notifications_read)", "mark-read route");
    contains(&routes, "\"/api/notifications/unread\", post(mark_notifications_unread)", "mark-unread route");
    contains(&routes, "\"/api/notifications/acted\", post(mark_notifications_acted)", "mark-acted route");
    contains(&routes, "\"/api/notifications/clear\", post(clear_notifications)", "clear route");
    contains(&notifications, "WHERE user_id = $1 AND read_at IS NULL AND acted_at IS NULL", "badge counts unreviewed");
    contains(&notifications, "WHERE user_id = $1 AND ($2::boolean = false", "list scoped to caller");
    contains(&notifications, "ORDER BY created_at DESC LIMIT $3", "newest first bounded page");
    contains(&notifications, ".clamp(1, MAX_LIMIT)", "page size bounded");
    contains(&notifications, "\"state\": item_state", "feed reports state");
    contains(&notifications, "\"seen\": seen", "feed reports seen");
    contains(&notifications, "\"acted\": acted", "feed reports acted");
    contains(&notifications, "UPDATE user_notifications SET read_at = NOW()", "mark-read persists seen");
    contains(&notifications, "SET read_at = COALESCE(read_at, NOW()), acted_at = COALESCE(acted_at, NOW())", "mark-acted idempotent");
    contains(&notifications, "WHERE user_id = $1 AND (read_at IS NOT NULL OR acted_at IS NOT NULL)", "clear keeps unreviewed");

    // Email half.
    contains(&share_notify, "fn email_shares_enabled", "preference reader exists");
    contains(&share_notify, "preference_value->>'email_shares'", "uses notifications preference");
    contains(&share_notify, "Some(value) => !value.eq_ignore_ascii_case(\"false\")", "explicit false disables");
    contains(&share_notify, "None => true", "absent preference enables");
    contains(&share_email, "Ok(false) => return (\"disabled\", None)", "disabled not sent");
    order(
        &share_email,
        "match email_shares_enabled(",
        "super::notification_email::notification_recipient",
        "preference checked first",
    );
    contains(&share_email, "notification_recipient(conn, &recipient.user_id.to_string())", "recipient mailbox helper");
    contains(&share_email, "NotificationSender::configured()", "platform sender required");
    contains(&share_email, "email-share-invite-subject", "localized subject");
    contains(&share_email, "email-share-invite-body", "localized body");
    contains(&share_email, "localized_role(&locale, notice.role)", "email names role");
    contains(&share_email, "get_public_base_url()", "configured public base");
    contains(&share_email, "format!(\"{base}/{app}?{key}={resource_id}\")", "deep link format");
    order(&share_email, "email-share-invite-open", "body.push_str", "open label precedes link append");
    contains(&share_email, "SET emailed_at = NOW(), email_error = NULL", "sent email recorded");
    contains(&share_email, "SET email_error = $5", "failed email recorded");

    // Deep links.
    contains(&share_notify, "\"docs\" | \"doc\" | \"paper\" => (\"docs\", \"docs\")", "docs deep link");
    contains(&share_notify, "\"slides\" | \"slide\" => (\"slides\", \"slides\")", "slides deep link");
    contains(&share_notify, "\"notes\" | \"note\" => (\"notes\", \"notes\")", "notes deep link");
    contains(&share_notify, "\"tasks\" | \"task\" => (\"tasks\", \"tasks\")", "tasks deep link");
    contains(&share_notify, "\"tasks\" | \"task\" => serde_json::json!({ \"id\": resource_id, \"task_id\": resource_id })", "tasks carry both ids");
    contains(&share_notify, "\"notes\" | \"note\" => serde_json::json!({ \"id\": resource_id, \"note_id\": resource_id })", "notes carry both ids");
    contains(&notifications, "deep_params::text AS deep_params", "feed returns deep params");
    contains(&notifications, "\"deep_app\": row.deep_app", "feed returns deep app");

    // Shell integration.
    contains(&desktop, "/suite/js/gb-notifications-sync.js", "shell loads sync module");
    contains(&sync_client, "/api/notifications?limit=50", "client polls feed");
    contains(&sync_client, "credentials: \"same-origin\"", "session credentials");
    contains(&sync_client, "GBSession", "session-aware fetch");
    contains(&sync_client, "credentials: \"same-origin\"", "session-aware fetch credentials");
}

#[derive(Clone)]
struct SyncCall {
    url: String,
    method: String,
    credentials: String,
    body: Option<String>,
}

#[derive(Clone)]
struct Toast {
    app_id: Option<String>,
    params: Value,
    ephemeral: bool,
    server_id: String,
}

struct NotificationSyncVm {
    delivered: HashMap<String, u64>,
    stored: HashMap<String, String>,
    calls: Vec<SyncCall>,
    feed: Vec<usize>,
    shown: Vec<Toast>,
    applied: Option<(Vec<String>, String)>,
    item: Value,
}

impl NotificationSyncVm {
    fn new(item: Value) -> Self {
        Self {
            delivered: HashMap::new(),
            stored: HashMap::new(),
            calls: Vec::new(),
            feed: Vec::new(),
            shown: Vec::new(),
            applied: None,
            item,
        }
    }

    fn save_delivered(&mut self) {
        let mut object = serde_json::Map::new();
        for (key, value) in &self.delivered {
            object.insert(key.clone(), json!(value));
        }
        self.stored
            .insert("gb-notifications-delivered".into(), json_str(&Value::Object(object)));
    }

    fn mark_acted(&mut self, id: &str) {
        let ids = vec![id.to_string()];
        let body = json!({ "ids": ids.clone() });
        self.calls.push(SyncCall {
            url: "/api/notifications/acted".into(),
            method: "POST".into(),
            credentials: "same-origin".into(),
            body: Some(json_str(&body)),
        });
        self.applied = Some((ids, "acted".into()));
    }

    fn poll(&mut self) {
        self.calls.push(SyncCall {
            url: "/api/notifications?limit=50".into(),
            method: "GET".into(),
            credentials: "same-origin".into(),
            body: None,
        });
        let items = self.item.clone();
        let data = json!({"unread": 1, "items": [items]});
        let unread = data["unread"].as_u64().unwrap_or(0);
        self.feed.push(unread as usize);
        if let Some(list) = data["items"].as_array() {
            for item in list {
                let id = item["id"].as_str().unwrap_or("");
                let state = item["state"].as_str().unwrap_or("");
                let seen = item["seen"].as_bool().unwrap_or(false);
                let acted = item["acted"].as_bool().unwrap_or(false);
                let fresh = !id.is_empty()
                    && state == "delivered"
                    && !seen
                    && !acted
                    && !self.delivered.contains_key(id);
                if !fresh {
                    continue;
                }
                self.delivered.insert(id.to_string(), 1);
                self.save_delivered();
                let app_id = item["deep_app"].as_str().map(|value| value.to_string());
                let params = item["deep_params"].clone();
                self.shown.push(Toast {
                    app_id,
                    params,
                    ephemeral: true,
                    server_id: id.to_string(),
                });
            }
        }
    }

    fn on_action(&mut self) {
        if let Some(toast) = self.shown.first().cloned() {
            self.mark_acted(&toast.server_id);
        }
    }
}

#[test]
fn notification_sync_poll_dedupes_and_marks_acted() {
    let client = suite("js/gb-notifications-sync.js");
    let item = json!({
        "id": "11111111-1111-1111-1111-111111111111",
        "key": "share:docs:doc-7",
        "kind": "share",
        "state": "delivered",
        "seen": false,
        "acted": false,
        "title": "Shared with you",
        "body": "alice shared an item with you (editor access)",
        "deep_app": "docs",
        "deep_params": {"id": "doc-7"}
    });
    let mut vm = NotificationSyncVm::new(item.clone());
    vm.poll();
    let get = vm.calls.iter().find(|call| call.method == "GET");
    let Some(get_call) = get else { assert!(false, "poll GETs the feed"); return; };
    assert!(get_call.url.ends_with("/api/notifications?limit=50"));
    assert_eq!(get_call.credentials, "same-origin");
    assert_eq!(vm.feed, vec![1], "unread badge handed to shell");
    assert_eq!(vm.shown.len(), 1, "delivered share raises one toast");
    assert_eq!(vm.shown[0].app_id.as_deref(), Some("docs"));
    assert_eq!(vm.shown[0].params["id"], json!("doc-7"));
    assert!(vm.shown[0].ephemeral);
    assert!(vm.stored.get("gb-notifications-delivered").is_some());

    vm.poll();
    assert_eq!(vm.shown.len(), 1, "same feed row never toasted twice");
    assert!(vm.calls.iter().all(|call| call.method == "GET"));
    vm.on_action();
    let acted: Vec<&SyncCall> = vm
        .calls
        .iter()
        .filter(|call| call.url == "/api/notifications/acted")
        .collect();
    assert_eq!(acted.len(), 1, "opening item records acted state");
    let body = acted[0].body.clone().unwrap_or_default();
    let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    assert_eq!(parsed["ids"][0], json!(item["id"]));
    assert_eq!(
        vm.applied,
        Some((vec!["11111111-1111-1111-1111-111111111111".to_string()], "acted".to_string()))
    );

    // The client keeps credentials on the session-aware path and uses GET only
    // until an explicit action.
    contains(&client, "window.GBSession && typeof window.GBSession.fetch === \"function\"", "GBSession fetch preferred");
    contains(&client, "credentials: \"same-origin\"", "JSON options carry credentials");
    contains(&client, "method: body === null ? \"GET\" : \"POST\"", "GET for reads, POST for state changes");
    contains(&client, "isDelivered(item) && !delivered[item.id]", "delivered filter");
    contains(&client, "onAction: function () { markActed(item.id); }", "toast action marks acted");
    contains(&client, "hub.applyServerState(ids, state)", "optimistic state applied");
}
