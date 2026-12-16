"use strict";
/*
 * #3370 — sharing a document/slide/note/task sends an in-app notification and
 * an email. Offline checks over the committed server dispatch, the feed API,
 * the recipient preference and the authenticated shell client.
 *
 * No server, browser, network or cargo: the Rust handlers are asserted by
 * contract and the shipped browser module runs in the shared tiny-DOM harness.
 *
 * Run: node botui/ui/suite/tests/issue_3370_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "../../../..");
function repo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

var permissions = repo("botserver/src/main_module/routes/collab_routes/permissions.rs");
var shareNotify = repo("botserver/src/main_module/routes/collab_routes/share_notify.rs");
var shareEmail = repo("botserver/src/main_module/routes/collab_routes/share_email.rs");
var notifications = repo("botserver/src/main_module/routes/collab_routes/notifications.rs");
var routes = repo("botserver/src/main_module/routes/collab_routes/mod.rs");
var migration = repo("botserver/migrations/6.9.44-user-notifications/up.sql");
var states = repo("botserver/migrations/6.9.47-notification-states/up.sql");
var syncClient = repo("botui/ui/suite/js/gb-notifications-sync.js");
var desktop = repo("botui/ui/suite/desktop.html");

function index(haystack, needle, label) {
  var at = haystack.indexOf(needle);
  assert(at >= 0, label + " (missing: " + needle + ")");
  return at;
}

test("a person grant resolves a real recipient before the grant row exists", function () {
  index(permissions, "normalize_grantee_email(raw_grantee)", "dialog address is normalized");
  index(permissions,
    "resolve_share_recipient(&mut conn, &email, user.organization_id)",
    "recipient lookup is scoped to the caller organization");
  index(shareNotify,
    "WHERE lower(btrim(email)) = $1 AND is_active = true",
    "lookup is case-insensitive and only active users");
  index(shareNotify, "enum RecipientResolution", "lookup returns an explicit resolution");
  index(shareNotify, "NotFound,", "unknown recipients are refused");
  index(shareNotify, "OutsideWorkspace,", "cross-tenant recipients are refused");
  index(permissions, "StatusCode::NOT_FOUND", "unknown recipient is a 404");
  index(permissions, "StatusCode::FORBIDDEN", "foreign recipient is a 403");
  index(permissions,
    "error-collab-unknown-recipient",
    "the dialog gets a translated unknown-recipient error");
  index(permissions,
    "error-collab-recipient-outside-workspace",
    "the dialog gets a translated cross-tenant error");
});

test("granting a share writes one in-app row and plans the matching email", function () {
  index(permissions, "let self_share =", "self-share is detected before dispatch");
  index(permissions, "ShareDelivery::self_share()", "self-share reports no delivery");
  assert(permissions.indexOf("let self_share =") <
    permissions.indexOf("insert_share_notification(&mut conn, recipient, &notice)"),
    "self-share is decided before the notification insert");
  index(permissions, "insert_share_notification(&mut conn, recipient, &notice)",
    "the grant dispatches the in-app notification");
  index(permissions, "plan_share_email(&mut conn, recipient, &notice)",
    "the grant plans the recipient email");
  index(permissions, "finish_share_email(", "the email is sent after the grant is stored");
  index(permissions, 'body["notification"] = delivery.to_json()',
    "the Share dialog receives the observed delivery status");
  index(shareNotify, 'pub(crate) const SHARE_KIND: &str = "share"',
    "share notifications use one kind");
  index(shareNotify,
    "ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    "a repeat share is a notification no-op");
  index(shareNotify, '"in_app": self.in_app', "in-app status is reported");
  index(shareNotify, '"email": self.email', "email status is reported");
  index(shareNotify, 'in_app != "failed" && self.email != "failed"',
    "a failed half is visible as not ok");
  index(permissions, "Ok(false) => {", "an existing notification is detected");
  index(permissions, '"duplicate"', "the duplicate is reported instead of claimed");
  index(permissions, "ShareDelivery::failed()", "insert failures are reported");
});

test("the notification table dedupes per user/resource and tracks delivery", function () {
  index(migration, "CREATE TABLE IF NOT EXISTS user_notifications", "table exists");
  index(migration, "user_id UUID NOT NULL", "rows are owned by one user");
  index(migration, "resource_type TEXT NOT NULL", "rows name the resource type");
  index(migration, "resource_id TEXT NOT NULL", "rows name the resource id");
  index(migration, "deep_app TEXT", "rows carry the shell app for a deep link");
  index(migration, "deep_params JSONB", "rows carry the app parameters");
  index(migration, "read_at TIMESTAMPTZ", "seen state is persisted");
  index(migration, "emailed_at TIMESTAMPTZ", "email delivery is persisted");
  index(migration, "email_error TEXT", "email failure is persisted");
  index(migration,
    "ON user_notifications (user_id, kind, resource_type, resource_id)",
    "the unique index is the dedupe contract");
  index(states, "ADD COLUMN IF NOT EXISTS acted_at TIMESTAMPTZ",
    "following the item is a separate persisted state");
});

test("the feed lists only the caller's rows and exposes the unread badge", function () {
  index(routes, '"/api/notifications", get(list_notifications)',
    "the feed route is registered");
  index(routes, '"/api/notifications/read", post(mark_notifications_read)',
    "mark-read is registered");
  index(routes, '"/api/notifications/unread", post(mark_notifications_unread)',
    "mark-unread is registered");
  index(routes, '"/api/notifications/acted", post(mark_notifications_acted)',
    "mark-acted is registered");
  index(routes, '"/api/notifications/clear", post(clear_notifications)',
    "clear-read is registered");
  index(notifications, "WHERE user_id = $1 AND read_at IS NULL AND acted_at IS NULL",
    "the badge counts only the caller's unreviewed rows");
  index(notifications, "WHERE user_id = $1 AND ($2::boolean = false",
    "the list is always scoped to the caller");
  index(notifications, "ORDER BY created_at DESC LIMIT $3", "newest first, bounded page");
  index(notifications, ".clamp(1, MAX_LIMIT)", "the page size is bounded");
  index(notifications, "\"state\": item_state", "the feed reports delivered/seen/acted");
  index(notifications, "\"seen\": seen", "the feed reports seen explicitly");
  index(notifications, "\"acted\": acted", "the feed reports acted explicitly");
  index(notifications,
    "UPDATE user_notifications SET read_at = NOW()",
    "mark-read persists seen state");
  index(notifications, "SET read_at = COALESCE(read_at, NOW()), acted_at = COALESCE(acted_at, NOW())",
    "mark-acted persists acted state idempotently");
  index(notifications,
    "WHERE user_id = $1 AND (read_at IS NOT NULL OR acted_at IS NOT NULL)",
    "clear never removes an unreviewed row");
});

test("the email half honours notifications.email_shares and needs a sender", function () {
  index(shareNotify, "fn email_shares_enabled", "the preference reader exists");
  index(shareNotify, "preference_value->>'email_shares'",
    "the reader uses the notifications preference");
  index(shareNotify, "Some(value) => !value.eq_ignore_ascii_case(\"false\")",
    "only an explicit false disables email");
  index(shareNotify, "None => true", "an absent preference keeps email enabled");
  index(shareEmail, 'Ok(false) => return ("disabled", None)',
    "disabled email is reported, not sent");
  assert(shareEmail.indexOf("match email_shares_enabled(") <
    shareEmail.indexOf("super::notification_email::notification_recipient"),
    "the preference is checked first");
  index(shareEmail,
    "notification_recipient(conn, &recipient.user_id.to_string())",
    "the recipient mailbox is resolved through the existing helper");
  index(shareEmail, "NotificationSender::configured()",
    "the platform sender is required");
  index(shareEmail, "email-share-invite-subject", "the localized subject is used");
  index(shareEmail, "email-share-invite-body", "the localized body is used");
  index(shareEmail, "localized_role(&locale, notice.role)",
    "the email names the granted role");
  index(shareEmail, "get_public_base_url()", "the link uses the configured public base");
  index(shareEmail, 'format!("{base}/{app}?{key}={resource_id}")',
    "the email deep-links to the shared app and item");
  assert(shareEmail.indexOf("email-share-invite-open") <
    shareEmail.indexOf("body.push_str"), "the open label precedes the appended link");
  index(shareEmail, "SET emailed_at = NOW(), email_error = NULL",
    "a sent email is recorded on the row");
  index(shareEmail, "SET email_error = $5", "a failed email is recorded on the row");
});

test("deep links reach docs, slides, notes and tasks with their own ids", function () {
  index(shareNotify, '"docs" | "doc" | "paper" => ("docs", "docs")',
    "docs, singular doc and paper deep-link to Docs");
  index(shareNotify, '"slides" | "slide" => ("slides", "slides")',
    "slides deep-link to Slides");
  index(shareNotify, '"notes" | "note" => ("notes", "notes")',
    "singular and plural notes reach Notes");
  index(shareNotify, '"tasks" | "task" => ("tasks", "tasks")',
    "singular and plural tasks reach Tasks");
  index(shareNotify,
    '"tasks" | "task" => serde_json::json!({ "id": resource_id, "task_id": resource_id })',
    "tasks receive both id and task_id");
  index(shareNotify,
    '"notes" | "note" => serde_json::json!({ "id": resource_id, "note_id": resource_id })',
    "notes receive both id and note_id");
  index(notifications, "deep_params::text AS deep_params",
    "the feed returns the deep-link parameters");
  index(notifications, '"deep_app": row.deep_app', "the feed returns the deep-link app");
});

test("the shell polls the authenticated feed and opens the shared item", function () {
  assert(desktop.indexOf("/suite/js/gb-notifications-sync.js") >= 0,
    "the shell loads the notification sync module");
  assert(syncClient.indexOf("/api/notifications?limit=50") >= 0,
    "the client polls the server feed");
  assert(syncClient.indexOf('credentials: "same-origin"') >= 0,
    "the feed request carries the session credentials");
  assert(syncClient.indexOf("GBSession") >= 0 &&
    syncClient.indexOf("credentials: \"same-origin\"") >= 0,
    "the session-aware fetch is preferred");

  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  var raw = sandbox.raw;
  var stored = {};
  raw.localStorage = {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(stored, key) ? stored[key] : null;
    },
    setItem: function (key, value) { stored[key] = String(value); }
  };
  var calls = [];
  var shown = [];
  var feed = [];
  var unread = null;
  var applied = null;
  var item = {
    id: "11111111-1111-1111-1111-111111111111",
    key: "share:docs:doc-7",
    kind: "share",
    state: "delivered",
    seen: false,
    acted: false,
    title: "Shared with you",
    body: "alice shared an item with you (editor access)",
    deep_app: "docs",
    deep_params: { id: "doc-7" }
  };
  raw.fetch = function (url, options) {
    calls.push({ url: url, options: options || {} });
    return Promise.resolve({
      ok: true,
      json: function () {
        return Promise.resolve({ unread: 1, items: [item] });
      }
    });
  };
  raw.GBToasts = {
    show: function (title, body, kind, options) {
      shown.push({ title: title, body: body, kind: kind, options: options });
    },
    setFeed: function (items, actions, badge) {
      feed.push({ items: items, actions: actions, badge: badge });
    },
    setUnread: function (count) { unread = count; },
    applyServerState: function (ids, state) { applied = { ids: ids, state: state }; },
    removeServerItems: function () {},
    clearReadServerItems: function () {}
  };
  load("js/gb-notifications-sync.js", sandbox);
  return raw.GBNotificationsSync.poll().then(function () {
    var get = calls.filter(function (call) { return call.options.method === "GET"; })[0];
    assert(get && /\/api\/notifications\?limit=50$/.test(get.url), "poll GETs the feed");
    assert(get.options.credentials === "same-origin", "poll is authenticated by the session");
    assert(feed.length === 1 && feed[0].badge === 1, "the unread badge is handed to the shell");
    assert(shown.length === 1, "a delivered share raises one toast");
    assert(shown[0].options.appId === "docs", "the toast targets Docs");
    assert(shown[0].options.params.id === "doc-7", "the toast carries the shared document id");
    assert(shown[0].options.ephemeral === true, "the toast is presentation only");
    return raw.GBNotificationsSync.poll();
  }).then(function () {
    assert(shown.length === 1, "the same feed row is never toasted twice");
    assert(calls.every(function (call) { return call.options.method === "GET"; }),
      "delivery alone never marks the row read");
    return shown[0].options.onAction();
  }).then(function () {
    var acted = calls.filter(function (call) {
      return /\/api\/notifications\/acted$/.test(call.url);
    });
    assert(acted.length === 1, "opening the item records the acted state");
    assert(JSON.parse(acted[0].options.body).ids[0] === item.id,
      "the acted request names the delivered row");
    assert(applied && applied.state === "acted", "the row is optimistically acted");
    assert(stored["gb-notifications-delivered"], "delivery dedupe is persisted");
  });
});

h.finish();
